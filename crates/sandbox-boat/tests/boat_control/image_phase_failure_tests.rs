//! Safe failure metadata and retained sources for image command failures.

use std::sync::Arc;

use futures_util::stream;
use sandbox_boat::{
    BoatSandboxBackend, runtime::configured::BoatRuntimeMock, transport::settings::BoatHttpSettings,
};
use sandbox_interface::{
    Error, ImageCommandFailure, ProcessStreamEvent, ProcessStreamOutcome, SandboxImagePreparation,
};
use unimock::{MockFn, Unimock, matching};

use super::support::{fixture::config, image_fixture, runtime_state::Fault, state::CAPTURE_SOURCE};

#[tokio::test]
async fn failed_setup_retains_the_source_and_omits_sensitive_diagnostics() {
    let fixture = image_fixture::start(&[(4097, 7)]).await;
    let mut request = image_fixture::request();
    request.input_files.push(image_fixture::input(
        "private-stage-path",
        b"private-stage-bytes",
    ));
    let error = fixture
        .backend
        .prepare_image(request.clone())
        .await
        .unwrap_err();
    assert!(
        matches!(
            &error,
            Error::ImageSetupFailed {
                command: Some(ImageCommandFailure {
                    exit_code: Some(7),
                    exited: true,
                    output_bytes: 4096,
                    output_truncated: true,
                }),
                retained_sandbox: Some(source),
            } if source.sandbox_id == request.sandbox_id && source.provider_ref == request.source_provider_ref
        ),
        "{error:?}"
    );
    for diagnostic in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
        format!("{request:?}"),
        format!("{request:#?}"),
    ] {
        for secret in [
            "private-setup-data",
            "private-check-path",
            "private-stage-bytes",
            "private-stage-path",
            "/workspace",
            CAPTURE_SOURCE,
            "fixture-key",
        ] {
            assert!(!diagnostic.contains(secret), "diagnostic exposed {secret}");
        }
    }
    let state = fixture.state.lock().unwrap();
    assert_eq!(
        image_fixture::phase_scripts(&state.runtime.manifests),
        ["set -eu\nprintf 'private-setup-data'"]
    );
    assert_eq!(state.runtime.processes.len(), 1);
}

#[tokio::test]
async fn failed_verification_retains_the_source_and_stops_later_commands() {
    let fixture = image_fixture::start(&[(0, 0), (0, 0), (11, -15)]).await;
    let mut request = image_fixture::request();
    request.verify_commands = ["test -f first", "kill -TERM $$", "touch later"]
        .map(str::to_owned)
        .to_vec();
    let error = fixture
        .backend
        .prepare_image(request.clone())
        .await
        .unwrap_err();
    assert!(
        matches!(
            &error,
            Error::ImageVerificationFailed {
                index: 1,
                command: Some(ImageCommandFailure {
                    exit_code: Some(15),
                    exited: false,
                    output_bytes: 11,
                    output_truncated: false,
                }),
                retained_sandbox: Some(source),
            } if source.sandbox_id == request.sandbox_id && source.provider_ref == request.source_provider_ref
        ),
        "{error:?}"
    );
    let state = fixture.state.lock().unwrap();
    assert_eq!(
        image_fixture::phase_scripts(&state.runtime.manifests),
        [
            "set -eu\nprintf 'private-setup-data'",
            "set -eu\ntest -f first",
            "set -eu\nkill -TERM $$",
        ]
    );
    assert_eq!(state.runtime.processes.len(), 3);
}

#[tokio::test]
async fn unconfirmed_completion_fails_without_exposing_process_output() {
    let fixture = image_fixture::start(&[(0, 0)]).await;
    fixture.state.lock().unwrap().runtime.fault = Fault::MissingSuccess;
    let error = fixture
        .backend
        .prepare_image(image_fixture::request())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    assert_eq!(fixture.state.lock().unwrap().runtime.processes.len(), 1);

    let fixture = image_fixture::start(&[]).await;
    {
        let mut state = fixture.state.lock().unwrap();
        state.runtime.stdout.clear();
        state.runtime.stderr = b"secret-output\0\xff".to_vec();
    }
    let error = fixture
        .backend
        .prepare_image(image_fixture::request())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::BackendUnavailable { .. }));
    for diagnostic in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
    ] {
        assert!(!diagnostic.contains("secret-output"));
    }
    assert_eq!(fixture.state.lock().unwrap().runtime.processes.len(), 1);
}

#[tokio::test]
async fn expired_phase_retains_partial_capture_and_has_no_exit_status() {
    let fixture = image_fixture::start(&[]).await;
    let runtime = Unimock::new(
        BoatRuntimeMock::stream_process
            .some_call(matching!(_))
            .answers(&|_, _| {
                Ok(Box::pin(stream::iter([
                    ProcessStreamEvent::Started { pid: 3 },
                    ProcessStreamEvent::Stdout(vec![0; 2]),
                    ProcessStreamEvent::Outcome(ProcessStreamOutcome::DeadlineExpired),
                ])))
            }),
    );
    let backend = BoatSandboxBackend::with_clients(
        config(&fixture.origin),
        Arc::new(fixture.control(BoatHttpSettings::default())),
        Arc::new(runtime),
    );
    let request = image_fixture::request();
    let error = backend.prepare_image(request.clone()).await.unwrap_err();
    assert!(
        matches!(
            &error,
            Error::ImageSetupFailed {
                command: Some(ImageCommandFailure {
                    exit_code: None,
                    exited: false,
                    output_bytes: 2,
                    output_truncated: false,
                }),
                retained_sandbox: Some(source),
            } if source.sandbox_id == request.sandbox_id && source.provider_ref == request.source_provider_ref
        ),
        "{error:?}"
    );
}
