//! Turns service results into human or machine output.
//!
//! Everything here works from the JSON form of a result, the same data `--output json` prints,
//! so the human view cannot drift from the machine contract.

use std::io::{self, Write};

use serde_json::{Map, Value};

use crate::cli::OutputFormat;
use crate::terminal::{Paint, Tone, paint};

const GAP: &str = "  ";
const MIN_COLUMN_WIDTH: usize = 6;
const INLINE_LIST_LIMIT: usize = 60;

pub struct Column {
    pub key: &'static str,
    pub header: &'static str,
}

const fn col(key: &'static str, header: &'static str) -> Column {
    Column { key, header }
}

pub const ENVIRONMENTS: &[Column] = &[
    col("name", "NAME"),
    col("powerState", "STATE"),
    col("vmSize", "SIZE"),
    col("region", "REGION"),
    col("owner", "OWNER"),
];
pub const INVENTORY: &[Column] = &[
    col("name", "NAME"),
    col("powerState", "STATE"),
    col("vmSize", "SIZE"),
    col("region", "REGION"),
    col("owner", "OWNER"),
    col("id", "RESOURCE ID"),
];
pub const RECIPES: &[Column] = &[
    col("id", "ID"),
    col("displayName", "NAME"),
    col("operatingSystem", "OS"),
    col("defaultSize", "DEFAULT SIZE"),
];
pub const CONTEXTS: &[Column] = &[
    col("name", "NAME"),
    col("subscriptionName", "SUBSCRIPTION"),
    col("region", "REGION"),
    col("active", "ACTIVE"),
    col("provisioned", "PROVISIONED"),
];
pub const CONNECTIONS: &[Column] = &[
    col("id", "ID"),
    col("environment", "ENVIRONMENT"),
    col("kind", "KIND"),
    col("localPort", "PORT"),
    col("status", "STATUS"),
    col("editor", "EDITOR"),
];
pub const OPERATIONS: &[Column] = &[
    col("id", "ID"),
    col("command", "COMMAND"),
    col("target", "TARGET"),
    col("status", "STATUS"),
    col("progress", "PROGRESS (%)"),
];
const CHECKS: &[Column] = &[
    col("name", "CHECK"),
    col("status", "STATUS"),
    col("detail", "DETAIL"),
];

/// How a result is laid out for people.
pub enum View {
    Table(&'static [Column]),
    Details,
    Outcome,
    Doctor,
    Notices,
}

pub struct Reply {
    pub value: Value,
    pub view: View,
}

pub fn write_reply(
    w: &mut dyn Write,
    format: OutputFormat,
    reply: &Reply,
    width: Option<usize>,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            serde_json::to_writer_pretty(&mut *w, &reply.value).map_err(io::Error::from)?;
            writeln!(w)
        }
        OutputFormat::Jsonl => {
            let rows = match &reply.value {
                Value::Array(rows) => rows.as_slice(),
                single => std::slice::from_ref(single),
            };
            for row in rows {
                serde_json::to_writer(&mut *w, row).map_err(io::Error::from)?;
                writeln!(w)?;
            }
            Ok(())
        }
        OutputFormat::Table => write_human(w, reply, width),
    }
}

fn write_human(w: &mut dyn Write, reply: &Reply, width: Option<usize>) -> io::Result<()> {
    match reply.view {
        View::Table(columns) => write_rows(w, columns, rows_of(&reply.value), 0, width),
        View::Details => write_details(w, &reply.value, 0, width),
        View::Outcome => write_outcome(w, &reply.value, width),
        View::Doctor => write_doctor(w, &reply.value, width),
        View::Notices => write_notices(w, &reply.value),
    }
}

fn rows_of(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

// ----- Tables -----

struct Cell {
    text: String,
    tone: Option<Tone>,
}

fn write_rows(
    w: &mut dyn Write,
    columns: &[Column],
    rows: &[Value],
    indent: usize,
    width: Option<usize>,
) -> io::Result<()> {
    let headers: Vec<String> = columns
        .iter()
        .map(|column| column.header.to_owned())
        .collect();
    let cells: Vec<Vec<Cell>> = rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .map(|column| {
                    let value = row.get(column.key).unwrap_or(&Value::Null);
                    Cell {
                        text: cell_text(value),
                        tone: tone_for(column.key, value, true),
                    }
                })
                .collect()
        })
        .collect();
    write_table(w, &headers, &cells, indent, width)
}

/// Columns for a list of objects when no fixed layout applies: every key, in first-seen order.
fn inferred_columns(rows: &[Value]) -> Vec<(String, String)> {
    let mut keys: Vec<&str> = Vec::new();
    for key in rows.iter().filter_map(Value::as_object).flat_map(Map::keys) {
        if !keys.contains(&key.as_str()) {
            keys.push(key);
        }
    }
    keys.into_iter()
        .map(|key| (key.to_owned(), humanize(key).to_uppercase()))
        .collect()
}

fn write_inferred_rows(
    w: &mut dyn Write,
    rows: &[Value],
    indent: usize,
    width: Option<usize>,
) -> io::Result<()> {
    let columns = inferred_columns(rows);
    let headers: Vec<String> = columns.iter().map(|(_, header)| header.clone()).collect();
    let cells: Vec<Vec<Cell>> = rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .map(|(key, _)| {
                    let value = row.get(key).unwrap_or(&Value::Null);
                    Cell {
                        text: cell_text(value),
                        tone: tone_for(key, value, false),
                    }
                })
                .collect()
        })
        .collect();
    write_table(w, &headers, &cells, indent, width)
}

fn write_table(
    w: &mut dyn Write,
    headers: &[String],
    rows: &[Vec<Cell>],
    indent: usize,
    width: Option<usize>,
) -> io::Result<()> {
    let count = headers.len();
    let mut widths: Vec<usize> = (0..count)
        .map(|index| {
            rows.iter()
                .map(|row| row[index].text.chars().count())
                .chain([headers[index].chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    if let Some(total) = width {
        let budget = total.saturating_sub(indent + GAP.len() * count.saturating_sub(1));
        while widths.iter().sum::<usize>() > budget {
            let (widest, &size) = widths
                .iter()
                .enumerate()
                .max_by_key(|(_, size)| **size)
                .expect("at least one column");
            if size <= MIN_COLUMN_WIDTH {
                break;
            }
            widths[widest] -= 1;
        }
    }

    let pad = " ".repeat(indent);
    let write_line = |w: &mut dyn Write,
                      cells: &mut dyn Iterator<Item = (&str, Option<Tone>)>|
     -> io::Result<()> {
        write!(w, "{pad}")?;
        for (index, (text, tone)) in cells.enumerate() {
            let shown = truncate(text, widths[index]);
            let fill = widths[index].saturating_sub(shown.chars().count());
            write!(w, "{}", Paint(tone, &shown))?;
            if index + 1 < count {
                write!(w, "{}{GAP}", " ".repeat(fill))?;
            }
        }
        writeln!(w)
    };

    write_line(
        w,
        &mut headers
            .iter()
            .map(|header| (header.as_str(), Some(Tone::Heading))),
    )?;
    let rule: Vec<String> = widths.iter().map(|width| "-".repeat(*width)).collect();
    writeln!(w, "{pad}{}", paint(Tone::Dim, &rule.join(GAP)))?;
    if rows.is_empty() {
        return writeln!(w, "{pad}{}", paint(Tone::Dim, "No results."));
    }
    for row in rows {
        write_line(
            w,
            &mut row.iter().map(|cell| (cell.text.as_str(), cell.tone)),
        )?;
    }
    Ok(())
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let keep = width.saturating_sub(3);
    format!("{}...", text.chars().take(keep).collect::<String>())
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => "-".to_owned(),
        Value::Bool(true) => "yes".to_owned(),
        Value::Bool(false) => "no".to_owned(),
        Value::String(text) => text.replace(['\r', '\n', '\t'], " "),
        Value::Array(items) if items.is_empty() => "-".to_owned(),
        Value::Array(items) => items.iter().map(cell_text).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

fn tone_for(key: &str, value: &Value, in_table: bool) -> Option<Tone> {
    let text = value.as_str();
    match key {
        "id" | "name" | "displayName" | "environment" | "target" if in_table => Some(Tone::Info),
        "powerState" => Some(if text == Some("running") {
            Tone::Success
        } else {
            Tone::Dim
        }),
        "active" | "provisioned" | "authenticated" => Some(if value == &Value::Bool(true) {
            Tone::Success
        } else {
            Tone::Dim
        }),
        "progress" => value.as_u64().map(|percent| {
            if percent >= 100 {
                Tone::Success
            } else {
                Tone::Info
            }
        }),
        "status" | "state" | "overall" | "severity" => match text? {
            "ready" | "succeeded" | "ok" | "resolved" | "fresh" => Some(Tone::Success),
            "running" | "active" | "info" => Some(Tone::Info),
            "interrupted" | "warn" | "warning" | "stale" => Some(Tone::Warning),
            "failed" | "fail" | "error" | "unavailable" => Some(Tone::Error),
            "closed" | "pending" => Some(Tone::Dim),
            _ => None,
        },
        _ => None,
    }
}

// ----- Details -----

/// "powerState" becomes "Power state"; known acronyms stay upper case.
fn is_object(value: &Value) -> bool {
    value.is_object()
}

fn is_inline(value: &Value) -> bool {
    match value {
        Value::Object(_) => false,
        Value::Array(items) if items.iter().any(is_object) => false,
        Value::Array(_) => cell_text(value).chars().count() <= INLINE_LIST_LIMIT,
        _ => true,
    }
}

fn write_details(
    w: &mut dyn Write,
    value: &Value,
    indent: usize,
    width: Option<usize>,
) -> io::Result<()> {
    let Some(map) = value.as_object() else {
        return writeln!(w, "{}", cell_text(value));
    };
    let pad = " ".repeat(indent);
    let key_width = map
        .iter()
        .filter(|(_, value)| is_inline(value))
        .map(|(key, _)| humanize(key).chars().count())
        .max()
        .unwrap_or(0);
    for (key, value) in map {
        let label = humanize(key);
        match value {
            _ if is_inline(value) => {
                let padded = format!("{label:<key_width$}");
                writeln!(
                    w,
                    "{pad}{}{GAP}{}",
                    paint(Tone::Dim, &padded),
                    Paint(tone_for(key, value, false), &cell_text(value))
                )?;
            }
            Value::Object(_) => {
                writeln!(w, "{pad}{}", paint(Tone::Heading, &label))?;
                write_details(w, value, indent + 2, width)?;
            }
            Value::Array(items) if items.iter().all(is_object) => {
                writeln!(w, "{pad}{}", paint(Tone::Heading, &label))?;
                write_inferred_rows(w, items, indent + 2, width)?;
            }
            Value::Array(items) => {
                writeln!(w, "{pad}{}", paint(Tone::Heading, &label))?;
                for item in items {
                    writeln!(w, "{pad}  - {}", cell_text(item))?;
                }
            }
            _ => unreachable!("scalars are always inline"),
        }
    }
    Ok(())
}

// ----- Outcomes -----

const OUTCOME_FIELDS: [&str; 7] = [
    "status",
    "command",
    "target",
    "consequences",
    "retained",
    "message",
    "warnings",
];

fn write_outcome(w: &mut dyn Write, value: &Value, width: Option<usize>) -> io::Result<()> {
    let Some(map) = value.as_object() else {
        return write_details(w, value, 0, width);
    };
    let text = |key: &str| map.get(key).and_then(Value::as_str).unwrap_or_default();
    let list = |key: &str| -> Vec<&str> {
        map.get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };

    let dry_run = text("status") == "dry-run";
    let (label, tone) = match text("status") {
        "dry-run" => ("DRY RUN", Tone::Info),
        "submitting" => ("SUBMITTING", Tone::Info),
        "running" => ("RUNNING", Tone::Info),
        "succeeded" => ("SUCCEEDED", Tone::Success),
        "failed" => ("FAILED", Tone::Error),
        "interrupted" => ("INTERRUPTED", Tone::Warning),
        _ => ("UNKNOWN", Tone::Warning),
    };
    writeln!(
        w,
        "{}  {} {}",
        paint(tone, label),
        text("command"),
        paint(Tone::Heading, text("target"))
    )?;

    let consequences = list("consequences");
    if !consequences.is_empty() {
        writeln!(
            w,
            "\n{}",
            paint(
                Tone::Heading,
                if dry_run { "Would change" } else { "Changed" }
            )
        )?;
        for item in consequences {
            writeln!(w, "  - {item}")?;
        }
    }
    let retained = list("retained");
    if !retained.is_empty() {
        writeln!(w, "\n{}", paint(Tone::Heading, "Retained"))?;
        for item in retained {
            writeln!(w, "  - {item}")?;
        }
    }

    let details: Map<String, Value> = map
        .iter()
        .filter(|(key, _)| !OUTCOME_FIELDS.contains(&key.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !details.is_empty() {
        writeln!(w)?;
        write_details(w, &Value::Object(details), 0, width)?;
    }
    for warning in list("warnings") {
        writeln!(
            w,
            "\n{}",
            paint(Tone::Warning, &format!("Warning: {warning}"))
        )?;
    }
    writeln!(w, "\n{}", paint(Tone::Dim, text("message")))
}

// ----- Doctor and notices -----

fn write_doctor(w: &mut dyn Write, value: &Value, width: Option<usize>) -> io::Result<()> {
    let overall = value.get("overall").unwrap_or(&Value::Null);
    writeln!(
        w,
        "Overall: {}\n",
        Paint(tone_for("overall", overall, false), &cell_text(overall))
    )?;
    write_rows(
        w,
        CHECKS,
        rows_of(value.get("checks").unwrap_or(&Value::Null)),
        0,
        width,
    )
}

fn write_notices(w: &mut dyn Write, feed: &Value) -> io::Result<()> {
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let state = text(feed, "state").unwrap_or_default();
    writeln!(
        w,
        "{}",
        paint(
            Tone::Heading,
            &format!("Tuxlet - Service Notices ({state})")
        )
    )?;
    let checked = text(feed, "lastCheckedAt").unwrap_or_else(|| "none".to_owned());
    writeln!(
        w,
        "{}",
        paint(Tone::Dim, &format!("Last successful check: {checked}"))
    )?;
    match state.as_str() {
        "stale" => writeln!(
            w,
            "{}",
            paint(Tone::Warning, "Cached - status may have changed")
        )?,
        "unavailable" => writeln!(
            w,
            "{}",
            paint(
                Tone::Warning,
                "Service status unavailable; no usable cached feed."
            )
        )?,
        _ => {}
    }
    let notices = rows_of(feed.get("notices").unwrap_or(&Value::Null));
    if notices.is_empty() && state == "fresh" {
        writeln!(w, "{}", paint(Tone::Dim, "No active notices."))?;
    }
    for notice in notices {
        let severity = text(notice, "severity").unwrap_or_default();
        let status = text(notice, "status").unwrap_or_default();
        let tone = match (status.as_str(), severity.as_str()) {
            ("resolved", _) => Tone::Success,
            (_, "error") => Tone::Error,
            (_, "warning") => Tone::Warning,
            _ => Tone::Info,
        };
        let title = text(notice, "title").unwrap_or_default();
        let heading = format!(
            "[{} / {}] {title}",
            severity.to_uppercase(),
            status.to_uppercase()
        );
        writeln!(w, "\n{}", paint(tone, &heading))?;
        writeln!(w, "{}", text(notice, "message").unwrap_or_default())?;
        let scope = notice.get("scope");
        let scope_label = scope
            .and_then(|scope| text(scope, "context").or_else(|| text(scope, "subscriptionId")))
            .unwrap_or_else(|| "Global".to_owned());
        writeln!(w, "Scope: {scope_label}")?;
        let affected = notice
            .get("affectedOperations")
            .map(cell_text)
            .unwrap_or_default();
        if affected != "-" && !affected.is_empty() {
            writeln!(w, "Affected: {affected}")?;
        }
        writeln!(
            w,
            "Updated: {}",
            text(notice, "updatedAt").unwrap_or_default()
        )?;
        writeln!(
            w,
            "Details: {}",
            text(notice, "detailsUrl").unwrap_or_default()
        )?;
    }
    Ok(())
}

/// Turns a camelCase JSON key into a label: `powerState` becomes "Power state", keeping acronyms upper-case.
fn humanize(key: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in key.chars() {
        if ch.is_uppercase() && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.extend(ch.to_lowercase());
    }
    words.push(current);
    let mut words: Vec<String> = words
        .into_iter()
        .map(|word| match word.as_str() {
            "id" | "vm" | "os" | "url" | "ssh" | "rdp" | "nic" | "ip" => word.to_uppercase(),
            "vms" => "VMs".to_owned(),
            _ => word,
        })
        .collect();
    if let Some(first) = words.first_mut()
        && first.chars().next().is_some_and(char::is_lowercase)
    {
        let mut chars = first.chars();
        let head = chars
            .next()
            .map(|ch| ch.to_uppercase().collect::<String>())
            .unwrap_or_default();
        *first = head + chars.as_str();
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn humanizes_keys_and_keeps_acronyms() {
        assert_eq!(humanize("powerState"), "Power state");
        assert_eq!(humanize("vmSize"), "VM size");
        assert_eq!(humanize("deploymentId"), "Deployment ID");
        assert_eq!(humanize("id"), "ID");
        assert_eq!(humanize("sshHost"), "SSH host");
        assert_eq!(humanize("blockingVms"), "Blocking VMs");
    }

    fn render(reply: Reply, format: OutputFormat, width: Option<usize>) -> String {
        let mut buffer = Vec::new();
        write_reply(&mut buffer, format, &reply, width).unwrap();
        // Production output goes through `AutoStream`, which strips styling when color is off.
        anstream::adapter::strip_str(&String::from_utf8(buffer).unwrap()).to_string()
    }

    #[test]
    fn tables_align_and_truncate_only_when_given_a_width() {
        const COLUMNS: &[Column] = &[col("name", "NAME"), col("powerState", "STATE")];
        let rows = json!([{"name": "tux-linux-main", "powerState": "running"}, {"name": "x", "powerState": "deallocated"}]);
        let columns = COLUMNS;
        let wide = render(
            Reply {
                value: rows.clone(),
                view: View::Table(columns),
            },
            OutputFormat::Table,
            None,
        );
        assert_eq!(
            wide.lines().next().unwrap().trim_end(),
            "NAME            STATE"
        );
        assert!(wide.contains("tux-linux-main  running"));

        let narrow = render(
            Reply {
                value: rows,
                view: View::Table(columns),
            },
            OutputFormat::Table,
            Some(18),
        );
        assert!(narrow.contains("..."), "{narrow}");
        assert!(
            narrow.lines().all(|line| line.chars().count() <= 18),
            "{narrow}"
        );
    }

    #[test]
    fn empty_tables_say_so() {
        let out = render(
            Reply {
                value: json!([]),
                view: View::Table(RECIPES),
            },
            OutputFormat::Table,
            None,
        );
        assert!(out.contains("No results."));
    }

    #[test]
    fn jsonl_prints_one_row_per_line() {
        let out = render(
            Reply {
                value: json!([{"a": 1}, {"a": 2}]),
                view: View::Table(RECIPES),
            },
            OutputFormat::Jsonl,
            None,
        );
        assert_eq!(out, "{\"a\":1}\n{\"a\":2}\n");
    }

    #[test]
    fn details_nest_objects_and_sub_tables() {
        let value = json!({"name": "op", "steps": [{"label": "VM", "status": "running"}], "scope": {"context": "team-dev"}});
        let out = render(
            Reply {
                value,
                view: View::Details,
            },
            OutputFormat::Table,
            None,
        );
        assert!(out.contains("Name"));
        assert!(out.contains("Steps\n  LABEL"), "{out}");
        assert!(out.contains("Scope\n  Context  team-dev"), "{out}");
    }

    #[test]
    fn outcomes_label_each_operation_status() {
        for (status, label) in [
            ("dry-run", "DRY RUN"),
            ("submitting", "SUBMITTING"),
            ("running", "RUNNING"),
            ("succeeded", "SUCCEEDED"),
            ("failed", "FAILED"),
            ("interrupted", "INTERRUPTED"),
            ("unknown", "UNKNOWN"),
        ] {
            let out = render(
                Reply {
                    value: json!({"status":status,"command":"create","target":"test-vm"}),
                    view: View::Outcome,
                },
                OutputFormat::Table,
                None,
            );
            assert!(out.starts_with(&format!("{label}  create test-vm")));
        }
    }

    #[test]
    fn outcomes_separate_plan_retained_and_details() {
        let value = json!({
            "status": "dry-run", "command": "delete", "target": "tux-kernel-lab",
            "consequences": ["VM"], "retained": ["Data disks"], "message": "Dry run.",
            "currentState": "deallocated"
        });
        let out = render(
            Reply {
                value,
                view: View::Outcome,
            },
            OutputFormat::Table,
            None,
        );
        assert!(out.starts_with("DRY RUN  delete tux-kernel-lab"));
        assert!(out.contains("Would change\n  - VM"));
        assert!(out.contains("Retained\n  - Data disks"));
        assert!(out.contains("Current state"));
        assert!(out.trim_end().ends_with("Dry run."));
    }
}
