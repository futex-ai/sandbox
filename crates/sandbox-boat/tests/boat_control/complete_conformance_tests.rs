//! Complete backend conformance over the local Boat TLS server.

use sandbox_boat::BoatRuntimeConventions;
use sandbox_interface::conformance::{BackendConformance, exercise_backend};
use serde_json::json;

use super::support::{image_scrub_fixture, state::CAPTURE_SOURCE};

#[tokio::test]
async fn boat_adapter_satisfies_the_shared_conformance_harness() {
    let process_probes = [(0, 0); 2];
    let successful_image = [(0, 0); 2];
    let failed_image = [(0, 7)];
    let phases = [process_probes.as_slice(), &successful_image, &failed_image].concat();
    let fixture = image_scrub_fixture::start(&phases, BoatRuntimeConventions::default()).await;
    {
        let mut state = fixture.state.lock().unwrap();
        state.resumable.stop_pending_reads = Some(0);
        state.on_sandbox_read = Some(|sandbox| {
            sandbox["subdomain"] = json!("conformance-box");
            sandbox["holdsCreatorLogins"] = json!(false);
        });
    }

    let backend = &fixture.backend;
    exercise_backend(
        BackendConformance {
            lifecycle: backend,
            resumable: backend,
            snapshots: backend,
            images: backend,
            processes: backend,
            files: backend,
            terminals: backend,
            ingress: backend,
        },
        "general",
    )
    .await
    .expect("Boat adapter should conform");

    let state = fixture.state.lock().unwrap();
    assert_eq!(
        state
            .sandboxes
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [CAPTURE_SOURCE]
    );
    assert!(state.snapshots.is_empty());
    assert_eq!(
        state
            .runtime
            .terminals
            .records
            .values()
            .map(|record| &record["state"])
            .collect::<Vec<_>>(),
        [&json!("exited")]
    );
}
