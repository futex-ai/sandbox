//! Image staging, phase order, and source access over the local Boat API.

use sandbox_interface::{Error, SandboxImagePreparation, SandboxState};
use serde_json::json;

use super::{access_gate_tests::sandbox_path, support::image_fixture};

#[tokio::test]
async fn oversized_last_verification_command_prevents_all_provider_access() {
    let fixture = image_fixture::start(&[(0, 0); 3]).await;
    let script = format!(": #{}", "é".repeat(64_956));
    let mut request = image_fixture::request();
    request
        .input_files
        .push(image_fixture::input("file", b"staged"));
    let mut oversized = request.clone();
    oversized.verify_commands.push(format!("{script}x"));

    let error = fixture.backend.prepare_image(oversized).await.unwrap_err();

    let reported_limit = match error {
        Error::CommandTooLarge { limit } => Some(limit),
        _ => None,
    };
    assert_eq!(
        (reported_limit, fixture.captured().len()),
        (Some(129_915), 0),
        "{error:?}"
    );

    request.verify_commands.push(script);
    let error = fixture.backend.prepare_image(request).await.unwrap_err();
    assert!(matches!(error, Error::ImageScrubFailed), "{error:?}");
    let state = fixture.state.lock().unwrap();
    let scripts = image_fixture::phase_scripts(&state.runtime.manifests);
    assert_eq!(scripts.len(), 3);
    assert_eq!(scripts[2].strip_prefix("set -eu\n").unwrap().len(), 129_915);
}

#[tokio::test]
async fn files_commit_before_setup_and_all_checks_run_before_scrub_refusal() {
    let fixture = image_fixture::start(&[(4097, 0), (0, 0), (0, 0)]).await;
    let mut request = image_fixture::request();
    request.input_files = vec![
        image_fixture::input("first", b"first bytes"),
        image_fixture::input("second", b"second bytes"),
    ];
    request.setup_script = "test -f first && test -f second".to_owned();
    request.verify_commands = vec!["test -s first".to_owned(), "test -s second".to_owned()];

    let error = fixture.backend.prepare_image(request).await.unwrap_err();
    assert!(matches!(error, Error::ImageScrubFailed));
    let requests = fixture.captured();
    let source = sandbox_path();
    let activity = requests
        .iter()
        .filter_map(|request| {
            if request.path == source {
                return Some((request.method.as_str(), request.body["ttlSeconds"].as_u64()));
            }
            assert!(request.path.starts_with(&format!("{source}/")));
            match request.body["command"]
                .as_str()?
                .split_whitespace()
                .last()?
            {
                action @ ("write" | "supervise") => Some((action, None)),
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    let (scrub_refresh, phases) = activity.split_last().unwrap();
    assert_eq!(
        phases,
        [
            ("GET", None),
            ("GET", None),
            ("PATCH", Some(20)),
            ("write", None),
            ("GET", None),
            ("PATCH", Some(20)),
            ("write", None),
            ("GET", None),
            ("PATCH", Some(300)),
            ("supervise", None),
            ("GET", None),
            ("PATCH", Some(300)),
            ("supervise", None),
            ("GET", None),
            ("PATCH", Some(300)),
            ("supervise", None),
            ("GET", None),
        ]
    );
    assert_eq!(scrub_refresh.0, "PATCH");
    let helper_timeout = requests.last().unwrap().body["timeoutSeconds"]
        .as_u64()
        .unwrap();
    let reserved = scrub_refresh.1.unwrap();
    assert!(
        (20.max(helper_timeout)..=300).contains(&reserved),
        "reserved {reserved} seconds for a {helper_timeout}-second helper"
    );
    let state = fixture.state.lock().unwrap();
    assert_eq!(state.runtime.files["/workspace/first"], b"first bytes");
    assert_eq!(state.runtime.files["/workspace/second"], b"second bytes");
    assert_eq!(
        image_fixture::phase_scripts(&state.runtime.manifests),
        [
            "set -eu\ntest -f first && test -f second",
            "set -eu\ntest -s first",
            "set -eu\ntest -s second",
        ]
    );
    for phase in state
        .runtime
        .manifests
        .iter()
        .filter(|m| m["operation"] == "process")
    {
        assert_eq!(phase["command"], "/usr/bin/python3");
        assert_eq!(&phase["args"].as_array().unwrap()[..3], ["-I", "-S", "-c"]);
        assert_eq!(phase["args"][4], "4096");
        assert_eq!(phase["envs"], json!({}));
        assert_eq!(phase["timeout_ms"], 300_000);
    }
}

#[tokio::test]
async fn a_stop_between_phases_passes_through_the_access_gate_error() {
    let fixture = image_fixture::start(&[(0, 0)]).await;
    fixture.state.lock().unwrap().on_sandbox_read = Some(|row| {
        if row["ttlSeconds"] == 300 {
            row["state"] = json!("archived");
        }
    });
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
    assert_eq!(fixture.state.lock().unwrap().runtime.processes.len(), 1);
    let requests = fixture.captured();
    let last = requests.last().unwrap();
    assert_eq!(last.method, "GET");
    assert_eq!(last.path, sandbox_path());
}

#[tokio::test]
async fn rejected_file_write_passes_through_and_prevents_setup() {
    let fixture = image_fixture::start(&[]).await;
    fixture.state.lock().unwrap().runtime.write_failure = Some(46);
    let mut request = image_fixture::request();
    request
        .input_files
        .push(image_fixture::input("not-regular", b"data"));
    let error = fixture.backend.prepare_image(request).await.unwrap_err();
    assert!(matches!(error, Error::FileNotRegular));
    assert!(fixture.state.lock().unwrap().runtime.processes.is_empty());
}
