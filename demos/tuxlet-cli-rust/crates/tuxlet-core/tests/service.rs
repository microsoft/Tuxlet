use tuxlet_core::{
    CheckStatus, ConfigureRequest, ConnectOptions, ConnectionStatus, CreateRequest, Error,
    FeedState, ListScope, MockService, Mode, NoticeScenario, NoticeSeverity, NoticeTarget,
    OperationStatus, OutcomeStatus, PowerState, now,
};

const TEAM_SUB: &str = "00000000-0000-0000-0000-000000000101";
const KERNEL_LAB: &str = "tux-kernel-lab";
const LINUX_MAIN: &str = "tux-linux-main";

fn names(service: &MockService, scope: ListScope<'_>) -> Vec<String> {
    service
        .environments(scope)
        .unwrap()
        .into_iter()
        .map(|environment| environment.name.clone())
        .collect()
}

fn finish_operations(service: &mut MockService) {
    for _ in 0..100 {
        if !service.has_running_operations() {
            return;
        }
        service.tick();
    }
    panic!("operations did not finish");
}

#[test]
fn lists_the_callers_environments_and_the_whole_subscription() {
    let service = MockService::new();
    assert_eq!(
        names(&service, ListScope::Context(None)),
        [LINUX_MAIN, KERNEL_LAB]
    );
    assert_eq!(names(&service, ListScope::Subscription(TEAM_SUB)).len(), 4);
    assert!(names(&service, ListScope::Context(Some("personal-lab"))).is_empty());
}

#[test]
fn unknown_scopes_are_rejected() {
    let service = MockService::new();
    assert_eq!(
        service
            .environments(ListScope::Context(Some("nope")))
            .unwrap_err(),
        Error::ContextNotFound("nope".into())
    );
    assert!(matches!(
        service.environments(ListScope::Subscription("not-a-sub")),
        Err(Error::SubscriptionNotFound(_))
    ));
}

#[test]
fn names_resolve_in_the_active_context_and_other_vms_need_a_resource_id() {
    let service = MockService::new();
    assert_eq!(
        service.environment("TUX-LINUX-MAIN").unwrap().name,
        LINUX_MAIN
    );
    assert!(matches!(
        service.environment("tux-teammate"),
        Err(Error::OutsideContext { .. })
    ));
    assert!(matches!(
        service.environment("nope"),
        Err(Error::EnvironmentNotFound(_))
    ));

    let teammate_id = service
        .environments(ListScope::Subscription(TEAM_SUB))
        .unwrap()
        .into_iter()
        .find(|environment| environment.name == "tux-teammate")
        .unwrap()
        .id
        .clone();
    assert_eq!(
        service.environment(&teammate_id).unwrap().name,
        "tux-teammate"
    );
}

#[test]
fn stop_deallocates_and_closes_connections() {
    let mut service = MockService::new();
    let preview = service.stop(LINUX_MAIN, Mode::DryRun).unwrap();
    assert_eq!(preview.status, OutcomeStatus::DryRun);
    assert_eq!(
        service.environment(LINUX_MAIN).unwrap().power_state,
        PowerState::Running
    );

    let outcome = service.stop(LINUX_MAIN, Mode::Execute).unwrap();
    assert_eq!(outcome.status, OutcomeStatus::Simulated);
    assert!(
        outcome
            .consequences
            .iter()
            .any(|line| line.contains("Close 1 open connection"))
    );
    assert_eq!(
        service.environment(LINUX_MAIN).unwrap().power_state,
        PowerState::Deallocated
    );
    assert_eq!(
        service.connection("conn-52190").unwrap().status,
        ConnectionStatus::Closed
    );
}

#[test]
fn stopping_a_stopped_vm_is_a_no_op() {
    let mut service = MockService::new();
    let outcome = service.stop(KERNEL_LAB, Mode::Execute).unwrap();
    assert!(outcome.consequences.is_empty());
    assert!(outcome.message.contains("already deallocated"));
}

#[test]
fn connecting_requires_a_running_vm_unless_only_previewing() {
    let mut service = MockService::new();
    let error = service
        .connect(KERNEL_LAB, ConnectOptions::default(), Mode::Execute)
        .unwrap_err();
    assert!(matches!(error, Error::NotRunning { .. }));

    let prepared = service
        .connect(
            KERNEL_LAB,
            ConnectOptions {
                prepare: true,
                ..Default::default()
            },
            Mode::Execute,
        )
        .unwrap();
    assert!(prepared.details.contains_key("warnings"));
    assert_eq!(prepared.details["mock"], true);

    service.start(KERNEL_LAB, Mode::Execute).unwrap();
    let opened = service
        .connect(KERNEL_LAB, ConnectOptions::default(), Mode::Execute)
        .unwrap();
    assert_eq!(opened.detail_str("connectionId"), Some("conn-52191"));
    assert_eq!(service.connections().len(), 2);
}

#[test]
fn connections_are_shared_per_environment_and_kind() {
    let mut service = MockService::new();
    let reused = service
        .ssh(LINUX_MAIN, &["uname".into(), "-a".into()], Mode::Execute)
        .unwrap();
    assert_eq!(reused.detail_str("connectionId"), Some("conn-52190"));
    assert_eq!(
        reused.detail_str("commandLine"),
        Some("ssh tuxlet-tux-linux-main uname -a")
    );

    let rdp = service.rdp(LINUX_MAIN, Mode::Execute).unwrap();
    let yubikey = service.yubikey(LINUX_MAIN, Mode::Execute).unwrap();
    assert_ne!(
        rdp.detail_str("connectionId"),
        yubikey.detail_str("connectionId")
    );
    assert_eq!(service.connections().len(), 3);
}

#[test]
fn closing_a_connection_marks_it_closed() {
    let mut service = MockService::new();
    service
        .close_connection("conn-52190", Mode::Execute)
        .unwrap();
    assert_eq!(
        service.connection("conn-52190").unwrap().status,
        ConnectionStatus::Closed
    );
    assert!(matches!(
        service.close_connection("nope", Mode::Execute),
        Err(Error::ConnectionNotFound(_))
    ));
}

#[test]
fn delete_needs_confirmation_and_reports_what_stays() {
    let mut service = MockService::new();
    let preview = service.delete(KERNEL_LAB, false, Mode::DryRun).unwrap();
    assert_eq!(preview.consequences, ["VM", "NIC", "OS disk"]);
    assert_eq!(
        preview.retained,
        ["Data disks", "Shared network", "Bastion"]
    );
    assert_eq!(names(&service, ListScope::Context(None)).len(), 2);

    assert!(matches!(
        service.delete(KERNEL_LAB, false, Mode::Execute),
        Err(Error::ConfirmationRequired(_))
    ));
    service.delete(KERNEL_LAB, true, Mode::Execute).unwrap();
    assert_eq!(names(&service, ListScope::Context(None)), [LINUX_MAIN]);
}

#[test]
fn unprovision_is_blocked_by_dependent_vms_until_included() {
    let mut service = MockService::new();
    let preview = service
        .unprovision("team-dev", false, false, Mode::DryRun)
        .unwrap();
    assert_eq!(preview.details["canUnprovision"], false);
    assert_eq!(preview.details["blockingVms"].as_array().unwrap().len(), 3);

    assert!(matches!(
        service.unprovision("team-dev", false, true, Mode::Execute),
        Err(Error::DependentVms(_))
    ));
    assert!(matches!(
        service.unprovision("team-dev", true, false, Mode::Execute),
        Err(Error::ConfirmationRequired(_))
    ));

    service
        .unprovision("team-dev", true, true, Mode::Execute)
        .unwrap();
    assert!(!service.context(Some("team-dev")).unwrap().provisioned);
    assert!(
        names(&service, ListScope::Subscription(TEAM_SUB))
            .iter()
            .all(|name| name == "build-runner")
    );
}

#[test]
fn provision_marks_the_context_and_gates_create() {
    let mut service = MockService::new();
    service.use_context("personal-lab", Mode::Execute).unwrap();
    let request = CreateRequest {
        recipe: "ubuntu-dev".into(),
        ..Default::default()
    };
    assert!(matches!(
        service.create(&request, Mode::DryRun),
        Err(Error::NotProvisioned(_))
    ));
    assert!(matches!(
        service.onboard_user("alice", None, Mode::DryRun),
        Err(Error::NotProvisioned(_))
    ));

    service.provision(None, Mode::Execute).unwrap();
    assert!(service.create(&request, Mode::DryRun).is_ok());
    assert!(service.onboard_user("alice", None, Mode::Execute).is_ok());
}

#[test]
fn create_resolves_defaults_validates_inputs_and_finishes_asynchronously() {
    let mut service = MockService::new();
    let request = CreateRequest {
        recipe: "ubuntu-dev".into(),
        ..Default::default()
    };

    let preview = service.create(&request, Mode::DryRun).unwrap();
    assert_eq!(preview.target, "tux-ubuntu-dev-1");
    assert_eq!(
        preview.details["resolvedInputs"]["vmSize"],
        "Standard_D16s_v5"
    );
    assert!(!names(&service, ListScope::Context(None)).contains(&preview.target));

    let started = service.create(&request, Mode::Execute).unwrap();
    let id = started.detail_str("operationId").unwrap().to_owned();
    assert_eq!(
        service.operation(&id).unwrap().status,
        OperationStatus::Running
    );
    assert!(!names(&service, ListScope::Context(None)).contains(&started.target));

    finish_operations(&mut service);
    assert_eq!(
        service.operation(&id).unwrap().status,
        OperationStatus::Succeeded
    );
    assert!(names(&service, ListScope::Context(None)).contains(&started.target));
    assert_eq!(
        service.environment(&started.target).unwrap().power_state,
        PowerState::Running
    );
}

#[test]
fn create_rejects_bad_inputs() {
    let mut service = MockService::new();
    let base = CreateRequest {
        recipe: "ubuntu-dev".into(),
        ..Default::default()
    };
    let mut rejects = |request: CreateRequest| {
        assert!(matches!(
            service.create(&request, Mode::DryRun),
            Err(Error::Invalid(_))
        ));
    };
    rejects(CreateRequest {
        region: Some("mars".into()),
        ..base.clone()
    });
    rejects(CreateRequest {
        vm_size: Some("Tiny".into()),
        ..base.clone()
    });
    rejects(CreateRequest {
        name: Some("Bad Name".into()),
        ..base.clone()
    });
    rejects(CreateRequest {
        name: Some(LINUX_MAIN.into()),
        ..base.clone()
    });
    assert!(matches!(
        service.create(
            &CreateRequest {
                recipe: "nope".into(),
                ..base
            },
            Mode::DryRun
        ),
        Err(Error::RecipeNotFound(_))
    ));
}

#[test]
fn resuming_an_interrupted_operation_completes_its_environment() {
    let mut service = MockService::new();
    assert!(!names(&service, ListScope::Context(None)).contains(&"tux-perf-lab".to_owned()));

    let preview = service
        .resume_operation("op-create-2381", Mode::DryRun)
        .unwrap();
    assert!(!preview.consequences.is_empty());
    assert_eq!(
        service.operation("op-create-2381").unwrap().status,
        OperationStatus::Interrupted
    );

    service
        .resume_operation("op-create-2381", Mode::Execute)
        .unwrap();
    finish_operations(&mut service);
    let environments = names(&service, ListScope::Context(None));
    assert!(environments.contains(&"tux-perf-lab".to_owned()));
    assert!(environments.contains(&"tux-ai-lab".to_owned()));
    assert!(matches!(
        service.resume_operation("op-create-1042", Mode::Execute),
        Err(Error::NotResumable { .. })
    ));
}

#[test]
fn configure_adds_and_updates_contexts() {
    let mut service = MockService::new();
    let request = ConfigureRequest {
        name: "new-ctx".into(),
        ..Default::default()
    };
    assert!(matches!(
        service.configure(&request, Mode::Execute),
        Err(Error::Invalid(_))
    ));

    let request = ConfigureRequest {
        name: "new-ctx".into(),
        subscription_id: Some("00000000-0000-0000-0000-000000000303".into()),
        region: Some("eastus".into()),
        ..Default::default()
    };
    service.configure(&request, Mode::Execute).unwrap();
    let context = service.context(Some("new-ctx")).unwrap();
    assert_eq!(
        (context.region.as_str(), context.provisioned),
        ("eastus", false)
    );

    let bad = ConfigureRequest {
        subscription_id: Some("123".into()),
        ..request
    };
    assert!(matches!(
        service.configure(&bad, Mode::Execute),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn using_a_context_changes_name_resolution() {
    let mut service = MockService::new();
    service.use_context("personal-lab", Mode::Execute).unwrap();
    assert_eq!(service.active_context().name, "personal-lab");
    assert!(matches!(
        service.environment(LINUX_MAIN),
        Err(Error::OutsideContext { .. })
    ));
}

#[test]
fn doctor_reflects_the_active_context() {
    let mut service = MockService::new();
    assert_eq!(service.doctor().overall, CheckStatus::Ok);
    service.use_context("personal-lab", Mode::Execute).unwrap();
    assert_eq!(service.doctor().overall, CheckStatus::Warn);
}

#[test]
fn notice_scenarios_match_the_mock() {
    let service = MockService::new();
    let feed = |scenario: NoticeScenario| {
        service
            .notices(NoticeTarget::Context(None), scenario, now())
            .unwrap()
    };

    let outage = feed(NoticeScenario::Outage);
    let severities: Vec<_> = outage
        .notices
        .iter()
        .map(|notice| notice.severity)
        .collect();
    assert_eq!(
        severities,
        [
            NoticeSeverity::Error,
            NoticeSeverity::Warning,
            NoticeSeverity::Info
        ]
    );
    assert_eq!(outage.banner_notices().count(), 2);
    assert_eq!(outage.state, FeedState::Fresh);

    assert!(feed(NoticeScenario::Clear).notices.is_empty());
    assert_eq!(feed(NoticeScenario::Announcement).notices.len(), 1);
    assert_eq!(
        feed(NoticeScenario::AnnouncementUpdated).notices[0].revision,
        2
    );
    assert_eq!(feed(NoticeScenario::Resolved).banner_notices().count(), 0);

    let stale = feed(NoticeScenario::Stale);
    assert_eq!(stale.state, FeedState::Stale);
    assert!(stale.last_checked_at.is_some());

    let unavailable = feed(NoticeScenario::Unavailable);
    assert_eq!(unavailable.state, FeedState::Unavailable);
    assert!(unavailable.last_checked_at.is_none() && unavailable.notices.is_empty());
}

#[test]
fn notices_are_scoped_to_context_region_and_subscription() {
    let service = MockService::new();
    let lab = service
        .notices(
            NoticeTarget::Context(Some("personal-lab")),
            NoticeScenario::Outage,
            now(),
        )
        .unwrap();
    assert_eq!(
        lab.notices.len(),
        2,
        "the team-dev maintenance notice does not apply to personal-lab"
    );

    let admin = service
        .notices(
            NoticeTarget::Subscription(TEAM_SUB),
            NoticeScenario::Outage,
            now(),
        )
        .unwrap();
    assert_eq!(admin.notices.len(), 3);

    let environment = service
        .notices(
            NoticeTarget::Environment(LINUX_MAIN),
            NoticeScenario::Outage,
            now(),
        )
        .unwrap();
    assert_eq!(environment.notices.len(), 3);
}

#[test]
fn scenario_names_round_trip() {
    for (scenario, name) in NoticeScenario::ALL.into_iter().zip(NoticeScenario::NAMES) {
        assert_eq!(name.parse::<NoticeScenario>().unwrap(), scenario);
    }
    assert!(matches!(
        "nope".parse::<NoticeScenario>(),
        Err(Error::UnknownScenario(..))
    ));
    assert_eq!(NoticeScenario::Clear.next(), NoticeScenario::Outage);
}

#[test]
fn outcomes_serialize_with_the_mock_field_names() {
    let mut service = MockService::new();
    let json = serde_json::to_value(service.start(KERNEL_LAB, Mode::DryRun).unwrap()).unwrap();
    assert_eq!(json["status"], "dry-run");
    assert_eq!(json["command"], "start");
    assert_eq!(json["currentState"], "deallocated");
    assert_eq!(json["requestedState"], "running");
    assert!(json.get("retained").is_none());
}
