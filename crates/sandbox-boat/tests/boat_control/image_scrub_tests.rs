//! Gated image maintenance through the real Boat clients and the local provider.

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::{BackendPrepareImageRequest, Error, SandboxImagePreparation, SandboxState};
use serde_json::json;

use super::{
    access_gate_tests::sandbox_path,
    support::{
        image_fixture,
        image_scrub_fixture::{self, SIZE, STEPS, entry_arguments},
        runtime_routes::finished,
        state::{CAPTURE_SOURCE, Override},
        wire::{CapturedRequest, Reply},
    },
};

const SECRET: &str = "private-output-token";

#[tokio::test]
async fn image_preparation_measures_after_verification_and_gates_every_helper() {
    let conventions = BoatRuntimeConventions::default()
        .with_image_process_names("scrub-helper-v2", "image-agent.v3")
        .unwrap();
    let fixture = image_scrub_fixture::start(&[(0, 0), (0, 0), (0, 0)], conventions).await;
    let mut request = image_fixture::request();
    request
        .verify_commands
        .push("test -s verification-2".to_owned());
    let source = request.source_provider_ref.clone();
    let prepared = fixture.backend.prepare_image(request).await.unwrap();
    assert_eq!(prepared.source_provider_ref, source);
    assert_eq!(prepared.size_bytes, 4_294_967_319);
    assert!(!format!("{prepared:#?}").contains(CAPTURE_SOURCE));

    let requests = fixture.captured();
    let actions = requests
        .iter()
        .filter_map(execution_action)
        .collect::<Vec<_>>();
    let phases = ["supervise", "clean"].repeat(3);
    let expected = phases.into_iter().chain(STEPS).collect::<Vec<_>>();
    assert_eq!(actions, expected);

    let helpers = requests
        .iter()
        .enumerate()
        .filter_map(|(index, request)| {
            let command = request.body["command"].as_str()?;
            entry_arguments(command)?;
            Some((index, request, command))
        })
        .collect::<Vec<_>>();
    let source_path = sandbox_path();
    let command_path = format!("{source_path}/commands");
    for &(index, request, command) in &helpers {
        assert!(index >= 2);
        let get = &requests[index - 2];
        let patch = &requests[index - 1];
        assert_eq!(
            (get.method.as_str(), get.path.as_str()),
            ("GET", source_path.as_str())
        );
        assert_eq!(
            (patch.method.as_str(), patch.path.as_str()),
            ("PATCH", source_path.as_str())
        );
        let reserved = patch.body["ttlSeconds"].as_u64().unwrap();
        let helper_timeout = request.body["timeoutSeconds"].as_u64().unwrap();
        assert!(
            (20.max(helper_timeout)..=300).contains(&reserved),
            "reserved {reserved} seconds for a {helper_timeout}-second helper"
        );
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("POST", command_path.as_str())
        );
        assert_eq!(request.body["detached"], false);
        assert!(
            command.starts_with("/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c '")
        );
    }
    let first_command = helpers[0].2;
    let (_, arguments) = entry_arguments(first_command).unwrap();
    let args = arguments
        .map(|value| String::from_utf8(STANDARD.decode(value).unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        args,
        [
            "user",
            "sandbox-workload",
            "scrub-helper-v2",
            "image-agent.v3",
            "/drives/me",
            "/tmp/sandbox-drive",
        ]
    );
    assert!(!first_command.contains("scrub-helper-v2"));
    assert!(!first_command.contains("image-agent.v3"));

    let state = fixture.state.lock().unwrap();
    assert_eq!(
        image_fixture::phase_scripts(&state.runtime.manifests),
        [
            "set -eu\nprintf 'private-setup-data'",
            "set -eu\ntest -f private-check-path",
            "set -eu\ntest -s verification-2",
        ]
    );
}

#[tokio::test]
async fn each_image_scrub_refusal_stops_later_helpers_and_hides_diagnostics() {
    for (index, step) in STEPS[..4].iter().enumerate() {
        let fixture =
            image_scrub_fixture::start(&[(0, 0), (0, 0)], BoatRuntimeConventions::default()).await;
        image_scrub_fixture::set_reply(&fixture, step, finished(49, SECRET));
        let mut request = image_fixture::request();
        request.input_files.push(image_fixture::input(
            "private-input-path",
            b"private-input-bytes",
        ));
        let error = fixture
            .backend
            .prepare_image(request.clone())
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::ImageScrubFailed),
            "{step}: {error:?}"
        );
        assert_eq!(helper_steps(&fixture.captured()), STEPS[..=index]);
        assert_redacted(&error, &request);
    }
}

#[tokio::test]
async fn image_measurement_rejects_a_partial_total_and_a_transport_failure() {
    for reply in [
        finished(1, SIZE),
        Reply::json(503, json!({"message": SECRET})),
    ] {
        let fixture =
            image_scrub_fixture::start(&[(0, 0), (0, 0)], BoatRuntimeConventions::default()).await;
        image_scrub_fixture::set_reply(&fixture, STEPS[4], reply);
        let request = image_fixture::request();
        let error = fixture
            .backend
            .prepare_image(request.clone())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::ImageSizeUnavailable), "{error:?}");
        assert_eq!(helper_steps(&fixture.captured()), STEPS);
        assert_redacted(&error, &request);
    }
}

#[tokio::test]
async fn image_scrub_passes_through_a_gate_refusal_between_helpers() {
    let fixture =
        image_scrub_fixture::start(&[(0, 0), (0, 0)], BoatRuntimeConventions::default()).await;
    let ready = image_fixture::source();
    let mut archived = ready.clone();
    archived["state"] = json!("archived");
    let reads = std::iter::repeat_n(ready, 4).chain([archived]);
    fixture
        .state
        .lock()
        .unwrap()
        .overrides
        .extend(reads.map(|sandbox| Override {
            method: "GET".to_owned(),
            path: sandbox_path(),
            reply: Reply::json(
                200,
                json!({"ok":true,"type":"sandbox.info","sandbox":sandbox}),
            ),
        }));
    let error = fixture
        .backend
        .prepare_image(image_fixture::request())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        Error::SandboxStateConflict {
            state: SandboxState::Paused
        }
    ));
    let requests = fixture.captured();
    assert_eq!(helper_steps(&requests), STEPS[..1]);
    let last = requests.last().unwrap();
    assert_eq!(
        (last.method.as_str(), last.path.as_str()),
        ("GET", sandbox_path().as_str())
    );
}

fn execution_action(request: &CapturedRequest) -> Option<&str> {
    let command = request.body["command"].as_str()?;
    if let Some((entry, _)) = entry_arguments(command) {
        return Some(entry);
    }
    match command.split_whitespace().last()? {
        action @ ("supervise" | "clean") => Some(action),
        _ => None,
    }
}

fn helper_steps(requests: &[CapturedRequest]) -> Vec<&str> {
    requests
        .iter()
        .filter_map(|request| entry_arguments(request.body["command"].as_str()?))
        .map(|(entry, _)| entry)
        .collect()
}

fn assert_redacted(error: &Error, request: &BackendPrepareImageRequest) {
    for diagnostic in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
        format!("{request:?}"),
        format!("{request:#?}"),
    ] {
        for token in [
            SECRET,
            CAPTURE_SOURCE,
            "private-setup-data",
            "private-check-path",
            "private-input-path",
            "private-input-bytes",
            "/workspace",
            "fixture-key",
        ] {
            assert!(!diagnostic.contains(token), "diagnostic exposed {token}");
        }
    }
}
