//! The shared screen probe restores a snapshot and cleans up its machine.

use std::time::Duration;

use sandbox_interface::{Error, ProviderRef, SandboxLifetime, exercise_screens};

use super::{
    screen_support::{ACK, CAPABILITIES, ScreenFixture, with_stdout},
    support::{
        requests::CREATED_ID,
        screen_replies::ScreenReply,
        snapshots::snapshot,
        state::{MACHINE_ID, SNAPSHOT_ID},
    },
};

#[tokio::test]
async fn screen_probe_destroys_the_restored_machine_after_success_or_failure() {
    for exit_code in [0, 3] {
        let fixture = ScreenFixture::start().await;
        let original = fixture.api.machine(MACHINE_ID);
        fixture
            .api
            .put_snapshot(snapshot(SNAPSHOT_ID, "screen-image", MACHINE_ID, "ready"));
        fixture.api.runtime(|runtime| {
            for _ in 0..2 {
                runtime.screen.ensure.push_back(ScreenReply::default());
                runtime
                    .screen
                    .capabilities
                    .push_back(with_stdout(CAPABILITIES));
            }
            runtime.screen.resize.push_back(ScreenReply {
                exit_code,
                ..with_stdout(ACK)
            });
        });

        let result = exercise_screens(
            &fixture.backend,
            &fixture.backend,
            "general",
            SandboxLifetime::OneShot {
                max_lifetime: Duration::from_secs(60),
            },
            Some(ProviderRef::new(SNAPSHOT_ID)),
        )
        .await;
        assert!(
            matches!((&result, exit_code), (Ok(()), 0))
                || matches!((&result, exit_code), (Err(Error::BackendUnavailable { backend_id }), 3) if backend_id == "fixture-backend"),
            "probe with resize exit {exit_code}: {result:?}"
        );

        let requests = fixture.api.captured();
        let create = &requests[0];
        assert_eq!(
            (create.method.as_str(), create.path.as_str()),
            ("POST", "/v1/machines")
        );
        assert_eq!(create.body["snapshotId"], SNAPSHOT_ID);
        assert_eq!(create.body["deleteAfterSeconds"], 60);
        assert_eq!(fixture.api.machine_count(), 1);
        assert_eq!(fixture.api.machine(MACHINE_ID), original);
        assert_eq!(fixture.api.snapshot_count(), 1);
        let deletes: Vec<_> = requests
            .iter()
            .filter(|request| request.method == "DELETE")
            .map(|request| {
                (
                    request.path.as_str(),
                    request.headers["x-confirm-delete"].as_str(),
                )
            })
            .collect();
        assert_eq!(
            deletes,
            [(format!("/v1/machines/{CREATED_ID}").as_str(), CREATED_ID)]
        );
    }
}
