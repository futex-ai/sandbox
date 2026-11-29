//! Exact terminal input, delivery uncertainty, and idempotent close.

use sandbox_interface::{Error, ProviderRef, SandboxTerminals, TerminalState};
use serde_json::json;

use super::support::{
    state::CAPTURE_SOURCE,
    terminal_fixture::{
        create_request, finished, input_request, output_request, sandbox, terminal_test,
    },
    terminal_routes::{BOOT, PID, START},
    wire::Reply,
};

const PRIVATE_INPUT: &[u8] = b"private-command-contents\xff\0";
const PRIVATE_OUTPUT: &str = "private-helper-output";
const TERMINAL_INPUT_MAX: usize = 4 * 1024 * 1024;

terminal_test!(
    terminal_input_reports_expiry_before_dispatch_as_unavailable,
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
            .input_expired = true;
        let error = fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::BackendUnavailable { .. }),
            "unexpected expiry error: {error:?}"
        );
        let state = fixture.state.lock().unwrap();
        assert!(state.runtime.terminals.inputs.is_empty());
        assert!(state.runtime.staging.is_empty());
    }
);

terminal_test!(terminal_input_rejects_a_same_size_upload_change, fixture, {
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    fixture.state.lock().unwrap().runtime.upload_tamper = true;

    let error = fixture
        .backend
        .write_terminal(input_request(&terminal, PRIVATE_INPUT))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    let state = fixture.state.lock().unwrap();
    assert!(state.runtime.terminals.inputs.is_empty());
    assert!(state.runtime.staging.is_empty());
});

terminal_test!(
    terminal_input_stages_exact_bytes_and_close_twice_retains_transcript,
    fixture,
    {
        let request = create_request();
        let terminal = fixture
            .backend
            .create_terminal(request.clone())
            .await
            .unwrap();
        let input = input_request(&terminal, PRIVATE_INPUT);
        assert!(!format!("{input:?}").contains("private-command-contents"));
        let before = fixture.captured().len();
        fixture.backend.write_terminal(input).await.unwrap();
        let calls = fixture.captured();
        let calls = &calls[before..];
        assert_eq!(
            calls
                .iter()
                .filter(|r| r.method == "GET"
                    && r.path == format!("/api/v1/sandboxes/{CAPTURE_SOURCE}"))
                .count(),
            1
        );
        assert_eq!(
            calls
                .iter()
                .filter(|r| r.method == "PUT"
                    && r.body["path"]
                        .as_str()
                        .is_some_and(|path| path.starts_with("/home/user/.sandbox-boat/")
                            && path.ends_with("/terminal-input")))
                .count(),
            1
        );

        for _ in 0..2 {
            fixture
                .backend
                .close_terminal(sandbox(), terminal.provider_ref.clone())
                .await
                .unwrap();
        }
        let output = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await
            .unwrap();
        assert_eq!(output.bytes, PRIVATE_INPUT);
        assert_eq!(output.state, TerminalState::Exited);
        assert!(!format!("{output:?} {terminal:?}").contains("private-command-contents"));
        assert!(!format!("{output:?} {terminal:?}").contains(&terminal.provider_log_path));
        let error = fixture
            .backend
            .write_terminal(input_request(&terminal, b"no delivery"))
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::TerminalStateConflict {
                state: TerminalState::Exited
            }
        ));

        let state = fixture.state.lock().unwrap();
        assert_eq!(state.runtime.terminals.inputs, [PRIVATE_INPUT]);
        assert!(state.runtime.staging.is_empty());
        for manifest in state.runtime.manifests.iter().filter(|item| {
            matches!(
                item["operation"].as_str(),
                Some("terminal_input" | "terminal_close")
            )
        }) {
            assert_eq!(
                manifest["expected"],
                json!({"boot_id":BOOT, "pid":PID, "start":START})
            );
            assert_eq!(manifest["terminal_id"], request.terminal_id.to_string());
        }
    }
);

terminal_test!(
    terminal_input_has_unknown_delivery_without_an_exact_normal_ack,
    fixture,
    {
        let terminal = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap();
        for response in [
            finished(0, &format!("{{\"extra\":\"{PRIVATE_OUTPUT}\"}}\n")),
            finished(0, "{}"),
            finished(0, "{"),
            finished(50, ""),
            Reply::json(
                200,
                json!({
                    "ok":true,"type":"command.finished","success":true,"exitCode":0,
                    "stdout":"{}\n","stderr":"","timedOut":true,"signal":null,
                }),
            ),
            Reply::json(503, json!({"message":PRIVATE_OUTPUT})),
        ] {
            fixture.state.lock().unwrap().runtime.terminals.input_reply = Some(response);
            let result = fixture
                .backend
                .write_terminal(input_request(&terminal, PRIVATE_INPUT))
                .await;
            let error = result.unwrap_err();
            assert!(matches!(error, Error::DeliveryUnknown));
            assert!(!format!("{error} {error:?}").contains(PRIVATE_OUTPUT));
            assert!(!format!("{error} {error:?}").contains("private-command-contents"));
            assert!(!format!("{error} {error:?}").contains(&terminal.provider_log_path));
            assert!(fixture.state.lock().unwrap().runtime.staging.is_empty());
        }
        assert_eq!(
            fixture.state.lock().unwrap().runtime.terminals.inputs,
            [PRIVATE_INPUT; 6]
        );
    }
);

terminal_test!(
    terminal_input_and_close_fail_closed_on_a_mutation_conflict,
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
            .input_conflict = true;
        let error = fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        let stale = ProviderRef::new(format!(
            "boat-pty-v1:{}:{PID}:0:{BOOT}",
            request.terminal_id
        ));
        let error = fixture
            .backend
            .close_terminal(sandbox(), stale)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert_eq!(
            fixture
                .backend
                .inspect_terminal(sandbox(), terminal.provider_ref)
                .await
                .unwrap()
                .state,
            TerminalState::Ready
        );
        let state = fixture.state.lock().unwrap();
        assert!(state.runtime.terminals.inputs.is_empty());
        assert!(state.runtime.staging.is_empty());
    }
);

terminal_test!(
    terminal_input_size_bound_is_checked_before_provider_access,
    fixture,
    {
        let request = create_request();
        let terminal = fixture.backend.create_terminal(request).await.unwrap();
        let calls = fixture.captured().len();
        let input = input_request(&terminal, &vec![0; TERMINAL_INPUT_MAX + 1]);
        assert!(matches!(
            fixture.backend.write_terminal(input).await,
            Err(Error::InputTooLarge {
                limit: TERMINAL_INPUT_MAX
            })
        ));
        assert_eq!(fixture.captured().len(), calls);
    }
);
