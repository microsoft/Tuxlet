//! Behavior tests for the TUI, driven through key events and rendered to an in-memory buffer.

use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tuxlet_core::{MockService, NoticeScenario, OperationStatus};

use crate::actions::Action;
use crate::app::App;
use crate::modal::{FormKind, Modal, Pending, Preview};
use crate::rows::Tab;
use crate::ui;

fn new_app() -> App {
    App::new(MockService::new(), NoticeScenario::Outage)
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        press(app, KeyCode::Char(ch));
    }
}

fn select(app: &mut App, name: &str) {
    let index = app
        .rows()
        .iter()
        .position(|row| row.name == name)
        .unwrap_or_else(|| panic!("no row named {name} on the {} tab", app.tab.title()));
    app.tables[app.tab.index()].select(Some(index));
}

fn names(app: &App) -> Vec<String> {
    app.rows().into_iter().map(|row| row.name).collect()
}

fn status(app: &App) -> String {
    app.status
        .as_ref()
        .map(|status| status.text.clone())
        .unwrap_or_default()
}

fn screen(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal.draw(|frame| ui::draw(frame, app)).expect("draw");
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn goto(app: &mut App, tab: Tab) {
    press(
        app,
        KeyCode::Char(char::from(
            b'1' + u8::try_from(tab.index()).expect("tab index"),
        )),
    );
    assert_eq!(app.tab, tab);
}

// ----- Rendering -----

#[test]
fn starts_on_environments_with_the_outage_banner() {
    let mut app = new_app();
    let text = screen(&mut app, 120, 32);
    assert_eq!(app.tab, Tab::Environments);
    assert!(text.contains("Environments ("), "{text}");
    assert!(text.contains("tux-linux-main"), "{text}");
    assert!(text.contains("Service incident"), "{text}");
    assert!(text.contains("mock service"), "{text}");
}

#[test]
fn the_detail_pane_follows_the_selection_in_wide_and_stacked_layouts() {
    let mut app = new_app();
    select(&mut app, "tux-kernel-lab");
    let wide = screen(&mut app, 140, 32);
    assert!(wide.contains("azure-linux-kernel"), "{wide}");
    let stacked = screen(&mut app, 90, 40);
    assert!(stacked.contains("azure-linux-kernel"), "{stacked}");
}

#[test]
fn every_tab_and_dialog_renders_at_any_size_without_panicking() {
    let openers: [fn(&mut App); 6] = [
        |app| press(app, KeyCode::Char('?')),
        |app| press(app, KeyCode::Char(':')),
        |app| press(app, KeyCode::Char('/')),
        |app| press(app, KeyCode::Enter),
        |app| press(app, KeyCode::Char('n')),
        |app| press(app, KeyCode::Char('D')),
    ];
    for (width, height) in [(1, 1), (10, 3), (40, 10), (80, 24), (200, 60)] {
        for tab in Tab::ALL {
            let mut app = new_app();
            goto(&mut app, tab);
            screen(&mut app, width, height);
            for open in openers {
                let mut app = new_app();
                goto(&mut app, tab);
                open(&mut app);
                screen(&mut app, width, height);
            }
        }
    }
}

// ----- Navigation -----

#[test]
fn tabs_switch_by_key_and_clear_the_filter() {
    let mut app = new_app();
    goto(&mut app, Tab::Catalog);
    assert!(screen(&mut app, 120, 30).contains("azure-linux-kernel"));

    press(&mut app, KeyCode::Tab);
    assert_eq!(app.tab, Tab::Operations);
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.tab, Tab::Catalog);

    type_text(&mut app, "/kernel");
    press(&mut app, KeyCode::Enter);
    assert_eq!(names(&app), ["azure-linux-kernel"]);

    goto(&mut app, Tab::Operations);
    assert!(app.filter.is_empty());
    goto(&mut app, Tab::Catalog);
    assert_eq!(names(&app).len(), 3);
}

#[test]
fn tabs_wrap_around() {
    let mut app = new_app();
    press(&mut app, KeyCode::Left);
    assert_eq!(app.tab, Tab::Contexts);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.tab, Tab::Environments);
}

#[test]
fn the_filter_narrows_rows_as_you_type_and_escape_restores_them() {
    let mut app = new_app();
    let all = names(&app).len();
    type_text(&mut app, "/kern");
    assert_eq!(names(&app), ["tux-kernel-lab"]);
    assert!(screen(&mut app, 120, 30).contains("filter: kern"));

    press(&mut app, KeyCode::Esc);
    assert!(app.modal.is_none());
    assert_eq!(names(&app).len(), all);
}

#[test]
fn a_filter_with_no_matches_explains_itself() {
    let mut app = new_app();
    type_text(&mut app, "/nothing-like-this");
    press(&mut app, KeyCode::Enter);
    assert!(app.rows().is_empty());
    assert!(app.selected_row().is_none());
    assert!(screen(&mut app, 120, 30).contains("No rows match"));

    press(&mut app, KeyCode::Esc);
    assert!(!app.rows().is_empty());
    assert!(app.selected_row().is_some());
}

#[test]
fn selection_moves_and_stays_in_range() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('k'));
    assert_eq!(app.tables[0].selected(), Some(0));
    press(&mut app, KeyCode::End);
    assert_eq!(app.tables[0].selected(), Some(app.rows().len() - 1));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.tables[0].selected(), Some(app.rows().len() - 1));
    press(&mut app, KeyCode::Home);
    assert_eq!(app.tables[0].selected(), Some(0));
}

#[test]
fn enter_opens_the_row_menu_and_runs_an_action() {
    let mut app = new_app();
    select(&mut app, "tux-linux-main");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.modal, Some(Modal::Menu(_))));
    press(&mut app, KeyCode::Enter);
    match &app.modal {
        Some(Modal::Output(output)) => assert_eq!(output.title, "tux-linux-main"),
        _ => panic!("expected the show output"),
    }
    press(&mut app, KeyCode::Esc);
    assert!(app.modal.is_none());
}

#[test]
fn help_opens_and_closes() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('?'));
    assert!(matches!(app.modal, Some(Modal::Help)));
    assert!(screen(&mut app, 120, 50).contains("Help"));
    press(&mut app, KeyCode::Esc);
    assert!(app.modal.is_none());
}

#[test]
fn q_and_ctrl_c_quit() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);

    let mut app = new_app();
    press(&mut app, KeyCode::Char('/'));
    app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(app.quit, "Ctrl-C quits even from inside a dialog");
}

// ----- Lifecycle commands -----

#[test]
fn start_and_stop_change_state_and_report_on_the_status_line() {
    let mut app = new_app();
    select(&mut app, "tux-kernel-lab");
    assert_eq!(app.selected_row().unwrap().cells[1], "deallocated");

    press(&mut app, KeyCode::Char('s'));
    assert!(
        status(&app).contains("start tux-kernel-lab"),
        "{}",
        status(&app)
    );
    assert_eq!(app.selected_row().unwrap().cells[1], "running");

    press(&mut app, KeyCode::Char('x'));
    assert!(
        status(&app).contains("stop tux-kernel-lab"),
        "{}",
        status(&app)
    );
    assert_eq!(app.selected_row().unwrap().cells[1], "deallocated");
}

#[test]
fn dry_run_mode_previews_instead_of_changing() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('P'));
    assert!(app.dry_run);
    assert!(screen(&mut app, 120, 30).contains("DRY RUN"));

    select(&mut app, "tux-kernel-lab");
    press(&mut app, KeyCode::Char('s'));
    match &app.modal {
        Some(Modal::Output(output)) => assert!(output.title.contains("start"), "{}", output.title),
        _ => panic!("dry-run opens the plan"),
    }
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.selected_row().unwrap().cells[1], "deallocated");

    press(&mut app, KeyCode::Char('d'));
    assert!(
        matches!(app.modal, Some(Modal::Output(_))),
        "dry-run delete previews without asking"
    );
    press(&mut app, KeyCode::Esc);
    assert!(names(&app).contains(&"tux-kernel-lab".to_owned()));
}

#[test]
fn delete_waits_for_confirmation() {
    let mut app = new_app();
    select(&mut app, "tux-kernel-lab");
    press(&mut app, KeyCode::Char('d'));
    assert!(matches!(app.modal, Some(Modal::Confirm(_))));
    let text = screen(&mut app, 120, 30);
    assert!(text.contains("Delete tux-kernel-lab?"), "{text}");

    press(&mut app, KeyCode::Char('n'));
    assert!(app.modal.is_none());
    assert!(status(&app).contains("Cancelled"));
    assert!(names(&app).contains(&"tux-kernel-lab".to_owned()));

    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('y'));
    assert!(app.modal.is_none());
    assert!(!names(&app).contains(&"tux-kernel-lab".to_owned()));
    assert!(status(&app).contains("delete"), "{}", status(&app));
    assert!(
        app.selected_row().is_some(),
        "selection moves to a remaining row"
    );
}

#[test]
fn other_keys_do_not_confirm_a_delete() {
    let mut app = new_app();
    select(&mut app, "tux-kernel-lab");
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.modal, Some(Modal::Confirm(_))));
    assert!(names(&app).contains(&"tux-kernel-lab".to_owned()));
}

#[test]
fn connect_opens_the_result_and_ssh_asks_for_a_command() {
    let mut app = new_app();
    select(&mut app, "tux-linux-main");
    press(&mut app, KeyCode::Char('c'));
    match &app.modal {
        Some(Modal::Output(output)) => {
            assert!(output.title.starts_with("tux connect"), "{}", output.title)
        }
        _ => panic!("expected connect output"),
    }
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('t'));
    assert!(matches!(app.modal, Some(Modal::Input(_))));
    type_text(&mut app, "uname -a");
    press(&mut app, KeyCode::Enter);
    match &app.modal {
        Some(Modal::Output(output)) => {
            assert!(output.title.starts_with("tux ssh"), "{}", output.title)
        }
        _ => panic!("expected ssh output"),
    }
}

#[test]
fn connecting_to_a_stopped_vm_reports_the_error() {
    let mut app = new_app();
    select(&mut app, "tux-kernel-lab");
    press(&mut app, KeyCode::Char('c'));
    assert!(app.modal.is_none());
    assert!(!status(&app).is_empty());
}

// ----- Create -----

#[test]
fn the_create_form_previews_live_and_starts_an_operation() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('n'));
    let Some(Modal::Form(form)) = &app.modal else {
        panic!("expected the create form")
    };
    assert_eq!(form.kind, FormKind::Create);
    assert!(matches!(&form.preview, Preview::Plan(lines) if !lines.is_empty()));
    assert!(screen(&mut app, 120, 34).contains("Create environment"));

    type_text(&mut app, "tux-new");
    press(&mut app, KeyCode::Enter);
    assert!(app.modal.is_none());
    assert_eq!(
        app.tab,
        Tab::Operations,
        "a started create jumps to its operation"
    );
    let row = app.selected_row().expect("the new operation is selected");
    assert!(row.key.starts_with("op-create-"), "{}", row.key);
    assert_eq!(row.cells[2], "tux-new");
    assert!(status(&app).contains("tux-new"), "{}", status(&app));
}

#[test]
fn a_started_create_finishes_on_ticks_and_the_vm_appears() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "tux-new");
    press(&mut app, KeyCode::Enter);
    let operation = app.selected_row().unwrap().key;
    assert_eq!(
        app.service.operation(&operation).unwrap().status,
        OperationStatus::Running
    );

    let start = Instant::now();
    let mut announced = false;
    for step in 1..=60 {
        app.on_tick(start + Duration::from_millis(300 * step));
        announced |= status(&app).contains("is ready");
    }
    assert!(announced, "completion is announced on the status line");
    assert_eq!(
        app.service.operation(&operation).unwrap().status,
        OperationStatus::Succeeded
    );

    goto(&mut app, Tab::Environments);
    assert!(names(&app).contains(&"tux-new".to_owned()));
}

#[test]
fn the_create_form_shows_errors_before_submitting() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "tux-linux-main");
    let Some(Modal::Form(form)) = &app.modal else {
        panic!("expected the form")
    };
    assert!(matches!(&form.preview, Preview::Error(message) if message.contains("already exists")));

    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.modal, Some(Modal::Form(_))),
        "a failing form stays open"
    );
    assert_eq!(app.tab, Tab::Environments);
}

#[test]
fn changing_the_recipe_resets_size_and_region_choices() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    let Some(Modal::Form(form)) = &app.modal else {
        panic!("expected the form")
    };
    assert_eq!(form.fields[1].display(), "windows-dev");
    assert_eq!(form.fields[2].display(), "(default)");
    let Preview::Plan(lines) = &form.preview else {
        panic!("expected a plan")
    };
    assert!(lines[0].contains("windows-dev"), "{lines:?}");
}

#[test]
fn creating_from_a_catalog_row_preselects_that_recipe() {
    let mut app = new_app();
    goto(&mut app, Tab::Catalog);
    select(&mut app, "azure-linux-kernel");
    press(&mut app, KeyCode::Char('n'));
    let Some(Modal::Form(form)) = &app.modal else {
        panic!("expected the form")
    };
    assert_eq!(form.fields[1].display(), "azure-linux-kernel");
}

#[test]
fn dry_run_create_previews_without_starting_anything() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('P'));
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "tux-preview");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.modal, Some(Modal::Output(_))));
    assert_eq!(app.tab, Tab::Environments);
    assert!(
        app.service
            .operations()
            .iter()
            .all(|operation| operation.target.as_deref() != Some("tux-preview"))
    );
}

// ----- Operations and connections -----

#[test]
fn an_interrupted_operation_can_be_resumed() {
    let mut app = new_app();
    goto(&mut app, Tab::Operations);
    select(&mut app, "op-create-2381");
    assert_eq!(
        app.service.operation("op-create-2381").unwrap().status,
        OperationStatus::Interrupted
    );
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(
        app.service.operation("op-create-2381").unwrap().status,
        OperationStatus::Running
    );
}

#[test]
fn a_connection_can_be_closed() {
    let mut app = new_app();
    goto(&mut app, Tab::Connections);
    select(&mut app, "conn-52190");
    assert_eq!(app.selected_row().unwrap().cells[4], "ready");
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(
        app.selected_row()
            .map(|row| row.cells[4].clone())
            .as_deref(),
        Some("closed")
    );
}

// ----- Contexts and administration -----

#[test]
fn unprovision_is_blocked_until_dependent_vms_are_included() {
    let mut app = new_app();
    goto(&mut app, Tab::Contexts);
    select(&mut app, "team-dev");
    press(&mut app, KeyCode::Char('U'));
    let Some(Modal::Confirm(confirm)) = &app.modal else {
        panic!("expected a confirmation")
    };
    assert!(confirm.blocked);
    assert_eq!(
        confirm.pending,
        Pending::Unprovision {
            context: "team-dev".into(),
            include_vms: false
        }
    );
    let text = screen(&mut app, 120, 34);
    assert!(text.contains("y is disabled"), "{text}");
    assert!(
        text.contains("tux-linux-main") && !text.contains("virtualMachines"),
        "{text}"
    );

    press(&mut app, KeyCode::Char('y'));
    assert!(
        matches!(app.modal, Some(Modal::Confirm(_))),
        "y does nothing while blocked"
    );
    assert!(
        app.service
            .contexts()
            .iter()
            .any(|context| context.name == "team-dev" && context.provisioned)
    );

    press(&mut app, KeyCode::Char('i'));
    let Some(Modal::Confirm(confirm)) = &app.modal else {
        panic!("expected a confirmation")
    };
    assert!(!confirm.blocked);
    assert_eq!(
        confirm.pending,
        Pending::Unprovision {
            context: "team-dev".into(),
            include_vms: true
        }
    );

    press(&mut app, KeyCode::Char('y'));
    assert!(matches!(app.modal, Some(Modal::Output(_))));
    assert!(
        app.service
            .contexts()
            .iter()
            .any(|context| context.name == "team-dev" && !context.provisioned)
    );
}

#[test]
fn provisioning_and_onboarding_use_the_selected_context() {
    let mut app = new_app();
    goto(&mut app, Tab::Contexts);
    select(&mut app, "personal-lab");
    press(&mut app, KeyCode::Char('v'));
    assert!(matches!(app.modal, Some(Modal::Output(_))));
    press(&mut app, KeyCode::Esc);
    assert!(
        app.service
            .contexts()
            .iter()
            .any(|context| context.name == "personal-lab" && context.provisioned)
    );

    press(&mut app, KeyCode::Char('o'));
    let Some(Modal::Input(input)) = &app.modal else {
        panic!("expected the alias prompt")
    };
    assert!(input.title.contains("personal-lab"));
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.modal, Some(Modal::Input(_))),
        "an empty alias is not accepted"
    );
    type_text(&mut app, "alice");
    press(&mut app, KeyCode::Enter);
    match &app.modal {
        Some(Modal::Output(output)) => assert!(
            output.title.starts_with("tux onboard-user"),
            "{}",
            output.title
        ),
        _ => panic!("expected the onboarding result"),
    }
}

#[test]
fn the_configure_form_sends_only_changed_fields() {
    let mut app = new_app();
    goto(&mut app, Tab::Contexts);
    select(&mut app, "personal-lab");
    press(&mut app, KeyCode::Char('e'));
    let Some(Modal::Form(form)) = &app.modal else {
        panic!("expected the configure form")
    };
    assert_eq!(form.kind, FormKind::Configure);
    assert_eq!(form.fields[0].display(), "personal-lab");

    for _ in 0..4 {
        press(&mut app, KeyCode::Tab);
    }
    for _ in 0.."eastus".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "westus3");
    press(&mut app, KeyCode::Enter);

    assert!(matches!(app.modal, Some(Modal::Output(_))));
    let context = app
        .service
        .contexts()
        .iter()
        .find(|context| context.name == "personal-lab")
        .unwrap()
        .clone();
    assert_eq!(context.region, "westus3");
    assert_eq!(context.resource_group, "tuxlet-lab");
}

#[test]
fn using_a_context_switches_the_active_one() {
    let mut app = new_app();
    goto(&mut app, Tab::Contexts);
    select(&mut app, "personal-lab");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.service.active_context().name, "personal-lab");
    assert!(screen(&mut app, 120, 30).contains("personal-lab"));
}

// ----- Global commands -----

#[test]
fn the_palette_filters_commands_and_runs_one() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char(':'));
    assert!(matches!(app.modal, Some(Modal::Palette(_))));
    type_text(&mut app, "doctor");
    assert!(screen(&mut app, 120, 34).contains("tux doctor"));
    press(&mut app, KeyCode::Enter);
    match &app.modal {
        Some(Modal::Output(output)) => assert_eq!(output.title, "tux doctor"),
        _ => panic!("expected the doctor report"),
    }
}

#[test]
fn the_palette_closes_quietly_when_nothing_matches() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char(':'));
    type_text(&mut app, "zzzz");
    assert!(screen(&mut app, 120, 34).contains("No command matches"));
    press(&mut app, KeyCode::Enter);
    assert!(app.modal.is_none());
}

#[test]
fn doctor_version_and_auth_open_reports() {
    for (key, title) in [
        ('D', "tux doctor"),
        ('V', "tux version"),
        ('a', "tux auth status"),
        ('i', "tux options create"),
    ] {
        let mut app = new_app();
        press(&mut app, KeyCode::Char(key));
        match &app.modal {
            Some(Modal::Output(output)) => assert_eq!(output.title, title),
            _ => panic!("expected {title}"),
        }
    }
}

#[test]
fn the_notice_scenario_cycles_and_changes_the_banner() {
    let mut app = new_app();
    assert!(
        app.banner()
            .iter()
            .any(|(_, text)| text.contains("Service incident"))
    );
    press(&mut app, KeyCode::Char('S'));
    assert_eq!(app.scenario, NoticeScenario::Announcement);
    assert!(status(&app).contains("announcement"));

    app.scenario = NoticeScenario::Stale;
    assert!(app.banner().iter().any(|(_, text)| text.contains("Cached")));
    app.scenario = NoticeScenario::Unavailable;
    assert!(
        app.banner()
            .iter()
            .any(|(_, text)| text.contains("unavailable"))
    );
    app.scenario = NoticeScenario::Clear;
    assert!(app.banner().is_empty());
}

#[test]
fn row_actions_explain_when_no_matching_row_is_selected() {
    let mut app = new_app();
    goto(&mut app, Tab::Catalog);
    app.run_action(Action::Start);
    assert!(
        status(&app).contains("Select a matching row"),
        "{}",
        status(&app)
    );
}

#[test]
fn status_messages_expire() {
    let mut app = new_app();
    press(&mut app, KeyCode::Char('P'));
    assert!(app.status.is_some());
    app.on_tick(Instant::now() + Duration::from_secs(30));
    assert!(app.status.is_none());
}
