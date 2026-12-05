//! Screen setup, capability discovery, and shared conformance over local TLS.

use sandbox_agent37::Agent37RuntimeConventions;
use sandbox_interface::{
    BackendEnsureScreenStackRequest, Error, ProviderRef, Result, SandboxLifetime, SandboxScreens,
    SandboxState, ScreenStackCapabilities, ScreenStackOutcome, exercise_screens,
};
use serde_json::{Value, json};

use super::{
    ingress_tests::assert_unavailable,
    support::{CAPABILITIES, CREATED, Fixture, SCREEN_HELPER, config, manual_time, screen_output},
};

#[tokio::test]
async fn screens_probe_stages_ensure_discovery_and_exact_supervised_resize() {
    manual_time(async {
        let fixture = screen_fixture().await;
        exercise_screens(
            &fixture.backend,
            &fixture.backend,
            "general",
            SandboxLifetime::IdleAutoPause,
            None,
        )
        .await
        .unwrap();
        let manifests = fixture.server.manifests();
        assert_eq!(manifests.len(), 5);
        for (manifest, (action, timeout)) in manifests[..4].iter().zip([
            ("ensure", 300_000),
            ("capabilities", 15_000),
            ("ensure", 300_000),
            ("capabilities", 15_000),
        ]) {
            assert_workspace_defaults(manifest);
            assert_eq!(
                manifest["args"].as_array().unwrap()[5..],
                [json!(SCREEN_HELPER), json!(action)]
            );
            assert_eq!(manifest["timeout_ms"], timeout);
        }
        let resize = &manifests[4];
        assert_workspace_defaults(resize);
        let args = resize["args"].as_array().unwrap();
        assert_eq!(
            &args[5..9],
            [
                json!("/usr/bin/python3"),
                json!("-I"),
                json!("-S"),
                json!("-c")
            ]
        );
        assert_eq!(
            &args[10..],
            [
                json!("15000"),
                json!(SCREEN_HELPER),
                json!("resize"),
                json!("1280"),
                json!("800")
            ]
        );
        assert_eq!(resize["timeout_ms"], 35_000);
        assert_eq!(fixture.server.remaining_instances(), 0);
    })
    .await;
}

#[tokio::test]
async fn screens_ensure_rejects_failure_or_overflow_before_discovery() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    for (case, stdout, stderr, code, exited) in [
        (
            "nonzero exit",
            b"private output".to_vec(),
            Vec::new(),
            7,
            true,
        ),
        ("signal exit", Vec::new(), Vec::new(), 9, false),
        ("stdout overflow", vec![b'x'; 4097], Vec::new(), 0, true),
        ("stderr overflow", Vec::new(), vec![b'x'; 65_537], 0, true),
    ] {
        let before = fixture.server.manifests().len();
        fixture
            .server
            .fixed_polls(screen_output(&stdout, &stderr, code, exited));
        let error = ensure(&fixture, &reference).await.unwrap_err();
        assert_unavailable(&error, case);
        assert!(!format!("{error} {error:?}").contains("private output"));
        let manifests = fixture.server.manifests();
        assert_eq!(manifests.len(), before + 1, "{case}");
        assert_eq!(manifests[before]["args"][6], "ensure");
    }
}

#[tokio::test]
async fn screens_discovery_requires_v1_objects_exact_bounds_and_normal_exit() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    assert_eq!(ensure(&fixture, &reference).await.unwrap(), ready(true));

    let good: Value = serde_json::from_slice(CAPABILITIES).unwrap();
    let mut cases = vec![
        ("malformed JSON", b"not-json".to_vec(), 0, true),
        ("nonzero exit", CAPABILITIES.to_vec(), 7, true),
        ("signal exit", CAPABILITIES.to_vec(), 9, false),
    ];
    let mut overflow = CAPABILITIES.to_vec();
    overflow.resize(4097, b' ');
    cases.push(("stdout overflow", overflow, 0, true));
    for (case, pointer, value) in [
        ("version", "/version", json!(2)),
        ("feature disabled", "/features/dynamic_resize", json!(false)),
        ("minimum width", "/viewport/min_width", json!(319)),
        ("maximum width", "/viewport/max_width", json!(3839)),
        ("minimum height", "/viewport/min_height", json!(239)),
        ("maximum height", "/viewport/max_height", json!(2159)),
        ("maximum pixels", "/viewport/max_pixels", json!(8294399)),
        ("array features", "/features", json!([true])),
        (
            "array viewport",
            "/viewport",
            json!([320, 3840, 240, 2160, 8294400]),
        ),
    ] {
        let mut invalid = good.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        cases.push((case, serde_json::to_vec(&invalid).unwrap(), 0, true));
    }
    let array = json!([1, good["features"], good["viewport"]]);
    cases.push((
        "array envelope",
        serde_json::to_vec(&array).unwrap(),
        0,
        true,
    ));

    for (case, output, code, exited) in cases {
        fixture
            .server
            .capability_polls(screen_output(&output, &[], code, exited));
        assert_eq!(
            ensure(&fixture, &reference).await.unwrap(),
            ready(false),
            "{case}"
        );
    }

    let mut extended = good;
    extended["build"] = json!("template-2");
    extended["features"]["other"] = json!(true);
    extended["viewport"]["dpi"] = json!(96);
    fixture.server.capability_polls(screen_output(
        &serde_json::to_vec(&extended).unwrap(),
        &[],
        0,
        true,
    ));
    assert_eq!(ensure(&fixture, &reference).await.unwrap(), ready(true));
}

#[tokio::test]
async fn screens_ensure_propagates_the_process_access_error() {
    let fixture = screen_fixture().await;
    let reference = fixture.running().await;
    fixture.server.status(reference.as_str(), "stopped");
    let result = ensure(&fixture, &reference).await;
    assert!(matches!(
        result,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Paused
        })
    ));
    assert!(fixture.server.runtime_calls().is_empty());
}

/// Configures a non-default helper path to check that exact argv reaches the workload.
pub(super) async fn screen_fixture() -> Fixture {
    let conventions = Agent37RuntimeConventions::default()
        .with_screen_helper_path(SCREEN_HELPER)
        .unwrap();
    Fixture::with_config(config().with_runtime_conventions(conventions), CREATED).await
}

fn assert_workspace_defaults(manifest: &Value) {
    assert_eq!(manifest["command"], "/usr/bin/python3");
    assert_eq!(manifest["args"][4], "/workspace");
    assert_eq!(manifest["envs"], json!({}));
}

async fn ensure(fixture: &Fixture, reference: &ProviderRef) -> Result<ScreenStackOutcome> {
    fixture
        .backend
        .ensure_screen_stack(BackendEnsureScreenStackRequest {
            sandbox_provider_ref: reference.clone(),
        })
        .await
}

fn ready(dynamic_resize: bool) -> ScreenStackOutcome {
    ScreenStackOutcome::Ready {
        capabilities: ScreenStackCapabilities { dynamic_resize },
    }
}
