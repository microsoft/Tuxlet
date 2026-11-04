//! Rendering. Reads `App` state and draws it; it never changes behavior.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Cell, Clear, List, ListItem, ListState, Paragraph, Row as TableRow, Table, Tabs, Wrap,
};
use tuxlet_core::{DEMO_USER, OperationStatus};

use crate::app::App;
use crate::modal::{
    ConfirmModal, FieldInput, FormModal, InputModal, MenuModal, Modal, OutputModal, PaletteModal,
    Pending, Preview,
};
use crate::rows::{RowKind, Tab};
use crate::theme::{Health, bold, dim, heading};
use crate::view::{outcome_lines, value_lines};

/// Below this width the details pane moves under the table instead of beside it.
const WIDE: u16 = 110;
const BANNER_LINES: usize = 2;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let banner = app.banner();
    let banner_height = u16::try_from(banner.len().min(BANNER_LINES + 1)).unwrap_or(3);
    let [title, tabs, body, banner_area, status, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(banner_height),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    frame.render_widget(title_bar(app), title);
    frame.render_widget(tab_bar(app), tabs);
    draw_body(frame, app, body);
    frame.render_widget(banner_lines(&banner), banner_area);
    frame.render_widget(status_line(app), status);
    frame.render_widget(hint_line(app), hints);
    draw_modal(frame, app);
}

fn title_bar(app: &App) -> Paragraph<'static> {
    let context = app.service.active_context();
    let mut spans = vec![
        Span::styled(
            " tux ",
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(context.name.clone(), bold()),
        Span::styled(
            format!(" ({}, {})", context.subscription_name, context.region),
            dim(),
        ),
    ];
    if !context.provisioned {
        spans.push(Span::styled("  not provisioned", Health::Warn.style()));
    }
    spans.push(Span::styled(format!("  {DEMO_USER}  mock service"), dim()));
    spans.push(Span::styled(format!("  notices: {}", app.scenario), dim()));
    if app.dry_run {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            " DRY RUN ",
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ));
    }
    Paragraph::new(Line::from(spans))
}

fn tab_bar(app: &App) -> Tabs<'static> {
    let running = app
        .service
        .operations()
        .iter()
        .filter(|operation| operation.status == OperationStatus::Running)
        .count();
    let titles = Tab::ALL.iter().enumerate().map(|(index, tab)| {
        let badge = if *tab == Tab::Operations && running > 0 {
            format!(" ({running} running)")
        } else {
            String::new()
        };
        Line::from(format!(" {} {}{badge} ", index + 1, tab.title()))
    });
    Tabs::new(titles)
        .select(app.tab.index())
        .style(dim())
        .highlight_style(
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .divider("")
}

fn draw_body(frame: &mut Frame, app: &mut App, area: Rect) {
    let tab = app.tab;
    let rows = app.rows();
    let selected = app.tables[tab.index()]
        .selected()
        .and_then(|index| rows.get(index));
    let detail = match selected {
        Some(row) => value_lines(&row.value),
        None => vec![Line::styled(tab.blurb(), dim())],
    };
    let detail_title =
        selected.map_or_else(|| " Details ".to_owned(), |row| format!(" {} ", row.name));

    let [list_area, detail_area] = if area.width >= WIDE {
        Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(area)
    } else {
        Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(area)
    };

    let status_column = tab.status_column();
    let table_rows: Vec<TableRow> = rows
        .iter()
        .map(|row| {
            let cells = row.cells.iter().enumerate().map(|(index, text)| {
                let style = if Some(index) == status_column {
                    row.health.style()
                } else {
                    Style::new()
                };
                Cell::from(text.clone()).style(style)
            });
            TableRow::new(cells)
        })
        .collect();
    let mut title = format!(" {} ({}) ", tab.title(), rows.len());
    if !app.filter.trim().is_empty() {
        title.push_str(&format!("- filter: {} ", app.filter.trim()));
    }
    let table = Table::new(table_rows, tab.widths())
        .header(TableRow::new(tab.headers().iter().copied()).style(heading()))
        .block(Block::bordered().title(title))
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    frame.render_stateful_widget(table, list_area, &mut app.tables[tab.index()]);

    if rows.is_empty() {
        let text = if app.filter.trim().is_empty() {
            format!("Nothing here yet. {}", tab.blurb())
        } else {
            format!(
                "No rows match \"{}\". Esc clears the filter.",
                app.filter.trim()
            )
        };
        frame.render_widget(
            Paragraph::new(text).style(dim()).wrap(Wrap { trim: true }),
            list_area.inner(Margin::new(2, 2)),
        );
    }

    frame.render_widget(
        Paragraph::new(detail)
            .block(Block::bordered().title(detail_title))
            .wrap(Wrap { trim: false }),
        detail_area,
    );
}

fn banner_lines(banner: &[(Health, String)]) -> Paragraph<'static> {
    let mut lines: Vec<Line> = banner
        .iter()
        .take(BANNER_LINES)
        .map(|(health, text)| Line::styled(text.clone(), health.style()))
        .collect();
    if banner.len() > BANNER_LINES {
        let more = banner.len() - BANNER_LINES;
        lines.push(Line::styled(
            format!("+{more} more - see the Notices tab"),
            dim(),
        ));
    }
    Paragraph::new(lines)
}

fn status_line(app: &App) -> Paragraph<'static> {
    if let Some(status) = &app.status {
        return Paragraph::new(Line::styled(
            format!(" {}", status.text),
            status.health.style(),
        ));
    }
    let running = app
        .service
        .operations()
        .iter()
        .filter(|operation| operation.status == OperationStatus::Running)
        .count();
    if running > 0 {
        let text = format!(" {running} operation(s) in progress - see the Operations tab");
        return Paragraph::new(Line::styled(text, Health::Active.style()));
    }
    Paragraph::new(Line::styled(
        " Mock only: nothing here touches Azure.",
        dim(),
    ))
}

fn hint_line(app: &App) -> Paragraph<'static> {
    let kind = app.selected_row().map(|row| row.kind);
    let row_hint = match kind {
        Some(RowKind::Environment) => {
            "s start  x stop  r restart  c connect  e VS Code  t ssh  g rdp  y yubikey  d delete"
        }
        Some(RowKind::Recipe) => "n create from this recipe",
        Some(RowKind::Operation) => "r resume",
        Some(RowKind::Connection) => "x close",
        Some(RowKind::Context) => "u use  v provision  U unprovision  o onboard  e configure",
        Some(RowKind::Notice) | None => "n new",
    };
    Paragraph::new(Line::styled(
        format!(" {row_hint}  |  Enter menu  / filter  : commands  P dry-run  ? help  q quit"),
        dim(),
    ))
}

// ----- Dialogs -----

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn draw_modal(frame: &mut Frame, app: &App) {
    let area = frame.area();
    match &app.modal {
        None => {}
        Some(Modal::Help) => draw_help(frame, area),
        Some(Modal::Output(output)) => draw_output(frame, area, output),
        Some(Modal::Confirm(confirm)) => draw_confirm(frame, area, confirm),
        Some(Modal::Menu(menu)) => {
            draw_menu(frame, area, menu, app.selected_row().map(|row| row.kind))
        }
        Some(Modal::Palette(palette)) => draw_palette(frame, area, app, palette),
        Some(Modal::Input(input)) => draw_input(frame, area, input),
        Some(Modal::Form(form)) => draw_form(frame, area, form, app.dry_run),
    }
}

fn dialog(frame: &mut Frame, area: Rect, block: Block<'static>) -> Rect {
    frame.render_widget(Clear, area);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

fn footer(text: &str) -> Line<'static> {
    Line::styled(format!(" {text} "), dim())
}

fn draw_help(frame: &mut Frame, area: Rect) {
    let lines = help_lines();
    let height = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let rect = centered(area, 78, height);
    let block = Block::bordered()
        .title(" Help ")
        .title_bottom(footer("Esc close"));
    let inner = dialog(frame, rect, block);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn help_lines() -> Vec<Line<'static>> {
    const SECTIONS: [(&str, &[(&str, &str)]); 6] = [
        (
            "Move",
            &[
                ("Tab / Left Right / h l", "switch tab (1-7 jumps)"),
                ("Up Down / j k", "move; PgUp PgDn Home End jump"),
                ("Enter", "actions for the selected row"),
                ("/", "filter rows; Esc clears"),
                (": or Ctrl-P", "command palette (every command, searchable)"),
            ],
        ),
        (
            "Environments",
            &[
                ("s x r", "start, stop (deallocate), restart"),
                ("c e p", "connect, connect + VS Code, prepare only"),
                ("t g y", "ssh, rdp, yubikey"),
                ("d", "delete (shows the plan, asks y/n)"),
                ("n", "create an environment (live plan preview)"),
            ],
        ),
        (
            "Operations / Connections",
            &[
                ("r", "resume an interrupted operation"),
                ("x", "close a connection"),
            ],
        ),
        (
            "Contexts",
            &[
                ("u", "use as the active context"),
                (
                    "v / U",
                    "provision / unprovision (U asks y/n; i includes VMs)",
                ),
                ("o / e", "onboard a user / configure a context"),
            ],
        ),
        (
            "Anywhere",
            &[
                ("D V a A", "doctor, version, auth status, auth login"),
                ("i", "create options and policies"),
                ("P", "dry-run mode: every command only previews"),
                ("S", "cycle the notice scenario"),
            ],
        ),
        ("Leave", &[("q / Ctrl-C", "quit")]),
    ];
    let mut lines = Vec::new();
    for (section, keys) in SECTIONS {
        lines.push(Line::styled(section, heading()));
        for (key, text) in keys {
            lines.push(Line::from(vec![
                Span::styled(format!("  {key:<24}"), bold()),
                Span::raw(*text),
            ]));
        }
    }
    lines
}

fn draw_output(frame: &mut Frame, area: Rect, output: &OutputModal) {
    let height = u16::try_from(output.lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2)
        .clamp(8, area.height.saturating_sub(2).max(8));
    let rect = centered(area, area.width.saturating_sub(6).min(96), height);
    let block = Block::bordered()
        .title(format!(" {} ", output.title))
        .title_bottom(footer("Esc close  Up Down scroll"));
    let inner = dialog(frame, rect, block);
    frame.render_widget(
        Paragraph::new(output.lines.clone())
            .scroll((output.scroll, 0))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

fn draw_confirm(frame: &mut Frame, area: Rect, confirm: &ConfirmModal) {
    let mut lines = Vec::new();
    if confirm.blocked {
        lines.push(Line::styled(
            "Blocked: y is disabled until the dependent VMs are included (press i).",
            Health::Bad.style(),
        ));
        lines.push(Line::raw(""));
    }
    lines.extend(outcome_lines(&confirm.plan));
    let mut hint = "y confirm  n cancel".to_owned();
    if let Pending::Unprovision { include_vms, .. } = &confirm.pending {
        hint = format!(
            "y confirm  i include VMs: {}  n cancel",
            if *include_vms { "yes" } else { "no" }
        );
    }
    let height = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2)
        .clamp(8, area.height.saturating_sub(2).max(8));
    let rect = centered(area, area.width.saturating_sub(6).min(84), height);
    let block = Block::bordered()
        .border_style(Health::Bad.style())
        .title(format!(" {} ", confirm.title))
        .title_bottom(footer(&hint));
    let inner = dialog(frame, rect, block);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_menu(frame: &mut Frame, area: Rect, menu: &MenuModal, kind: Option<RowKind>) {
    let items: Vec<ListItem> = menu
        .items
        .iter()
        .map(|action| {
            let key = action
                .key_for(kind)
                .map_or_else(|| " ".to_owned(), |key| key.to_string());
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {key}  "), heading()),
                Span::raw(action.label()),
                Span::styled(format!("  {}", action.command()), dim()),
            ]))
        })
        .collect();
    let height = u16::try_from(items.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let rect = centered(area, 72, height);
    let block = Block::bordered()
        .title(format!(" {} ", menu.title))
        .title_bottom(footer("Enter run  Esc close"));
    let inner = dialog(frame, rect, block);
    let list = List::new(items).highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list,
        inner,
        &mut ListState::default().with_selected(Some(menu.selected)),
    );
}

fn draw_palette(frame: &mut Frame, area: Rect, app: &App, palette: &PaletteModal) {
    let items = app.palette_items(palette);
    let rect = centered(area, 76, area.height.saturating_sub(4).clamp(8, 18));
    let block = Block::bordered()
        .title(" Commands ")
        .title_bottom(footer("Enter run  Up Down choose  Esc close"));
    let inner = dialog(frame, rect, block);
    let [input_area, list_area] =
        Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(inner);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("> ", heading()),
            Span::raw(palette.query.clone()),
            Span::raw("▏"),
        ])),
        input_area,
    );
    if items.is_empty() {
        frame.render_widget(
            Paragraph::new("No command matches.").style(dim()),
            list_area,
        );
        return;
    }
    let rows: Vec<ListItem> = items
        .iter()
        .map(|action| {
            ListItem::new(Line::from(vec![
                Span::raw(format!(" {:<38}", action.label())),
                Span::styled(action.command(), dim()),
            ]))
        })
        .collect();
    let list = List::new(rows).highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list,
        list_area,
        &mut ListState::default().with_selected(Some(palette.selected.min(items.len() - 1))),
    );
}

fn draw_input(frame: &mut Frame, area: Rect, input: &InputModal) {
    let rect = centered(area, 64, 3);
    let block = Block::bordered()
        .title(format!(" {} ", input.title))
        .title_bottom(footer("Enter accept  Esc cancel"));
    let inner = dialog(frame, rect, block);
    let line = Line::from(vec![
        Span::styled(input.prompt, dim()),
        Span::raw(input.value.clone()),
        Span::raw("▏"),
    ]);
    frame.render_widget(Paragraph::new(line), inner);
}

fn draw_form(frame: &mut Frame, area: Rect, form: &FormModal, dry_run: bool) {
    let label_width = form
        .fields
        .iter()
        .map(|field| field.label.len())
        .max()
        .unwrap_or(0);
    let mut lines = Vec::new();
    for (index, field) in form.fields.iter().enumerate() {
        let focused = index == form.focus;
        let marker = if focused { "> " } else { "  " };
        let label_style = if focused { heading() } else { dim() };
        let value = match &field.input {
            FieldInput::Text { value, placeholder } if value.is_empty() && !focused => {
                Span::styled((*placeholder).to_owned(), dim())
            }
            FieldInput::Text { value, .. } if focused => Span::raw(format!("{value}▏")),
            FieldInput::Text { value, .. } => Span::raw(value.clone()),
            FieldInput::Select { .. } if focused => {
                Span::styled(format!("< {} >", field.display()), bold())
            }
            FieldInput::Select { .. } => Span::raw(field.display()),
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{marker}{:<label_width$}  ", field.label),
                label_style,
            ),
            value,
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("Plan", heading()));
    match &form.preview {
        Preview::Plan(plan) => lines.extend(plan.iter().map(|text| Line::raw(text.clone()))),
        Preview::Error(message) => lines.push(Line::styled(message.clone(), Health::Bad.style())),
    }
    let submit = if dry_run {
        "Enter preview plan"
    } else {
        "Enter submit"
    };
    let height = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let rect = centered(area, area.width.saturating_sub(6).min(86), height.max(12));
    let block = Block::bordered()
        .title(format!(" {} ", form.title))
        .title_bottom(footer(&format!(
            "Tab next field  Left Right choose  {submit}  Esc cancel"
        )));
    let inner = dialog(frame, rect, block);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}
