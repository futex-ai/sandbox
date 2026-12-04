//! Typed image failures, preserved source identity, and private diagnostics.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{
    BackendPrepareImageRequest, Error, ImageCommandFailure, SandboxImagePreparation,
};
use tokio::{sync::Notify, time::advance};

use super::{
    image_tests::{
        assert_source_io_only, helper_reply, input, maintenance_steps, phase_scripts, ready_source,
    },
    support::{
        API_KEY, Action, Fault, Frame, PollStep, Reply, manual_time,
        runtime_image::{self, STEPS},
    },
};

#[tokio::test]
async fn image_file_rejection_stops_before_setup_and_retains_the_source() {
    let (fixture, mut request) = ready_source().await;
    request.input_files.push(input("file", b"data"));
    fixture
        .server
        .runtime_fault(Action::Write, Fault::FileCode(46));
    let result = fixture.backend.prepare_image(request).await;
    assert!(matches!(result, Err(Error::FileNotRegular)), "{result:?}");
    assert!(phase_scripts(&fixture).is_empty());
    assert!(maintenance_steps(&fixture).is_empty());
    assert_source_io_only(&fixture);
}

#[tokio::test]
async fn image_setup_failure_retains_the_source_and_reports_metadata_only() {
    let (fixture, mut request) = ready_source().await;
    request.setup_script = "printf 'private-setup-text'; exit 7".to_owned();
    request
        .input_files
        .push(input("private-stage-path", b"private-stage-bytes"));
    request.verify_commands = vec!["test -f /tmp/private-verification-path".to_owned()];
    fixture.server.fixed_polls(vec![PollStep::running(vec![
        Frame::Start(123),
        Frame::Stdout(vec![0; 4097]),
        Frame::Stderr(b"7\n".to_vec()),
        Frame::Exit(0, true),
        Frame::Success,
    ])]);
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
                    exit_code: Some(7), exited: true, output_bytes: 4096, output_truncated: true,
                }),
                retained_sandbox: Some(retained),
            } if retained.sandbox_id == request.sandbox_id && retained.provider_ref == request.source_provider_ref
        ),
        "{error:?}"
    );
    assert_eq!(
        phase_scripts(&fixture),
        ["set -eu\nprintf 'private-setup-text'; exit 7"]
    );
    assert!(maintenance_steps(&fixture).is_empty());
    assert_source_io_only(&fixture);
    assert_private(&request, &error);
}

#[tokio::test]
async fn image_verification_failure_reports_its_index_and_skips_later_work() {
    let (fixture, mut request) = ready_source().await;
    request.verify_commands = ["printf first", "kill -TERM $$", "printf later"]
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
                    exit_code: Some(15), exited: false, output_bytes: 0, output_truncated: false,
                }),
                retained_sandbox: Some(retained),
            } if retained.sandbox_id == request.sandbox_id && retained.provider_ref == request.source_provider_ref
        ),
        "{error:?}"
    );
    assert_eq!(
        phase_scripts(&fixture),
        [
            "set -eu\ntrue",
            "set -eu\nprintf first",
            "set -eu\nkill -TERM $$"
        ]
    );
    assert!(maintenance_steps(&fixture).is_empty());
    assert_source_io_only(&fixture);
}

#[tokio::test]
async fn image_setup_requires_confirmed_exit_and_hides_invalid_output() {
    for (status, normal) in [
        (b"0\n".as_slice(), false),
        (b"private-output\0\xff".as_slice(), true),
    ] {
        let (fixture, request) = ready_source().await;
        fixture.server.fixed_polls(vec![PollStep::running(vec![
            Frame::Start(123),
            Frame::Stderr(status.to_vec()),
            Frame::Exit(0, normal),
            Frame::Success,
        ])]);
        let error = fixture
            .backend
            .prepare_image(request.clone())
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::BackendUnavailable { .. }),
            "{error:?}"
        );
        assert_eq!(phase_scripts(&fixture), ["set -eu\ntrue"]);
        assert!(maintenance_steps(&fixture).is_empty());
        assert_private(&request, &error);
    }
}

#[tokio::test]
async fn image_setup_deadline_retains_capture_counts_without_an_exit_status() {
    manual_time(async {
        let (fixture, request) = ready_source().await;
        fixture.server.fixed_polls(vec![
            PollStep::running(vec![Frame::Start(123), Frame::Stdout(vec![0; 11])]),
            PollStep::running(Vec::new()).gated(Arc::new(Notify::new())),
        ]);
        let preparation = fixture.backend.prepare_image(request.clone());
        let clock = async {
            fixture.server.wait_action(Action::Poll, 3).await;
            advance(Duration::from_millis(300_001)).await;
        };
        let (result, ()) = tokio::join!(preparation, clock);
        assert!(matches!(
            &result,
            Err(Error::ImageSetupFailed {
                command: Some(ImageCommandFailure {
                    exit_code: None, exited: false, output_bytes: 11, output_truncated: false,
                }),
                retained_sandbox: Some(retained),
            }) if retained.sandbox_id == request.sandbox_id && retained.provider_ref == request.source_provider_ref
        ), "{result:?}");
        assert_eq!(phase_scripts(&fixture), ["set -eu\ntrue"]);
        assert!(maintenance_steps(&fixture).is_empty());
        assert!(fixture.server.runtime_actions().ends_with(&[Action::Terminate, Action::Abandon]));
        assert_source_io_only(&fixture);
    }).await;
}

#[tokio::test]
async fn image_scrub_stops_at_each_unconfirmed_step_and_hides_helper_output() {
    for (index, &step) in STEPS[..3].iter().enumerate() {
        let (fixture, request) = ready_source().await;
        fixture.server.runtime_fault(
            step,
            Fault::Reply(helper_reply(0, "private-output", "", false)),
        );
        let error = fixture
            .backend
            .prepare_image(request.clone())
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::ImageScrubFailed),
            "{step:?}: {error:?}"
        );
        assert_eq!(maintenance_steps(&fixture), STEPS[..=index]);
        assert_source_io_only(&fixture);
        assert_private(&request, &error);
    }
}

#[tokio::test]
async fn image_measurement_rejects_partial_malformed_and_unavailable_totals() {
    let total = runtime_image::acknowledgment(Action::ImageMeasure);
    let cases = [
        helper_reply(49, total, "", false),
        helper_reply(0, total, "private-output", false),
        helper_reply(0, total, "", true),
        helper_reply(0, "__SANDBOX_IMAGE_SIZE__=0", "", false),
        helper_reply(0, "__SANDBOX_IMAGE_SIZE__=18446744073709551616", "", false),
        helper_reply(0, &format!("{total}\nprivate-output"), "", false),
        Reply::error(502, "provisioning_failed"),
    ];
    for reply in cases {
        let (fixture, request) = ready_source().await;
        fixture
            .server
            .runtime_fault(Action::ImageMeasure, Fault::Reply(reply));
        let error = fixture
            .backend
            .prepare_image(request.clone())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::ImageSizeUnavailable), "{error:?}");
        assert_eq!(maintenance_steps(&fixture), STEPS);
        assert_source_io_only(&fixture);
        assert_private(&request, &error);
    }
}

fn assert_private(request: &BackendPrepareImageRequest, error: &Error) {
    for message in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
        format!("{request:?}"),
        format!("{request:#?}"),
    ] {
        for private in [
            "private-setup-text",
            "private-verification-path",
            "private-stage-path",
            "private-stage-bytes",
            "private-output",
            "private-error-path",
            API_KEY,
            request.source_provider_ref.as_str(),
        ] {
            assert!(!message.contains(private), "diagnostic exposed {private}");
        }
    }
}
