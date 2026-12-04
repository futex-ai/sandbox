//! Ordered file staging, workload execution, and runtime access over TLS.

use std::time::Duration;

use sandbox_interface::{
    BackendPreparedImage, Error, IMAGE_COMMAND_OUTPUT_MAX_BYTES, RealizeImageFileInput,
    SandboxImagePreparation, SandboxState,
};
use sandbox_runtime_assets::trusted_runtime::image;
use serde_json::json;

use super::{
    runtime_access_tests::{logged, logs},
    runtime_timing_tests::ManualClock,
    support::{
        image_fixture,
        image_phases::PhaseReply,
        image_routes::{self, ENTRIES, SIZE},
        resumable::observation,
        state::MACHINE_ID,
        wire::ReplyHold,
    },
};

#[tokio::test]
async fn image_preparation_writes_files_before_running_ordered_capture_wrappers() {
    let fixture = image_fixture::start().await;
    let mut request = image_fixture::request();
    request.input_files = ["first", "second"]
        .map(|path| RealizeImageFileInput {
            root: "/workspace".to_owned(),
            path: path.to_owned(),
            bytes: path.as_bytes().to_vec(),
        })
        .into();
    request.setup_script = "test -f /workspace/first".to_owned();
    request.verify_commands = vec!["pwd".to_owned(), "test -f /workspace/second".to_owned()];
    let source_provider_ref = request.source_provider_ref.clone();
    fixture.runtime(|runtime| {
        runtime.image.phases.extend([
            PhaseReply::capture(0, 0),
            PhaseReply::capture(12, 0),
            PhaseReply::capture(0, 0),
        ])
    });

    let _clock = ManualClock::pause();
    let result = fixture.backend().prepare_image(request).await;
    let expected = BackendPreparedImage {
        source_provider_ref,
        size_bytes: SIZE,
    };
    assert!(
        matches!(result, Ok(ref prepared) if prepared == &expected),
        "{result:?}"
    );

    fixture.runtime(|runtime| {
        let ordered: Vec<_> = runtime
            .actions
            .iter()
            .copied()
            .filter(|action| matches!(*action, "write" | "release"))
            .collect();
        assert_eq!(ordered, ["write", "write", "release", "release", "release"]);
        assert_eq!(runtime.manifests.len(), 5);
        for (manifest, path) in runtime.manifests[..2].iter().zip(["first", "second"]) {
            assert_eq!(manifest["operation"], "write");
            assert_eq!(manifest["root"], "/workspace");
            assert_eq!(manifest["path"], path);
            let key = (
                MACHINE_ID.to_owned(),
                "/workspace".to_owned(),
                path.to_owned(),
            );
            assert_eq!(runtime.files.contents[&key], path.as_bytes());
        }
        let scripts = [
            "set -eu\ntest -f /workspace/first",
            "set -eu\npwd",
            "set -eu\ntest -f /workspace/second",
        ];
        let capture_limit = IMAGE_COMMAND_OUTPUT_MAX_BYTES.to_string();
        for (manifest, script) in runtime.manifests[2..].iter().zip(scripts) {
            let args = [
                "-I",
                "-S",
                "-c",
                image::CAPTURE_SOURCE,
                &capture_limit,
                script,
            ];
            assert_eq!(
                *manifest,
                json!({
                    "operation": "process",
                    "command": "/usr/bin/python3",
                    "args": args,
                    "cwd": null,
                    "envs": {},
                    "timeout_ms": 300_000,
                })
            );
        }
        assert!(runtime.image.phases.is_empty());
        assert_eq!(
            runtime.image.calls.last().unwrap().arguments,
            ["/", "/data"]
        );
    });
    for call in fixture.captured().into_iter().filter(|call| {
        call.headers
            .get("accept")
            .is_some_and(|value| value == "text/event-stream")
    }) {
        assert_eq!(call.body["timeoutSeconds"], 300);
    }
}

#[tokio::test]
async fn image_setup_accepts_a_silent_attach_until_just_before_its_deadline() {
    let fixture = image_fixture::start().await;
    let hold = ReplyHold::default();
    fixture.runtime(|runtime| runtime.stream_headers_hold = Some(hold.clone()));
    let backend = fixture.backend();
    let _clock = ManualClock::pause();
    let preparation = backend.prepare_image(image_fixture::request());
    tokio::pin!(preparation);
    tokio::select! {
        () = hold.received.notified() => {}
        result = &mut preparation => panic!("setup settled before the attach reply: {result:?}"),
    }
    tokio::time::advance(Duration::from_millis(299_999)).await;
    hold.resume.notify_one();
    let result = preparation.await;
    assert!(
        matches!(
            result,
            Ok(BackendPreparedImage {
                size_bytes: SIZE,
                ..
            })
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn image_scrub_refuses_a_manual_suspend_but_allows_provider_wake_between_steps() {
    for trigger in ["request", "idle"] {
        let fixture = image_fixture::start().await;
        let hold = ReplyHold::default();
        fixture.runtime(|runtime| {
            runtime.image.replies.insert(
                ENTRIES[0],
                image_routes::held_success(ENTRIES[0], hold.clone()),
            );
        });
        let backend = fixture.backend();
        let preparation = backend.prepare_image(image_fixture::request());
        tokio::pin!(preparation);
        let result = tokio::select! {
            result = &mut preparation => panic!("scrub settled before the suspend: {result:?}"),
            () = hold.received.notified() => {
                fixture.put_machine(observation("suspended", "idle_auto_pause"));
                logs(&fixture, MACHINE_ID, &[logged(MACHINE_ID, "suspend", "succeeded", Some(trigger))]);
                hold.resume.notify_one();
                preparation.await
            }
        };
        let (expected_count, correct_result) = match trigger {
            "request" => (
                1,
                matches!(
                    result,
                    Err(Error::SandboxStateConflict {
                        state: SandboxState::Paused
                    })
                ),
            ),
            _ => (
                7,
                matches!(
                    result,
                    Ok(BackendPreparedImage {
                        size_bytes: SIZE,
                        ..
                    })
                ),
            ),
        };
        assert!(correct_result, "{trigger}: {result:?}");
        fixture.runtime(|runtime| {
            assert_eq!(runtime.image.calls.len(), expected_count, "{trigger}");
        });
        assert!(
            fixture
                .captured()
                .iter()
                .all(|req| !req.path.ends_with("/resume") && !req.path.ends_with("/wake"))
        );
    }
}
