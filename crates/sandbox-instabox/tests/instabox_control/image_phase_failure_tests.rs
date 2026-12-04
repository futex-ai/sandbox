//! Failure facts, retained sources, and redacted workload diagnostics.

use std::time::Duration;

use sandbox_interface::{
    BackendPrepareImageRequest, Error, IMAGE_COMMAND_OUTPUT_MAX_BYTES, ImageCommandFailure,
    RealizeImageFileInput, RetainedSandboxRef, SandboxImagePreparation,
};

use super::{
    runtime_timing_tests::ManualClock,
    support::{image_fixture, image_phases::PhaseReply, runtime_state::Fault, state::MACHINE_ID},
};

const INPUT_ROOT: &str = "/workspace/private-image-root";
const INPUT_PATH: &str = "private-image-file";
const INPUT_BYTES: &str = "private-image-input-bytes";
const SETUP: &str = "echo private-setup-script; exit 7";
const VERIFY: &str = "echo private-verification-script";

#[tokio::test]
async fn image_setup_failure_retains_the_source_and_reports_only_bounded_capture_facts() {
    let fixture = image_fixture::start().await;
    let mut request = image_fixture::request();
    request.setup_script = SETUP.to_owned();
    request.verify_commands = vec![VERIFY.to_owned()];
    request.input_files = vec![RealizeImageFileInput {
        root: INPUT_ROOT.to_owned(),
        path: INPUT_PATH.to_owned(),
        bytes: INPUT_BYTES.as_bytes().to_vec(),
    }];
    let source = retained(&request);
    fixture.runtime(|runtime| {
        runtime.image.phases.extend([
            PhaseReply::capture(IMAGE_COMMAND_OUTPUT_MAX_BYTES + 1, 7),
            PhaseReply::capture(0, 0),
        ])
    });

    let result = fixture.backend().prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::ImageSetupFailed {
        command: Some(ImageCommandFailure { exit_code: Some(7), exited: true,
            output_bytes: IMAGE_COMMAND_OUTPUT_MAX_BYTES, output_truncated: true }),
        retained_sandbox: Some(ref retained),
    }) if retained == &source),
        "{result:?}"
    );
    assert_redacted(&result.unwrap_err());
    fixture.runtime(|runtime| {
        assert_eq!(
            runtime.image.phases.len(),
            1,
            "verification ran after a failed setup"
        );
        assert!(runtime.image.calls.is_empty());
    });
    assert_eq!(fixture.machine_count(), 1);
}

#[tokio::test]
async fn image_verification_failure_reports_the_index_and_signaled_shell_before_scrub() {
    let fixture = image_fixture::start().await;
    let mut request = image_fixture::request();
    request.verify_commands = ["true", VERIFY, "true"].map(str::to_owned).into();
    let source = retained(&request);
    fixture.runtime(|runtime| {
        runtime.image.phases.extend([
            PhaseReply::capture(0, 0),
            PhaseReply::capture(0, 0),
            PhaseReply::capture(31, -9),
            PhaseReply::capture(0, 0),
        ])
    });

    let result = fixture.backend().prepare_image(request).await;
    assert!(
        matches!(result, Err(Error::ImageVerificationFailed {
        index: 1, command: Some(ImageCommandFailure { exit_code: Some(9), exited: false,
            output_bytes: 31, output_truncated: false }),
        retained_sandbox: Some(ref retained),
    }) if retained == &source),
        "{result:?}"
    );
    assert_redacted(&result.unwrap_err());
    fixture.runtime(|runtime| {
        assert_eq!(
            runtime.image.phases.len(),
            1,
            "verification ran after a failed verification"
        );
        assert!(runtime.image.calls.is_empty());
    });
}

#[tokio::test]
async fn invalid_image_capture_frames_or_abnormal_wrapper_exit_are_backend_failures() {
    for (case, broken) in [
        (
            "raw output",
            PhaseReply {
                stdout: INPUT_BYTES.as_bytes().to_vec(),
                ..PhaseReply::capture(0, 0)
            },
        ),
        (
            "malformed status",
            PhaseReply {
                stderr: b"invalid\n".to_vec(),
                ..PhaseReply::capture(0, 0)
            },
        ),
        (
            "wrapper exit",
            PhaseReply {
                exit_code: 1,
                ..PhaseReply::capture(0, 0)
            },
        ),
        (
            "wrapper signal",
            PhaseReply {
                exited: false,
                ..PhaseReply::capture(0, 0)
            },
        ),
    ] {
        let fixture = image_fixture::start().await;
        fixture.runtime(|runtime| runtime.image.phases.push_back(broken));
        let result = fixture
            .backend()
            .prepare_image(image_fixture::request())
            .await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { .. })),
            "{case}: {result:?}"
        );
        assert_redacted(&result.unwrap_err());
        assert!(fixture.runtime(|runtime| runtime.image.calls.is_empty()));
    }
}

#[tokio::test]
async fn image_setup_deadline_preserves_the_source_with_no_observed_exit_code() {
    let fixture = image_fixture::start().await;
    let opened = fixture.runtime(|runtime| {
        runtime.fault = Fault::Silent;
        runtime.opened.clone()
    });
    let request = image_fixture::request();
    let source = retained(&request);
    let backend = fixture.backend();
    let mut work = tokio::spawn(async move { backend.prepare_image(request).await });
    tokio::select! {
        () = opened.notified() => {}
        result = &mut work => panic!("setup settled before opening its attach stream: {result:?}"),
    }
    let clock = ManualClock::pause();
    assert!(!work.is_finished());
    tokio::time::advance(Duration::from_secs(300)).await;
    drop(clock);

    let result = work.await.unwrap();
    assert!(
        matches!(result, Err(Error::ImageSetupFailed {
        command: Some(ImageCommandFailure { exit_code: None, exited: false,
            output_bytes: 0, output_truncated: false }),
        retained_sandbox: Some(ref retained),
    }) if retained == &source),
        "{result:?}"
    );
    assert!(fixture.runtime(|runtime| runtime.image.calls.is_empty()));
}

fn retained(request: &BackendPrepareImageRequest) -> RetainedSandboxRef {
    RetainedSandboxRef {
        sandbox_id: request.sandbox_id,
        provider_ref: request.source_provider_ref.clone(),
    }
}

fn assert_redacted(error: &Error) {
    for diagnostic in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
    ] {
        for private in [
            SETUP,
            VERIFY,
            INPUT_ROOT,
            INPUT_PATH,
            INPUT_BYTES,
            MACHINE_ID,
            "fixture-key",
        ] {
            assert!(
                !diagnostic.contains(private),
                "diagnostic leaked fixture data"
            );
        }
    }
}
