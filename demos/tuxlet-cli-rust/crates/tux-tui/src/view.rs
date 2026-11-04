//! Turns service results into styled lines for the detail pane and output dialogs.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use serde_json::{Map, Value};
use tuxlet_core::{CheckStatus, DoctorReport, Outcome, OutcomeStatus, humanize};

use crate::theme::{Health, dim, heading};

pub fn value_lines(value: &Value) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    match value {
        Value::Object(map) => push_object(&mut lines, map, 0),
        Value::Array(items) => items
            .iter()
            .for_each(|item| push_item(&mut lines, item, "")),
        scalar => lines.push(Line::raw(scalar_text(scalar))),
    }
    lines
}

pub fn outcome_lines(outcome: &Outcome) -> Vec<Line<'static>> {
    let (badge, style) = match outcome.status {
        OutcomeStatus::DryRun => (" DRY RUN ", Style::new().fg(Color::Black).bg(Color::Cyan)),
        OutcomeStatus::Simulated => (
            " SIMULATED ",
            Style::new().fg(Color::Black).bg(Color::Green),
        ),
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled(badge, style.add_modifier(Modifier::BOLD)),
            Span::raw(format!("  {} {}", outcome.command, outcome.target)),
        ]),
        Line::raw(""),
    ];
    let verb = if outcome.is_dry_run() {
        "Would change"
    } else {
        "Changed"
    };
    push_list(&mut lines, verb, &outcome.consequences);
    push_list(&mut lines, "Retained", &outcome.retained);

    let mut details = Map::new();
    for (key, value) in &outcome.details {
        if key != "warnings" {
            details.insert(key.clone(), value.clone());
        }
    }
    if !details.is_empty() {
        push_object(&mut lines, &details, 0);
        lines.push(Line::raw(""));
    }
    if let Some(Value::Array(warnings)) = outcome.details.get("warnings") {
        for warning in warnings {
            lines.push(Line::styled(
                format!("! {}", scalar_text(warning)),
                Health::Warn.style(),
            ));
        }
        lines.push(Line::raw(""));
    }
    lines.push(Line::styled(outcome.message.clone(), dim()));
    lines
}

pub fn doctor_lines(report: &DoctorReport) -> Vec<Line<'static>> {
    let (label, health) = check_label(report.overall);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("Overall  ", dim()),
            Span::styled(label, health.style()),
        ]),
        Line::raw(""),
    ];
    let width = report
        .checks
        .iter()
        .map(|check| check.name.chars().count())
        .max()
        .unwrap_or(0);
    for check in &report.checks {
        let (label, health) = check_label(check.status);
        lines.push(Line::from(vec![
            Span::styled(format!("{label:<5}"), health.style()),
            Span::raw(format!("{:<width$}  ", check.name)),
            Span::styled(check.detail.clone(), dim()),
        ]));
    }
    lines
}

fn check_label(status: CheckStatus) -> (&'static str, Health) {
    match status {
        CheckStatus::Ok => ("OK", Health::Good),
        CheckStatus::Warn => ("WARN", Health::Warn),
        CheckStatus::Fail => ("FAIL", Health::Bad),
    }
}

fn push_list(lines: &mut Vec<Line<'static>>, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    lines.push(Line::styled(title.to_owned(), heading()));
    lines.extend(items.iter().map(|item| Line::raw(format!("  - {item}"))));
    lines.push(Line::raw(""));
}

fn push_object(lines: &mut Vec<Line<'static>>, map: &Map<String, Value>, indent: usize) {
    let pad = " ".repeat(indent);
    let width = map
        .iter()
        .filter(|(_, value)| is_scalar(value))
        .map(|(key, _)| humanize(key).chars().count())
        .max()
        .unwrap_or(0);
    for (key, value) in map {
        let label = humanize(key);
        match value {
            Value::Null => {}
            Value::Object(inner) => {
                lines.push(Line::styled(format!("{pad}{label}"), heading()));
                push_object(lines, inner, indent + 2);
            }
            Value::Array(items) if items.is_empty() => {}
            Value::Array(items) => {
                lines.push(Line::styled(format!("{pad}{label}"), heading()));
                let item_pad = format!("{pad}  ");
                items
                    .iter()
                    .for_each(|item| push_item(lines, item, &item_pad));
            }
            scalar => lines.push(Line::from(vec![
                Span::styled(format!("{pad}{label:<width$}  "), dim()),
                Span::raw(scalar_text(scalar)),
            ])),
        }
    }
}

fn push_item(lines: &mut Vec<Line<'static>>, item: &Value, pad: &str) {
    let text = match item {
        Value::Object(map) => map
            .values()
            .filter(|value| is_scalar(value))
            .map(scalar_text)
            .collect::<Vec<_>>()
            .join(" · "),
        Value::String(id) if id.starts_with("/subscriptions/") => {
            id.rsplit('/').next().unwrap_or(id).to_owned()
        }
        other => scalar_text(other),
    };
    lines.push(Line::raw(format!("{pad}• {text}")));
}

fn is_scalar(value: &Value) -> bool {
    !matches!(value, Value::Object(_) | Value::Array(_) | Value::Null)
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "yes".to_owned(),
        Value::Bool(false) => "no".to_owned(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Renders a progress percentage as a fixed-width text bar.
pub fn progress_bar(percent: u8, width: usize) -> String {
    let filled = usize::from(percent.min(100)) * width / 100;
    format!(
        "{}{} {percent:>3}%",
        "█".repeat(filled),
        "░".repeat(width - filled)
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn text(lines: &[Line<'_>]) -> String {
        lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn values_nest_objects_and_summarize_array_items() {
        let value = json!({"name": "op", "steps": [{"label": "VM", "status": "running"}], "scope": {"context": "team-dev"}});
        let out = text(&value_lines(&value));
        assert!(out.contains("Name  op"), "{out}");
        assert!(out.contains("Steps\n  • VM · running"), "{out}");
        assert!(out.contains("Scope\n  Context  team-dev"), "{out}");
    }

    #[test]
    fn lists_show_resource_ids_by_their_last_segment() {
        let id = "/subscriptions/0000/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/tux-main";
        let out = text(&value_lines(&json!({"blockingVms": [id]})));
        assert!(out.contains("Blocking VMs\n  • tux-main"), "{out}");
        assert!(!out.contains("/subscriptions"), "{out}");
    }

    #[test]
    fn progress_bars_scale_to_width() {
        assert_eq!(progress_bar(50, 10), "█████░░░░░  50%");
        assert_eq!(progress_bar(100, 4), "████ 100%");
        assert_eq!(progress_bar(0, 4), "░░░░   0%");
    }
}
