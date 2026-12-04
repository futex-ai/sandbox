//! Creation, recovery, and restored cleanup through verified local TLS.

use std::time::Duration;

use sandbox_interface::{
    Error, OperationId, ResourceKind, SandboxLifetime, SandboxTerminals, TerminalState,
    exercise_terminals,
};
use serde_json::json;

use super::support::{
    runtime_routes::{exit, finished},
    state::{MACHINE_ID, provider_error},
    terminal_fixture::{
        PREFIX, TerminalFixture, command, create_request, expected_ref, gate_count, output_request,
        sandbox,
    },
    terminal_routes::{DETACHED, STORAGE, with_stdout},
    wire::Reply,
};

#[tokio::test]
async fn terminal_create_refuses_unsafe_storage_before_identity_or_launch() {
    let fixture = TerminalFixture::start().await;
    fixture
        .api
        .runtime(|runtime| runtime.terminals.init_reply = Some(finished(46)));
    assert!(matches!(
        fixture.backend.create_terminal(create_request()).await,
        Err(Error::Internal(_))
    ));
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.actions, ["bootstrap", "terminal-init", "clean"]);
        assert_eq!(runtime.terminals.launches, 0);
        assert_eq!(runtime.active_attempts(), 0);
    });
}

#[tokio::test]
async fn terminal_create_waits_for_the_record_and_reuses_it() {
    let fixture = TerminalFixture::start().await;
    fixture
        .api
        .runtime(|runtime| runtime.terminals.identities_before_publish = 1);
    let mut request = create_request();
    request.cwd = Some("/workspace/private-directory".to_owned());

    let result = fixture.backend.create_terminal(request.clone()).await;
    assert!(
        result.is_ok(),
        "the launcher must publish a discoverable record: {result:?}"
    );
    let terminal = result.unwrap();
    assert_eq!(terminal.provider_ref, expected_ref(request.terminal_id));
    assert_eq!(
        terminal.provider_log_path,
        format!("{STORAGE}/{}.log", request.terminal_id)
    );
    assert_eq!(terminal.state, TerminalState::Ready);

    let captured = fixture.api.captured();
    assert_eq!(gate_count(&captured), 1);
    let launch = captured
        .iter()
        .find(|row| command(row).contains(" terminal-supervise "))
        .unwrap();
    assert!(command(launch).starts_with(DETACHED));
    assert!(command(launch).ends_with(&format!(
        " terminal-supervise {PREFIX}{} < /dev/null > /dev/null 2>&1",
        request.terminal_id
    )));
    assert!(!command(launch).contains("/workspace/private-directory"));
    fixture.api.runtime(|runtime| {
        assert_eq!(
            runtime
                .actions
                .iter()
                .copied()
                .filter(|action| action.starts_with("terminal-"))
                .collect::<Vec<_>>(),
            [
                "terminal-init",
                "terminal-identity",
                "terminal-supervise",
                "terminal-identity",
                "terminal-identity"
            ]
        );
        let manifest = runtime
            .manifests
            .iter()
            .find(|row| row["operation"] == "terminal_supervise")
            .unwrap();
        assert_eq!(manifest["cwd"], "/workspace/private-directory");
        assert_eq!(manifest["tag_prefix"], PREFIX);
        assert_eq!(manifest["log_limit"], 8192);
        assert_eq!(runtime.active_attempts(), 0);
    });
    assert_eq!(
        fixture.backend.create_terminal(request).await.unwrap(),
        terminal
    );
    fixture
        .api
        .runtime(|runtime| assert_eq!(runtime.terminals.launches, 1));
}

#[tokio::test]
async fn terminal_recovery_uses_only_the_matching_record_after_unknown_start() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    assert_eq!(
        fixture
            .backend
            .recover_terminal_create(request.clone())
            .await
            .unwrap(),
        None
    );
    fixture.api.runtime(|runtime| {
        assert_eq!(
            runtime.actions.join(" "),
            "bootstrap terminal-init clean bootstrap terminal-identity clean"
        );
        assert_eq!(runtime.terminals.launches, 0);
        runtime.terminals.launch_reply = Some(Reply::json(
            503,
            json!({"message": "private-launch-output"}),
        ));
    });
    let error = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    assert!(!format!("{error} {error:?}").contains("private-launch-output"));
    fixture.api.runtime(|runtime| {
        let key = (MACHINE_ID.to_owned(), request.terminal_id.to_string());
        runtime.terminals.records.get_mut(&key).unwrap().wire["state"] = json!("exited");
    });
    let recovered = fixture
        .backend
        .recover_terminal_create(request.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.provider_ref, expected_ref(request.terminal_id));
    assert_eq!(recovered.state, TerminalState::Exited);
    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), recovered.provider_ref.clone())
            .await
            .unwrap(),
        recovered
    );

    let mut mismatch = request;
    mismatch.operation_id = OperationId::new();
    assert!(matches!(
        fixture.backend.recover_terminal_create(mismatch).await,
        Err(Error::Internal(_))
    ));
    fixture
        .api
        .runtime(|runtime| assert_eq!(runtime.terminals.launches, 1));
}

#[tokio::test]
async fn terminal_launch_cleans_staging_only_with_proof_that_no_supervisor_started() {
    let mut nonzero = exit(1);
    nonzero["stderr"] = json!("private-launch-output");
    let mut timed_out = nonzero.clone();
    timed_out["timedOut"] = json!(true);
    let mut signaled = nonzero.clone();
    signaled["signal"] = json!("KILL");
    let mut oom = nonzero.clone();
    oom["oomKilled"] = json!(true);
    let mut noisy_success = nonzero.clone();
    noisy_success["exitCode"] = json!(0);

    for (reply, retained) in [
        (provider_error(429, "quota_exceeded", true, None, None), 0),
        (Reply::json(200, nonzero), 0),
        (Reply::json(200, timed_out), 1),
        (Reply::json(200, signaled), 1),
        (Reply::json(200, oom), 1),
        (Reply::json(200, noisy_success), 1),
        (
            Reply::json(503, json!({"message": "private-launch-output"})),
            1,
        ),
    ] {
        let fixture = TerminalFixture::start().await;
        fixture
            .api
            .runtime(|runtime| runtime.terminals.launch_blocked = Some(reply));
        let error = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::BackendUnavailable { .. }));
        assert!(!format!("{error} {error:?}").contains("private-launch-output"));
        fixture.api.runtime(|runtime| {
            assert_eq!(runtime.terminals.launches, 0);
            assert_eq!(runtime.active_attempts(), retained);
            assert_eq!(
                runtime
                    .actions
                    .iter()
                    .filter(|&&action| action == "terminal-identity")
                    .count(),
                1
            );
        });
    }
}

#[tokio::test]
async fn terminal_restored_cleanup_requires_a_normal_empty_result_and_removes_records() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        runtime.terminals.cleanup_reply = Some(with_stdout(0, "private-cleanup-output"));
    });
    let error = fixture
        .backend
        .clean_restored_terminals(sandbox())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Internal(_)));
    assert!(!format!("{error} {error:?}").contains("private-cleanup-output"));

    fixture
        .backend
        .clean_restored_terminals(sandbox())
        .await
        .unwrap();
    assert!(matches!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await,
        Err(Error::NotFound {
            resource: ResourceKind::Terminal
        })
    ));
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::NotFound {
            resource: ResourceKind::Terminal
        })
    ));
    assert_eq!(
        fixture
            .backend
            .recover_terminal_create(request)
            .await
            .unwrap(),
        None
    );
    fixture.api.runtime(|runtime| {
        assert!(runtime.terminals.records.is_empty());
        assert!(runtime.files.contents.is_empty());
        assert_eq!(runtime.active_attempts(), 0);
    });
}

#[tokio::test]
async fn terminal_conformance_runs_for_idle_and_one_shot_lifetimes() {
    for lifetime in [
        SandboxLifetime::IdleAutoPause,
        SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        },
    ] {
        let fixture = TerminalFixture::start().await;
        let result =
            exercise_terminals(&fixture.backend, &fixture.backend, "general", lifetime).await;
        assert!(result.is_ok(), "{lifetime:?} terminal probe: {result:?}");
        assert_eq!(fixture.api.machine_count(), 1);
        fixture.api.runtime(|runtime| {
            assert_eq!(runtime.terminals.launches, 1);
            assert_eq!(runtime.terminals.inputs.len(), 1);
            assert!(runtime.actions.contains(&"terminal-close"));
            assert_eq!(runtime.active_attempts(), 0);
        });
    }
}
