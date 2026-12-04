//! Complete backend conformance over the local InstaBox TLS server.

use sandbox_interface::conformance::{BackendConformance, exercise_backend};

use super::support::{
    image_phases::PhaseReply, image_routes::ENTRIES, state::MACHINE_ID,
    terminal_fixture::TerminalFixture,
};

#[tokio::test]
async fn instabox_adapter_satisfies_the_shared_conformance_harness() {
    let TerminalFixture {
        api: fixture,
        backend,
    } = TerminalFixture::start().await;
    let original = fixture.machine(MACHINE_ID);
    fixture.runtime(|runtime| {
        runtime.image.phases.extend([
            PhaseReply::capture(0, 0),
            PhaseReply::capture(0, 0),
            PhaseReply::capture(0, 7),
        ])
    });

    let result = exercise_backend(
        BackendConformance {
            lifecycle: &backend,
            resumable: &backend,
            snapshots: &backend,
            images: &backend,
            processes: &backend,
            files: &backend,
            terminals: &backend,
            ingress: &backend,
        },
        "general",
    )
    .await;
    assert!(matches!(result, Ok(())), "{result:?}");

    assert_eq!(fixture.machine_count(), 1);
    assert_eq!(fixture.machine(MACHINE_ID), original);
    assert_eq!(fixture.snapshot_count(), 0);
    let requests = fixture.captured();
    let captured_sources: Vec<_> = requests
        .iter()
        .filter(|request| request.method == "POST")
        .filter_map(|request| {
            request
                .path
                .strip_prefix("/v1/machines/")?
                .strip_suffix("/snapshots")
        })
        .collect();
    let [ordinary_source, image_source] = captured_sources.as_slice() else {
        panic!("expected one ordinary snapshot and one prepared image snapshot");
    };
    assert_ne!(ordinary_source, image_source);
    let ports_path = format!("/v1/machines/{ordinary_source}/ports");
    assert!(requests.iter().any(|request| {
        request.method == "POST" && request.path == ports_path && request.body["port"] == 4173
    }));
    fixture.runtime(|runtime| {
        let terminals: Vec<_> = runtime
            .terminals
            .records
            .iter()
            .map(|((machine, _), record)| (machine.as_str(), record.wire["state"].as_str()))
            .collect();
        assert_eq!(terminals, [(*ordinary_source, Some("exited"))]);
        assert_eq!(runtime.active_attempts(), 0);
        assert!(runtime.image.phases.is_empty());
        let steps: Vec<_> = runtime
            .image
            .calls
            .iter()
            .map(|call| call.entry.as_str())
            .collect();
        assert_eq!(steps, ENTRIES);
        assert!(
            runtime
                .image
                .calls
                .iter()
                .all(|call| call.machine == *image_source)
        );
        assert_eq!(
            runtime.files.contents[&(
                (*image_source).to_owned(),
                "/tmp".to_owned(),
                "sandbox-conformance-input.bin".to_owned(),
            )],
            b"input"
        );
    });
}
