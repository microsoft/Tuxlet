use std::{io::Read, time::Duration};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::{
    config::{Enterprise, https},
    store::Store,
};

fn client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

pub fn telemetry(config: &Enterprise, command: &str, success: bool) -> Result<()> {
    let Some((key, endpoint)) = telemetry_target(config)? else {
        return Ok(());
    };
    let event = json!({
        "name":"Microsoft.ApplicationInsights.Event",
        "time":Utc::now().to_rfc3339(),"iKey":key,
        "data":{"baseType":"EventData","baseData":{"ver":2,"name":"tuxlet.command",
            "properties":{"command":command,"result":if success {"success"} else {"failure"}}}}
    });
    client()?
        .post(endpoint)
        .json(&event)
        .send()?
        .error_for_status()?;
    Ok(())
}

pub fn telemetry_target(config: &Enterprise) -> Result<Option<(String, String)>> {
    let mut key = config.application_insights_key.clone();
    let mut endpoint = "https://dc.services.visualstudio.com/".to_owned();
    if let Some(connection) = &config.application_insights_connection_string {
        let fields: std::collections::HashMap<_, _> = connection
            .split(';')
            .filter(|v| !v.is_empty())
            .map(|pair| {
                pair.split_once('=')
                    .context("Malformed Application Insights connection string")
            })
            .collect::<Result<_>>()?;
        key = Some(
            fields
                .get("InstrumentationKey")
                .context("Connection string requires InstrumentationKey")?
                .to_string(),
        );
        endpoint = fields
            .get("IngestionEndpoint")
            .context("Connection string requires an explicit IngestionEndpoint")?
            .to_string();
    }
    let Some(key) = key else {
        return Ok(None);
    };
    uuid::Uuid::parse_str(&key).context("Instrumentation key must be a GUID")?;
    let base = https(&endpoint)?;
    if base.query().is_some() {
        bail!("Telemetry ingestion endpoint cannot have a query.");
    }
    Ok(Some((
        key,
        format!("{}/v2/track", endpoint.trim_end_matches('/')),
    )))
}

pub fn notices(
    config: &Enterprise,
    store: &Store,
    subscription: &str,
    context: Option<&str>,
    region: &str,
) -> Result<Value> {
    let Some(url) = &config.notices_url else {
        return Ok(
            json!({"schemaVersion":1,"state":"disabled","lastCheckedAt":null,"publishedAt":null,"notices":[]}),
        );
    };
    let cache_name = cache_key(url, "notices");
    let fetched = (|| -> Result<Value> {
        let mut bytes = Vec::new();
        client()?
            .get(https(url)?)
            .send()?
            .error_for_status()?
            .take(1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 1024 * 1024 {
            bail!("Notice feed exceeds 1 MiB.");
        }
        let mut feed: Value = serde_json::from_slice(&bytes)?;
        validate_feed(&feed)?;
        feed["lastCheckedAt"] = json!(Utc::now().to_rfc3339());
        feed["state"] = json!("fresh");
        let _lock = store.lock()?;
        store.write(&cache_name, &feed)?;
        Ok(feed)
    })();
    let feed = match fetched {
        Ok(feed) => feed,
        Err(error) => {
            eprintln!("warning: notice provider degraded: {error:#}");
            return match cached_notices(config, store, subscription, context, region) {
                Ok(cached) => Ok(cached),
                Err(error) => {
                    eprintln!("warning: notice cache is invalid: {error:#}");
                    Ok(empty_feed("unavailable"))
                }
            };
        }
    };
    filter_feed(feed, config, store, subscription, context, region)
}

fn cache_key(url: &str, prefix: &str) -> String {
    format!(
        "{prefix}-{}.json",
        uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, url.as_bytes())
    )
}

fn empty_feed(state: &str) -> Value {
    json!({"schemaVersion":1,"state":state,"publishedAt":null,"lastCheckedAt":null,"notices":[]})
}

pub fn cached_notices(
    config: &Enterprise,
    store: &Store,
    subscription: &str,
    context: Option<&str>,
    region: &str,
) -> Result<Value> {
    let Some(url) = &config.notices_url else {
        return Ok(empty_feed("disabled"));
    };
    let Some(mut feed) = store.read::<Value>(&cache_key(url, "notices"))? else {
        return Ok(empty_feed("unavailable"));
    };
    validate_feed(&feed)?;
    feed["state"] = json!("stale");
    filter_feed(feed, config, store, subscription, context, region)
}

fn filter_feed(
    mut feed: Value,
    config: &Enterprise,
    store: &Store,
    subscription: &str,
    context: Option<&str>,
    region: &str,
) -> Result<Value> {
    let dismissed: std::collections::BTreeMap<String, u64> = match &config.notices_url {
        Some(url) => store
            .read(&cache_key(url, "dismissals"))?
            .unwrap_or_default(),
        None => Default::default(),
    };
    let now = Utc::now();
    if let Some(notices) = feed["notices"].as_array_mut() {
        notices.retain(|notice| {
            let applies = |key: &str, target: Option<&str>| {
                notice["scope"]
                    .get(key)
                    .and_then(Value::as_str)
                    .is_none_or(|value| target == Some(value))
            };
            let time = |key: &str| {
                notice[key]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            };
            applies("subscriptionId", Some(subscription))
                && applies("context", context)
                && applies("region", Some(region))
                && time("startsAt").is_some_and(|t| t <= now)
                && time("expiresAt").is_some_and(|t| t > now)
                && notice["id"]
                    .as_str()
                    .is_none_or(|id| dismissed.get(id).copied() != notice["revision"].as_u64())
        });
        notices.sort_by_key(|notice| match notice["severity"].as_str() {
            Some("error") => 0,
            Some("warning") => 1,
            _ => 2,
        });
    }
    Ok(feed)
}

pub fn dismiss(
    config: &Enterprise,
    store: &Store,
    id: Option<(&str, u64)>,
    dry_run: bool,
) -> Result<()> {
    let url = config
        .notices_url
        .as_deref()
        .context("No notice provider configured")?;
    let _lock = if dry_run { None } else { Some(store.lock()?) };
    let key = cache_key(url, "dismissals");
    let mut dismissed: std::collections::BTreeMap<String, u64> =
        store.read(&key)?.unwrap_or_default();
    if let Some((id, revision)) = id {
        let feed: Value = store
            .read(&cache_key(url, "notices"))?
            .context("Refresh notices before dismissing")?;
        validate_feed(&feed)?;
        let notice = feed["notices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|notice| notice["id"] == id && notice["revision"] == revision)
            .context("Notice revision changed; refresh before dismissing")?;
        if notice["kind"] != "announcement" && notice["status"] != "resolved" {
            bail!("Active outages and maintenance cannot be dismissed.");
        }
        dismissed.insert(id.into(), revision);
    } else {
        dismissed.clear();
    }
    if !dry_run {
        store.write(&key, &dismissed)?;
    }
    Ok(())
}

fn validate_feed(feed: &Value) -> Result<()> {
    if feed["schemaVersion"] != 1 {
        bail!("Unsupported notice schemaVersion.");
    }
    DateTime::parse_from_rfc3339(crate::string(feed, "publishedAt")?)?;
    let mut seen = std::collections::HashSet::new();
    for notice in feed["notices"]
        .as_array()
        .context("Notice feed requires notices array")?
    {
        for field in [
            "id",
            "title",
            "message",
            "kind",
            "severity",
            "status",
            "detailsUrl",
        ] {
            crate::string(notice, field)?;
        }
        for field in ["startsAt", "expiresAt", "updatedAt"] {
            DateTime::parse_from_rfc3339(crate::string(notice, field)?)?;
        }
        if !["outage", "maintenance", "announcement"].contains(&crate::string(notice, "kind")?)
            || !["error", "warning", "info"].contains(&crate::string(notice, "severity")?)
            || !["active", "resolved"].contains(&crate::string(notice, "status")?)
            || notice["revision"].as_u64().is_none()
            || notice["scope"].as_object().is_none()
            || notice["affectedOperations"]
                .as_array()
                .is_none_or(|a| a.iter().any(|v| !v.is_string()))
        {
            bail!("Invalid notice fields.");
        }
        https(crate::string(notice, "detailsUrl")?)?;
        if !seen.insert(crate::string(notice, "id")?)
            || notice["scope"]
                .as_object()
                .unwrap()
                .iter()
                .any(|(key, value)| {
                    !["subscriptionId", "context", "region"].contains(&key.as_str())
                        || (!value.is_null() && !value.is_string())
                })
        {
            bail!("Duplicate notice ID or invalid notice scope.");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_notices_filter_scope_time_and_dismiss_only_matching_revisions() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("state"));
        let url = "https://notices.example.invalid/status.json";
        let config = Enterprise {
            notices_url: Some(url.into()),
            ..Default::default()
        };
        let notice = json!({"id":"news","revision":1,"kind":"announcement","severity":"info","status":"active","title":"News","message":"Example",
            "detailsUrl":"https://example.invalid/details","startsAt":"2020-01-01T00:00:00Z","expiresAt":"2999-01-01T00:00:00Z","updatedAt":"2020-01-01T00:00:00Z",
            "scope":{"context":"poc"},"affectedOperations":[]});
        let mut feed =
            json!({"schemaVersion":1,"publishedAt":"2020-01-01T00:00:00Z","notices":[notice]});
        store.write(&cache_key(url, "notices"), &feed).unwrap();
        assert_eq!(
            cached_notices(&config, &store, "sub", Some("other"), "region").unwrap()["notices"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        let current = cached_notices(&config, &store, "sub", Some("poc"), "region").unwrap();
        assert_eq!(current["state"], "stale");
        assert_eq!(current["notices"].as_array().unwrap().len(), 1);
        dismiss(&config, &store, Some(("news", 1)), false).unwrap();
        assert!(
            cached_notices(&config, &store, "sub", Some("poc"), "region").unwrap()["notices"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        feed["notices"][0]["revision"] = json!(2);
        store.write(&cache_key(url, "notices"), &feed).unwrap();
        assert_eq!(
            cached_notices(&config, &store, "sub", Some("poc"), "region").unwrap()["notices"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        feed["notices"][0]["kind"] = json!("outage");
        store.write(&cache_key(url, "notices"), &feed).unwrap();
        assert!(dismiss(&config, &store, Some(("news", 2)), false).is_err());
        feed["notices"][0]["scope"]["region"] = json!(42);
        assert!(validate_feed(&feed).is_err());
    }
    #[test]
    fn invalid_optional_provider_and_corrupt_cache_report_unavailable() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("state"));
        let url = "http://insecure.example.invalid";
        let config = Enterprise {
            notices_url: Some(url.into()),
            ..Default::default()
        };
        store
            .write(&cache_key(url, "notices"), &json!({"not":"a feed"}))
            .unwrap();
        assert_eq!(
            notices(&config, &store, "sub", None, "region").unwrap()["state"],
            "unavailable"
        );
    }
    #[test]
    fn disabled_integrations_do_not_create_state_or_require_network() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("not-created"));
        let config = Enterprise::default();
        telemetry(&config, "list", true).unwrap();
        let result = notices(&config, &store, "sub", None, "region").unwrap();
        assert_eq!(result["state"], "disabled");
        assert!(!store.root.exists());
        assert!(
            telemetry_target(&Enterprise {
                application_insights_key: Some("invalid".into()),
                ..config
            })
            .is_err()
        );
    }
}
