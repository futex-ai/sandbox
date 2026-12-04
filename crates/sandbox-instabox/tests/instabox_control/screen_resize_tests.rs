//! Resize results require a proven supervisor outcome and bounded output.

use super::{
    screen_support::{
        ACK, PRIVATE_STDERR, PRIVATE_STDOUT, ScreenFixture, assert_unavailable, assert_unconfirmed,
        oversized_stderr, oversized_stdout, with_stdout,
    },
    support::{runtime_state::Fault, screen_replies::ScreenReply},
};

#[tokio::test]
async fn screen_resize_maps_proven_failures_to_unavailable() {
    for (case, exit_code, stdout) in [
        (
            "invalid acknowledgment",
            0,
            br#"{"version":1,"width":1280,"height":800,"extra":"fixture-secret-stdout"}"#
                .as_slice(),
        ),
        ("helper failure", 3, PRIVATE_STDOUT.as_bytes()),
        ("group stop", 124, PRIVATE_STDOUT.as_bytes()),
    ] {
        let fixture = ScreenFixture::start().await;
        fixture.api.runtime(|runtime| {
            runtime.screen.resize.push_back(ScreenReply {
                stdout: stdout.to_vec(),
                stderr: PRIVATE_STDERR.as_bytes().to_vec(),
                exit_code,
            });
        });

        assert_unavailable(fixture.resize(None).await, case);
    }
}

#[tokio::test]
async fn screen_resize_keeps_the_fence_on_output_overflow() {
    for (case, stdout, stderr) in [
        (
            "stdout overflow",
            oversized_stdout(ACK),
            PRIVATE_STDERR.as_bytes().to_vec(),
        ),
        ("stderr overflow", ACK.to_vec(), oversized_stderr()),
    ] {
        let fixture = ScreenFixture::start().await;
        fixture.api.runtime(|runtime| {
            runtime.screen.resize.push_back(ScreenReply {
                stdout,
                stderr,
                exit_code: 0,
            });
        });

        assert_unconfirmed(fixture.resize(None).await, case);
    }
}

#[tokio::test]
async fn screen_resize_keeps_the_fence_without_trusted_completion() {
    for (case, exited, exit_code, fault) in [
        ("missing trusted completion", true, 0, Fault::MissingSuccess),
        ("signal with a reserved code", false, 124, Fault::None),
        ("unreserved launch failure", true, 1, Fault::None),
        ("SSE transport error", true, 0, Fault::Error),
    ] {
        let fixture = ScreenFixture::start().await;
        fixture.api.runtime(|runtime| {
            runtime.exited = exited;
            runtime.fault = fault;
            runtime.screen.resize.push_back(ScreenReply {
                stdout: ACK.to_vec(),
                stderr: PRIVATE_STDERR.as_bytes().to_vec(),
                exit_code,
            });
        });

        assert_unconfirmed(fixture.resize(None).await, case);
    }
}

#[tokio::test]
async fn screen_resize_keeps_the_fence_when_cleanup_is_refused() {
    let fixture = ScreenFixture::start().await;
    fixture.api.runtime(|runtime| {
        runtime.fault = Fault::WrongAttempt;
        runtime.files.cleanup_refusal = Some((503, "host_unavailable"));
        runtime.screen.resize.push_back(with_stdout(ACK));
    });

    assert_unconfirmed(
        fixture.resize(None).await,
        "wrong attempt and refused cleanup",
    );
    fixture.api.runtime(|runtime| {
        assert!(
            runtime
                .actions
                .ends_with(&["release", "terminate", "clean"])
        );
        assert_eq!(runtime.active_attempts(), 1);
    });
}
