//! Terminal validation, identity failure, and stop and resume behavior.

use std::time::Duration;

use sandbox_interface::{
    Error, FILE_TRANSFER_MAX_BYTES, ProviderRef, ResourceKind, SandboxResumableLifecycle,
    SandboxState, SandboxTerminals, TerminalState,
};
use serde_json::json;

use super::{
    access_gate_tests::{idle_sandbox, put_sandbox},
    support::{
        resumable_routes::Resume,
        state::CAPTURE_SOURCE,
        terminal_fixture::{
            create_request, expected_ref, finished, output_request, sandbox, terminal_test,
        },
        wire::Reply,
    },
};

terminal_test!(
    terminal_identity_checks_the_record_during_reads_and_inspection,
    fixture,
    {
        let request = create_request();
        let terminal = fixture
            .backend
            .create_terminal(request.clone())
            .await
            .unwrap();
        let record = fixture.state.lock().unwrap().runtime.terminals.records
            [&(CAPTURE_SOURCE.to_owned(), request.terminal_id.to_string())]
            .clone();
        let mut unknown = record.clone();
        unknown["schema"] = json!("sandbox-boat-terminal-identity-v2");
        let positional = json!([
            record["schema"],
            record["pid"],
            record["start"],
            record["boot_id"],
            record["terminal_id"],
            record["operation_id"],
            record["tag"],
            record["state"],
        ]);
        for reply in [
            finished(49, ""),
            finished(0, "{private-malformed-output"),
            finished(0, &unknown.to_string()),
            finished(0, &positional.to_string()),
        ] {
            fixture
                .state
                .lock()
                .unwrap()
                .runtime
                .terminals
                .identity_reply = Some(reply);
            let error = fixture
                .backend
                .inspect_terminal(sandbox(), terminal.provider_ref.clone())
                .await
                .unwrap_err();
            assert!(matches!(error, Error::Internal(_)));
            assert!(!format!("{error} {error:?}").contains("private-malformed-output"));
        }
        let mut mismatched = record;
        mismatched["start"] = json!("0");
        fixture
            .state
            .lock()
            .unwrap()
            .runtime
            .terminals
            .identity_reply = Some(finished(0, &mismatched.to_string()));
        let error = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert!(
            !fixture
                .state
                .lock()
                .unwrap()
                .runtime
                .actions
                .iter()
                .any(|action| action == "read")
        );
        let before = fixture.captured().len();
        assert_eq!(
            fixture
                .backend
                .inspect_terminal(sandbox(), terminal.provider_ref)
                .await
                .unwrap()
                .state,
            TerminalState::Ready
        );
        let captured = fixture.captured();
        let identity = captured[before..]
            .iter()
            .find(|r| {
                r.body["command"]
                    .as_str()
                    .is_some_and(|command| command.ends_with(" terminal-identity"))
            })
            .unwrap();
        assert!((1..=7).contains(&identity.body["timeoutSeconds"].as_u64().unwrap()));
    }
);

terminal_test!(
    terminal_bounds_and_paths_fail_before_provider_access,
    fixture,
    {
        let mut request = create_request();
        request.provider_log_limit = FILE_TRANSFER_MAX_BYTES + 1;
        assert!(matches!(
            fixture.backend.create_terminal(request.clone()).await,
            Err(Error::InvalidLength {
                field: "provider_log_limit",
                maximum: FILE_TRANSFER_MAX_BYTES,
                ..
            })
        ));
        assert!(matches!(
            fixture
                .backend
                .recover_terminal_create(request.clone())
                .await,
            Err(Error::InvalidLength {
                field: "provider_log_limit",
                ..
            })
        ));

        let mut read = sandbox_interface::BackendOutputRequest {
            sandbox_provider_ref: sandbox(),
            terminal_provider_ref: expected_ref(request.terminal_id),
            provider_log_path: "/private/untrusted/terminal-path".to_owned(),
            offset: 0,
            max_bytes: 4096,
            provider_log_limit: 8192,
            wait: Duration::from_secs(31),
        };
        assert!(matches!(
            fixture.backend.read_terminal(read.clone()).await,
            Err(Error::InvalidSeconds {
                field: "wait",
                maximum: 30,
                ..
            })
        ));
        read.wait = Duration::ZERO;
        let error = fixture
            .backend
            .read_terminal(read.clone())
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::InvalidFilePath {
                field: "provider_log_path"
            }
        ));
        assert!(
            !format!("{read:?} {error:?} {error}").contains("/private/untrusted/terminal-path")
        );
        let invalid = ProviderRef::new(format!("{}:extra", read.terminal_provider_ref.as_str()));
        assert!(matches!(
            fixture.backend.inspect_terminal(sandbox(), invalid).await,
            Err(Error::Internal(_))
        ));
        assert!(fixture.captured().is_empty());
    }
);

terminal_test!(
    terminal_gate_refuses_stopped_sandboxes_and_resume_uses_the_record_boot,
    fixture,
    {
        put_sandbox(&fixture, idle_sandbox());
        {
            let mut state = fixture.state.lock().unwrap();
            state.resumable.stop_pending_reads = Some(0);
            state.resumable.resume = Some(Resume::PendingReads(0));
        }
        let terminal = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap();
        fixture.state.lock().unwrap().runtime.files.insert(
            terminal.provider_log_path.clone(),
            b"retained transcript".to_vec(),
        );
        fixture.backend.pause_sandbox(sandbox()).await.unwrap();
        let before = fixture.captured().len();
        assert!(matches!(
            fixture
                .backend
                .read_terminal(output_request(&terminal))
                .await,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Paused
            })
        ));
        assert_eq!(fixture.captured().len(), before + 1);
        fixture.backend.resume_sandbox(sandbox()).await.unwrap();
        let before = fixture.captured().len();
        assert_eq!(
            fixture
                .backend
                .inspect_terminal(sandbox(), terminal.provider_ref.clone())
                .await
                .unwrap()
                .state,
            TerminalState::Ready
        );
        assert_eq!(
            fixture.captured()[before..]
                .iter()
                .filter(|r| r.method == "PATCH")
                .count(),
            1
        );

        fixture.backend.pause_sandbox(sandbox()).await.unwrap();
        fixture.state.lock().unwrap().runtime.terminals.boot =
            "00000000-0000-0000-0000-000000000002".to_owned();
        fixture.backend.resume_sandbox(sandbox()).await.unwrap();
        let resumed = fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap();
        assert_eq!(resumed.provider_ref, terminal.provider_ref);
        assert_eq!(resumed.state, TerminalState::Exited);
        let output = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await
            .unwrap();
        assert_eq!(output.state, TerminalState::Exited);
        assert_eq!(output.bytes, b"retained transcript");
    }
);

terminal_test!(
    terminal_provider_absence_during_identity_is_not_record_absence,
    fixture,
    {
        let terminal = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap();
        fixture
            .state
            .lock()
            .unwrap()
            .runtime
            .terminals
            .identity_reply = Some(Reply::json(404, json!({})));
        let error = fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::NotFound {
                resource: ResourceKind::Sandbox
            }
        ));
    }
);
