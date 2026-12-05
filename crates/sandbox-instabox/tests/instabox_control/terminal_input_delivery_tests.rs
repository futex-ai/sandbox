//! Exact terminal delivery, normal acknowledgment evidence, and idempotent close.

use sandbox_interface::{Error, ProviderRef, ResourceKind, SandboxTerminals, TerminalState};
use serde_json::json;

use super::support::{
    runtime_routes::{exit, finished},
    state::provider_error,
    terminal_fixture::{TerminalFixture, create_request, input_request, output_request, sandbox},
    terminal_routes::{BOOT, PID, START, with_stdout},
    wire::Reply,
};

const PRIVATE_INPUT: &[u8] = b"private-command-contents\xff\0";
const PRIVATE_OUTPUT: &str = "private-helper-output";

#[tokio::test]
async fn terminal_input_and_idempotent_close_keep_exact_transcript_and_identity() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    let input = input_request(&terminal, PRIVATE_INPUT);
    assert!(!format!("{input:?}").contains("private-command-contents"));
    fixture.backend.write_terminal(input).await.unwrap();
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
    let debug = format!("{output:#?} {terminal:#?}");
    assert!(!debug.contains("private-command-contents"));
    assert!(!debug.contains(terminal.provider_ref.as_str()));
    assert!(!debug.contains(&terminal.provider_log_path));
    assert!(matches!(
        fixture
            .backend
            .write_terminal(input_request(&terminal, b"unreachable"))
            .await,
        Err(Error::TerminalStateConflict {
            state: TerminalState::Exited
        })
    ));
    fixture.api.runtime(|runtime| {
        assert_eq!(runtime.terminals.inputs, [PRIVATE_INPUT]);
        assert_eq!(runtime.active_attempts(), 0);
        for manifest in runtime.manifests.iter().filter(|row| {
            matches!(
                row["operation"].as_str(),
                Some("terminal_input" | "terminal_close")
            )
        }) {
            assert_eq!(
                manifest["expected"],
                json!({"boot_id":BOOT, "pid":PID, "start":START})
            );
            assert_eq!(manifest["terminal_id"], request.terminal_id.to_string());
            assert!(manifest.get("input").is_none());
        }
    });
}

#[tokio::test]
async fn terminal_input_has_unknown_delivery_without_an_exact_normal_ack() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let mut timed_out = exit(0);
    timed_out["stdout"] = json!("{}\n");
    timed_out["timedOut"] = json!(true);
    let mut stderr = exit(0);
    stderr["stdout"] = json!("{}\n");
    stderr["stderr"] = json!(PRIVATE_OUTPUT);
    let cases = [
        with_stdout(0, &format!("{{\"extra\":\"{PRIVATE_OUTPUT}\"}}\n")),
        with_stdout(0, "{}"),
        with_stdout(0, "{"),
        finished(50),
        with_stdout(44, PRIVATE_OUTPUT),
        with_stdout(46, PRIVATE_OUTPUT),
        with_stdout(51, PRIVATE_OUTPUT),
        Reply::json(200, timed_out),
        Reply::json(200, stderr),
        Reply::json(503, json!({"message":PRIVATE_OUTPUT})),
    ];
    let case_count = cases.len();
    for reply in cases {
        fixture
            .api
            .runtime(|runtime| runtime.terminals.input_reply = Some(reply));
        let result = fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await;
        assert!(matches!(result, Err(Error::DeliveryUnknown)));
        let diagnostics = format!("{:#?}", result.unwrap_err());
        for private in [
            PRIVATE_OUTPUT,
            "private-command-contents",
            &terminal.provider_log_path,
            terminal.provider_ref.as_str(),
        ] {
            assert!(!diagnostics.contains(private));
        }
        fixture
            .api
            .runtime(|runtime| assert_eq!(runtime.active_attempts(), 0));
    }
    fixture
        .api
        .runtime(|runtime| assert_eq!(runtime.terminals.inputs, vec![PRIVATE_INPUT; case_count]));
}

#[tokio::test]
async fn terminal_input_distinguishes_missing_terminal_from_pre_start_refusals() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    for (reply, expected) in [
        (finished(44), ResourceKind::Terminal),
        (
            provider_error(404, "not_found", false, None, None),
            ResourceKind::Sandbox,
        ),
    ] {
        fixture
            .api
            .runtime(|runtime| runtime.terminals.input_blocked = Some(reply));
        let result = fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await;
        assert!(matches!(result, Err(Error::NotFound { resource }) if resource == expected));
    }
    fixture.api.runtime(|runtime| {
        runtime.terminals.input_blocked =
            Some(provider_error(400, "bad_request", false, None, None))
    });
    assert!(matches!(
        fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await,
        Err(Error::Internal(_))
    ));
    fixture.api.runtime(|runtime| {
        runtime.terminals.input_blocked =
            Some(provider_error(429, "quota_exceeded", true, None, None))
    });
    assert!(matches!(
        fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await,
        Err(Error::BackendUnavailable { .. })
    ));
    fixture.api.runtime(|runtime| {
        assert!(runtime.terminals.inputs.is_empty());
        assert_eq!(runtime.active_attempts(), 0);
    });
}

#[tokio::test]
async fn terminal_input_and_close_fail_closed_on_a_mutation_conflict() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    for code in [46, 49] {
        fixture
            .api
            .runtime(|runtime| runtime.terminals.input_blocked = Some(finished(code)));
        assert!(matches!(
            fixture
                .backend
                .write_terminal(input_request(&terminal, PRIVATE_INPUT))
                .await,
            Err(Error::Internal(_))
        ));
    }
    fixture
        .api
        .runtime(|runtime| runtime.terminals.input_conflict = true);
    assert!(matches!(
        fixture
            .backend
            .write_terminal(input_request(&terminal, PRIVATE_INPUT))
            .await,
        Err(Error::Internal(_))
    ));
    let stale = ProviderRef::new(format!(
        "instabox-pty-v1:{}:{PID}:0:{BOOT}",
        request.terminal_id
    ));
    assert!(matches!(
        fixture.backend.close_terminal(sandbox(), stale).await,
        Err(Error::Internal(_))
    ));
    fixture.api.runtime(|runtime| {
        runtime.terminals.close_reply = Some(with_stdout(44, PRIVATE_OUTPUT));
    });
    assert!(matches!(
        fixture
            .backend
            .close_terminal(sandbox(), terminal.provider_ref.clone())
            .await,
        Err(Error::Internal(_))
    ));
    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref)
            .await
            .unwrap()
            .state,
        TerminalState::Ready
    );
    fixture.api.runtime(|runtime| {
        assert!(runtime.terminals.inputs.is_empty());
        assert_eq!(runtime.active_attempts(), 0);
    });
}
