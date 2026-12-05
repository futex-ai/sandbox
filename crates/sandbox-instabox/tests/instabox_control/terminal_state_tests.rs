//! Validation and failure reporting for durable terminal records.

use std::time::Duration;

use sandbox_interface::{
    BackendOutputRequest, Error, FILE_TRANSFER_MAX_BYTES, ProviderRef, ResourceKind,
    SandboxTerminals, TerminalState,
};
use serde_json::json;

use super::{
    runtime_timing_tests::ManualClock,
    support::{
        runtime_routes::finished,
        state::{MACHINE_ID, provider_error},
        terminal_fixture::{
            TerminalFixture, command, create_request, download_requests, expected_ref,
            output_request, sandbox,
        },
        terminal_routes::{BOOT, PID, START, STORAGE, log_key, with_stdout},
    },
};

#[tokio::test]
async fn terminal_identity_checks_records_during_reads_and_inspection() {
    let fixture = TerminalFixture::start().await;
    let request = create_request();
    let terminal = fixture
        .backend
        .create_terminal(request.clone())
        .await
        .unwrap();
    let record = fixture.api.runtime(|runtime| {
        runtime.terminals.records[&(MACHINE_ID.to_owned(), request.terminal_id.to_string())]
            .wire
            .clone()
    });
    let mut unknown = record.clone();
    unknown["schema"] = json!("sandbox-instabox-terminal-identity-v2");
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
        finished(49),
        with_stdout(0, "{private-malformed-output"),
        with_stdout(0, &unknown.to_string()),
        with_stdout(0, &positional.to_string()),
    ] {
        fixture
            .api
            .runtime(|runtime| runtime.terminals.identity_reply = Some(reply));
        let result = fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await;
        assert!(matches!(result, Err(Error::Internal(_))));
        assert!(!format!("{result:?}").contains("private-malformed-output"));
    }
    let mut mismatched = record;
    mismatched["start"] = json!("0");
    let before = fixture.api.captured().len();
    let before_actions = fixture.api.runtime(|runtime| {
        runtime.files.contents.insert(
            log_key(MACHINE_ID, &request.terminal_id.to_string()),
            b"pending output".to_vec(),
        );
        runtime.terminals.identity_record_override = Some(mismatched);
        runtime.actions.len()
    });
    assert!(matches!(
        fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await,
        Err(Error::Internal(_))
    ));
    assert_eq!(
        fixture
            .api
            .runtime(|runtime| runtime.actions[before_actions..].to_vec()),
        ["bootstrap", "terminal-identity", "clean"]
    );
    assert_eq!(
        download_requests(&fixture.api.captured()[before..]).count(),
        0
    );
    let before = fixture.api.captured().len();
    let before_actions = fixture.api.runtime(|runtime| runtime.actions.len());
    let _clock = ManualClock::pause();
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
        assert_eq!(
            runtime.actions[before_actions..],
            ["bootstrap", "terminal-identity", "clean"]
        );
    });
    let captured = fixture.api.captured();
    let identity = captured[before..]
        .iter()
        .find(|row| command(row).ends_with(" terminal-identity"))
        .unwrap();
    assert_eq!(identity.body["timeoutSeconds"], 14);
}

#[tokio::test]
async fn terminal_bounds_paths_and_provider_references_fail_before_provider_access() {
    let fixture = TerminalFixture::start().await;
    let mut request = create_request();
    request.provider_log_limit = FILE_TRANSFER_MAX_BYTES + 1;
    for result in [
        fixture
            .backend
            .create_terminal(request.clone())
            .await
            .map(Some),
        fixture
            .backend
            .recover_terminal_create(request.clone())
            .await,
    ] {
        assert!(matches!(
            result,
            Err(Error::InvalidLength {
                field: "provider_log_limit",
                minimum: 0,
                maximum: FILE_TRANSFER_MAX_BYTES,
            })
        ));
    }
    let mut read = BackendOutputRequest {
        sandbox_provider_ref: sandbox(),
        terminal_provider_ref: expected_ref(request.terminal_id),
        provider_log_path: format!("{STORAGE}/{}.log", request.terminal_id),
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
    read.provider_log_limit = FILE_TRANSFER_MAX_BYTES + 1;
    assert!(matches!(
        fixture.backend.read_terminal(read.clone()).await,
        Err(Error::InvalidLength {
            field: "provider_log_limit",
            ..
        })
    ));
    read.provider_log_limit = 8192;
    read.max_bytes = FILE_TRANSFER_MAX_BYTES + 1;
    assert!(matches!(
        fixture.backend.read_terminal(read.clone()).await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES
        })
    ));
    read.max_bytes = 4096;
    read.provider_log_path = "/private/untrusted/terminal-path".to_owned();
    let result = fixture.backend.read_terminal(read.clone()).await;
    assert!(matches!(
        result,
        Err(Error::InvalidFilePath {
            field: "provider_log_path"
        })
    ));
    assert!(!format!("{read:?} {result:?}").contains(&read.provider_log_path));
    let id = request.terminal_id;
    for reference in [
        format!("boat-pty-v1:{id}:{PID}:{START}:{BOOT}"),
        format!("instabox-pty-v1:{id}:{PID}:{START}:{BOOT}:extra"),
        format!("instabox-pty-v1:{id}:0:{START}:{BOOT}"),
        format!("instabox-pty-v1:{id}:0{PID}:{START}:{BOOT}"),
        format!("instabox-pty-v1:{id}:2147483648:{START}:{BOOT}"),
        format!("instabox-pty-v1:{id}:{PID}:0{START}:{BOOT}"),
        format!("instabox-pty-v1:{id}:{PID}:{START}:00000000-0000-0000-0000-00000000000A"),
        format!(
            "instabox-pty-v1:{}:{PID}:{START}:{BOOT}",
            id.to_string().replace('-', "")
        ),
    ] {
        let error = fixture
            .backend
            .inspect_terminal(sandbox(), ProviderRef::new(&reference))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert!(!format!("{error} {error:?}").contains(&reference));
    }
    assert!(fixture.api.captured().is_empty());
}

#[tokio::test]
async fn terminal_provider_absence_during_identity_is_not_record_absence() {
    let fixture = TerminalFixture::start().await;
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    fixture.api.runtime(|runtime| {
        runtime.terminals.identity_reply = Some(provider_error(404, "not_found", false, None, None))
    });
    let error = fixture
        .backend
        .inspect_terminal(sandbox(), terminal.provider_ref.clone())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        Error::NotFound {
            resource: ResourceKind::Sandbox
        }
    ));
    for (status, code) in [(404, "not_found"), (400, "bad_request")] {
        let before_actions = fixture.api.runtime(|runtime| {
            runtime.terminals.identity_reply =
                Some(provider_error(status, code, false, None, None));
            runtime.actions.len()
        });
        let result = fixture
            .backend
            .read_terminal(output_request(&terminal))
            .await;
        let expected = match status {
            404 => matches!(
                result,
                Err(Error::NotFound {
                    resource: ResourceKind::Sandbox
                })
            ),
            _ => matches!(result, Err(Error::Internal(_))),
        };
        assert!(expected, "exec HTTP {status}: {result:?}");
        assert_eq!(
            fixture
                .api
                .runtime(|runtime| runtime.actions[before_actions..].to_vec()),
            ["bootstrap", "terminal-identity", "clean"]
        );
    }
    fixture
        .api
        .runtime(|runtime| runtime.terminals.identity_reply = Some(with_stdout(44, "unexpected")));
    assert!(matches!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref)
            .await,
        Err(Error::BackendUnavailable { .. })
    ));
}
