//! Terminal creation, recovery, identity, and restore cleanup over local HTTPS.

use std::time::Duration;

use sandbox_interface::{
    Error, ResourceKind, SandboxLifetime, SandboxTerminals, TerminalState, exercise_terminals,
};
use serde_json::json;

use super::support::{
    state::CAPTURE_SOURCE,
    terminal_fixture::{
        PREFIX, create_request, expected_ref, finished, output_request, sandbox, terminal_test,
    },
    terminal_routes::STORAGE,
    wire::Reply,
};

terminal_test!(
    terminal_create_refuses_unsafe_storage_before_identity_or_launch,
    fixture,
    {
        fixture.state.lock().unwrap().runtime.terminals.init_reply = Some(finished(46, ""));
        assert!(matches!(
            fixture.backend.create_terminal(create_request()).await,
            Err(Error::Internal(_))
        ));
        let state = fixture.state.lock().unwrap();
        assert_eq!(state.runtime.actions, ["terminal-init", "clean"]);
        assert_eq!(state.runtime.terminals.launches, 0);
    }
);

terminal_test!(
    terminal_create_waits_for_the_record_and_reuses_it,
    fixture,
    {
        fixture
            .state
            .lock()
            .unwrap()
            .runtime
            .terminals
            .identities_before_publish = 1;
        let mut request = create_request();
        request.cwd = Some("/workspace/private-directory".to_owned());
        let terminal = fixture
            .backend
            .create_terminal(request.clone())
            .await
            .unwrap();
        assert_eq!(terminal.provider_ref, expected_ref(request.terminal_id));
        assert_eq!(
            terminal.provider_log_path,
            format!("{STORAGE}/{}.log", request.terminal_id)
        );
        assert_eq!(terminal.state, TerminalState::Ready);

        let captured = fixture.captured();
        let gates = captured
            .iter()
            .filter(|entry| {
                entry.method == "GET" && entry.path == format!("/api/v1/sandboxes/{CAPTURE_SOURCE}")
            })
            .count();
        assert_eq!(gates, 1);
        let start = captured
            .iter()
            .find(|entry| entry.body["detached"] == true)
            .unwrap();
        let command = start.body["command"].as_str().unwrap();
        assert!(command.starts_with("/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c "));
        assert!(command.ends_with(&format!(
            " terminal-supervise {PREFIX}{}",
            request.terminal_id
        )));
        assert!(!command.contains("/workspace/private-directory"));
        {
            let state = fixture.state.lock().unwrap();
            let actions = state
                .runtime
                .actions
                .iter()
                .filter(|s| s.starts_with("terminal-"))
                .map(String::as_str)
                .collect::<Vec<_>>();
            assert_eq!(
                actions,
                [
                    "terminal-init",
                    "terminal-identity",
                    "terminal-supervise",
                    "terminal-identity",
                    "terminal-identity"
                ]
            );
            let launch = state
                .runtime
                .manifests
                .iter()
                .find(|manifest| manifest["operation"] == "terminal_supervise")
                .unwrap();
            assert_eq!(launch["cwd"], "/workspace/private-directory");
            assert_eq!(launch["tag_prefix"], PREFIX);
            assert_eq!(launch["log_limit"], 8192);
            assert!(state.runtime.staging.is_empty());
        }
        assert_eq!(
            fixture.backend.create_terminal(request).await.unwrap(),
            terminal
        );
        assert_eq!(fixture.state.lock().unwrap().runtime.terminals.launches, 1);
    }
);

terminal_test!(
    terminal_recovery_uses_only_the_matching_record_after_unknown_start,
    fixture,
    {
        let request = create_request();
        assert_eq!(
            fixture
                .backend
                .recover_terminal_create(request.clone())
                .await
                .unwrap(),
            None
        );
        {
            let mut state = fixture.state.lock().unwrap();
            assert_eq!(state.runtime.terminals.launches, 0);
            state.runtime.terminals.launch_reply =
                Some(Reply::json(503, json!({"message":"private-launch-output"})));
        }
        let error = fixture
            .backend
            .create_terminal(request.clone())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::BackendUnavailable { .. }));
        assert!(!format!("{error:?} {error}").contains("private-launch-output"));
        fixture
            .state
            .lock()
            .unwrap()
            .runtime
            .terminals
            .records
            .get_mut(&(CAPTURE_SOURCE.to_owned(), request.terminal_id.to_string()))
            .unwrap()["state"] = json!("exited");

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
        mismatch.operation_id = sandbox_interface::OperationId::new();
        assert!(matches!(
            fixture.backend.recover_terminal_create(mismatch).await,
            Err(Error::Internal(_))
        ));
        assert_eq!(fixture.state.lock().unwrap().runtime.terminals.launches, 1);
    }
);

terminal_test!(
    terminal_restored_cleanup_requires_a_normal_empty_result_and_removes_records,
    fixture,
    {
        let request = create_request();
        let terminal = fixture
            .backend
            .create_terminal(request.clone())
            .await
            .unwrap();
        fixture
            .state
            .lock()
            .unwrap()
            .runtime
            .terminals
            .cleanup_reply = Some(Reply::json(
            200,
            json!({
                "ok":true,"type":"command.finished","success":true,"exitCode":0,
                "stdout":"private-cleanup-output","stderr":"","timedOut":false,"signal":null,
            }),
        ));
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
        let state = fixture.state.lock().unwrap();
        assert!(state.runtime.terminals.records.is_empty());
        assert!(state.runtime.files.is_empty());
    }
);

terminal_test!(
    terminal_conformance_uses_the_lifecycle_and_terminal_capabilities,
    fixture,
    {
        exercise_terminals(
            &fixture.backend,
            &fixture.backend,
            "general",
            SandboxLifetime::OneShot {
                max_lifetime: Duration::from_secs(60),
            },
        )
        .await
        .unwrap();
        let state = fixture.state.lock().unwrap();
        assert_eq!(
            state
                .sandboxes
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [CAPTURE_SOURCE]
        );
        assert_eq!(state.runtime.terminals.launches, 1);
        assert_eq!(state.runtime.terminals.inputs.len(), 1);
        assert!(
            state
                .runtime
                .actions
                .iter()
                .any(|action| action == "terminal-close")
        );
        assert!(state.runtime.staging.is_empty());
    }
);
