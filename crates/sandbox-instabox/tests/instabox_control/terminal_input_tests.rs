//! Input bounds and verified staging on the local TLS provider.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{Error, SandboxTerminals, TERMINAL_INPUT_MAX_BYTES};
use sandbox_runtime_assets::trusted_runtime::staged::digest;

use super::support::{
    file_state::UploadFault,
    terminal_fixture::{
        TerminalFixture, command, create_request, gate_count, input_request, terminal_inputs,
    },
};

const PRIVATE_INPUT: &[u8] = b"private-command-contents\xff\0";
const INLINE_BOUND: usize = 786_432;

#[tokio::test]
async fn terminal_input_reports_expiry_before_dispatch_as_unavailable() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    fixture
        .api
        .runtime(|runtime| runtime.terminals.input_expired = true);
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
async fn terminal_input_rejects_changed_upload_bytes_and_unverified_acknowledgments() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let input = input_request(&terminal, &vec![7; INLINE_BOUND + 1]);
    for (tamper, fault, expected_dispatches) in
        [(true, None, 1), (false, Some(UploadFault::Digest), 0)]
    {
        fixture.api.runtime(|runtime| {
            runtime.terminals.tamper_staged_input = tamper;
            runtime.files.upload_fault = fault;
        });
        let before = fixture.api.captured().len();
        assert!(matches!(
            fixture.backend.write_terminal(input.clone()).await,
            Err(Error::BackendUnavailable { .. })
        ));
        assert_eq!(
            terminal_inputs(&fixture.api.captured()[before..]).len(),
            expected_dispatches
        );
        fixture.api.runtime(|runtime| {
            assert!(runtime.terminals.inputs.is_empty());
            assert_eq!(runtime.active_attempts(), 0);
        });
    }
}

#[tokio::test]
async fn terminal_input_uses_inline_boundary_then_one_staged_upload_through_four_mib() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    for (size, uploads, stdin_len) in [
        (786_432, 0, Some(1_048_576)),
        (786_433, 1, None),
        (4_194_304, 1, None),
    ] {
        let bytes = vec![0xff; size];
        let before = fixture.api.captured().len();
        let result = fixture
            .backend
            .write_terminal(input_request(&terminal, &bytes))
            .await;
        assert!(result.is_ok(), "{size} bytes must be delivered: {result:?}");
        let captured = fixture.api.captured();
        let calls = &captured[before..];
        assert_eq!(gate_count(calls), 1);
        let uploads_seen = calls
            .iter()
            .filter(|row| row.method == "PUT")
            .collect::<Vec<_>>();
        assert_eq!(uploads_seen.len(), uploads);
        for upload in uploads_seen {
            assert!(upload.path.contains("/files?"));
            assert!(upload.path.ends_with("terminal-input&mode=0600"));
            assert!(
                upload
                    .path
                    .contains("%2Fdata%2Fhome%2F.sandbox-instabox%2F")
            );
            assert_eq!(upload.raw_body, bytes);
        }
        let inputs = terminal_inputs(calls);
        assert_eq!(inputs.len(), 1);
        assert_eq!(
            inputs[0]
                .body
                .get("stdin")
                .and_then(|v| v.as_str())
                .map(str::len),
            stdin_len
        );
        assert_eq!(
            command(inputs[0]).contains(" terminal-input 'stdin:"),
            stdin_len.is_some()
        );
        let bundle = calls
            .iter()
            .filter(|row| command(row).contains(" boundary_entry "))
            .map(|row| {
                let bytes = STANDARD
                    .decode(row.body["stdin"].as_str().unwrap())
                    .unwrap();
                serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
            })
            .find(|bundle| bundle["manifest"]["operation"] == "terminal_input")
            .unwrap();
        let manifest = &bundle["manifest"];
        assert_eq!(manifest.as_object().unwrap().len(), 6);
        assert_eq!(manifest["expected_size"], size);
        assert_eq!(manifest["expected_digest"], digest(&bytes));
        fixture.api.runtime(|runtime| {
            assert_eq!(runtime.terminals.inputs.last(), Some(&bytes));
            assert_eq!(runtime.active_attempts(), 0);
        });
    }
}

#[tokio::test]
async fn terminal_input_size_bound_is_checked_before_provider_access() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let calls = fixture.api.captured().len();
    let input = input_request(&terminal, &vec![0; 4_194_305]);
    assert!(matches!(
        fixture.backend.write_terminal(input).await,
        Err(Error::InputTooLarge {
            limit: TERMINAL_INPUT_MAX_BYTES
        })
    ));
    assert_eq!(fixture.api.captured().len(), calls);
}
