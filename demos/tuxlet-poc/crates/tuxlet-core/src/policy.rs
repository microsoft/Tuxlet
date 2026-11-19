//! Administrator policy stored as tags on the bootstrap resource group.
//!
//! Administrators write these tags with their own Azure rights, so Azure RBAC is the
//! authority for who may change policy. The administration API only reads them.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const VM_LIMIT_TAG: &str = "TuxletVmLimit";
pub const APT_UPDATE_TAG: &str = "TuxletAptUpdateHours";
pub const MAX_VM_LIMIT: u32 = 1000;
pub const MAX_APT_UPDATE_HOURS: u32 = 720;

/// Tag key for `default` or one user's Entra object ID (normalized lowercase).
pub fn limit_tag(user: &str) -> Result<String> {
    if user.eq_ignore_ascii_case("default") {
        return Ok(VM_LIMIT_TAG.into());
    }
    let oid = Uuid::parse_str(user).context("--user must be `default` or an Entra object ID")?;
    Ok(format!("{VM_LIMIT_TAG}-{}", oid.hyphenated()))
}

/// Mirrors the API's `Tags.parseCount`: ASCII digits only, leading zeros ignored.
fn number(value: &Value, max: u32) -> Option<u32> {
    let text = value.as_str()?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let significant = text.trim_start_matches('0');
    if significant.len() > 9 {
        return None;
    }
    let n = if significant.is_empty() {
        0
    } else {
        significant.parse().ok()?
    };
    Some(n).filter(|n| *n <= max)
}

fn tag<'a>(tags: &'a Map<String, Value>, key: &str) -> Option<(&'a String, &'a Value)> {
    tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))
}

/// Default and per-user limits, flagging values the API would reject (it fails closed).
pub fn limits(tags: &Value) -> Value {
    let empty = Map::new();
    let tags = tags.as_object().unwrap_or(&empty);
    let entry = |key: &str, value: &Value| {
        let limit = number(value, MAX_VM_LIMIT);
        json!({"tag":key,"limit":limit,"valid":limit.is_some()})
    };
    let default = tag(tags, VM_LIMIT_TAG).map(|(k, v)| entry(k, v));
    let prefix = format!("{VM_LIMIT_TAG}-").to_ascii_lowercase();
    let mut users: Vec<Value> = tags
        .iter()
        .filter_map(|(k, v)| {
            let id = k.to_ascii_lowercase().strip_prefix(&prefix)?.to_owned();
            let mut value = entry(k, v);
            value["user"] = json!(id);
            // The API only looks up the canonical hyphenated form.
            let canonical = Uuid::parse_str(&id).is_ok_and(|u| u.hyphenated().to_string() == id);
            if !canonical {
                value["valid"] = json!(false);
            }
            Some(value)
        })
        .collect();
    users.sort_by(|a, b| a["user"].as_str().cmp(&b["user"].as_str()));
    json!({
        "default": default,
        "users": users,
        "message": "Limits count every VM in a user's Tuxlet resource groups, including stopped VMs. Users without a limit tag are unlimited. Lowering a limit never deletes VMs."
    })
}

pub fn check_limit(max: u32) -> Result<()> {
    if max > MAX_VM_LIMIT {
        bail!("--max must be between 0 and {MAX_VM_LIMIT}.");
    }
    Ok(())
}

pub fn check_apt_update_hours(hours: u32) -> Result<()> {
    if !(1..=MAX_APT_UPDATE_HOURS).contains(&hours) {
        bail!("--apt-update-hours must be between 1 and {MAX_APT_UPDATE_HOURS}.");
    }
    Ok(())
}

/// The value of `key` (case-insensitive), as Azure stores it.
pub fn current<'a>(tags: &'a Value, key: &str) -> Option<&'a str> {
    tags.as_object()
        .and_then(|tags| tag(tags, key))
        .and_then(|(_, v)| v.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_tags_normalize_users_and_reject_aliases() {
        assert_eq!(limit_tag("DEFAULT").unwrap(), "TuxletVmLimit");
        assert_eq!(
            limit_tag("AAAAAAAA-0000-0000-0000-000000000042").unwrap(),
            "TuxletVmLimit-aaaaaaaa-0000-0000-0000-000000000042"
        );
        assert!(limit_tag("alias").is_err());
        assert!(limit_tag("").is_err());
    }

    #[test]
    fn listing_flags_values_the_api_would_reject() {
        let user = "00000000-0000-0000-0000-000000000042";
        let listed = limits(&json!({
            "tuxletvmlimit":"2",
            format!("TuxletVmLimit-{user}"):"0",
            "TuxletVmLimit-not-a-guid":"1",
            "TuxletVmLimit-00000000-0000-0000-0000-000000000043":"-1",
            "TuxletVmLimit-44444444444444444444444444444444":"1",
            "TuxletVmLimit-{55555555-5555-5555-5555-555555555555}":"1",
            "TuxletVmLimit-66666666-6666-6666-6666-666666666666":"00002",
            "TuxletDeployment":"tuxlet-shared"
        }));
        assert_eq!(listed["default"]["limit"], 2);
        let users = listed["users"].as_array().unwrap();
        assert_eq!(users.len(), 6);
        let find = |id: &str| users.iter().find(|u| u["user"] == id).unwrap();
        assert_eq!(find(user)["limit"], 0);
        assert_eq!(find(user)["valid"], true);
        assert_eq!(find("not-a-guid")["valid"], false);
        assert_eq!(find("00000000-0000-0000-0000-000000000043")["valid"], false);
        assert_eq!(find("44444444444444444444444444444444")["valid"], false);
        assert_eq!(
            find("{55555555-5555-5555-5555-555555555555}")["valid"],
            false
        );
        assert_eq!(find("66666666-6666-6666-6666-666666666666")["limit"], 2);
        assert_eq!(find("66666666-6666-6666-6666-666666666666")["valid"], true);
        assert!(limits(&json!({}))["default"].is_null());
    }

    #[test]
    fn ranges_match_the_api_contract() {
        assert!(check_limit(0).is_ok());
        assert!(check_limit(1000).is_ok());
        assert!(check_limit(1001).is_err());
        assert!(check_apt_update_hours(0).is_err());
        assert!(check_apt_update_hours(1).is_ok());
        assert!(check_apt_update_hours(720).is_ok());
        assert!(check_apt_update_hours(721).is_err());
        assert_eq!(number(&json!("0010"), 1000), Some(10));
        assert_eq!(number(&json!("0000000000000000000012"), 1000), Some(12));
        assert_eq!(number(&json!("99999999999999999999"), 1000), None);
        assert_eq!(number(&json!("+1"), 1000), None);
        assert_eq!(number(&json!(5), 1000), None);
    }

    #[test]
    fn current_values_are_case_insensitive() {
        assert_eq!(
            current(&json!({"tuxletaptupdatehours":"24"}), APT_UPDATE_TAG),
            Some("24")
        );
        assert_eq!(current(&json!(null), APT_UPDATE_TAG), None);
    }
}
