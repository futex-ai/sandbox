//! Power mutations and the provider reads that settle them.

use std::time::Duration;

use sandbox_interface::{BackendSandbox, ProviderRef, SandboxResumableLifecycle, SandboxState};
use serde_json::{Value, json};

use super::{
    create_tests::idle_body,
    support::{
        Fixture, INSTANCE_ID, Reply,
        assertions::{assert_requests, assert_unavailable},
        instance_for,
    },
};

pub(super) const ID: &str = "/v1/instances/box0000001";
pub(super) const SLEEP: &str = "/v1/instances/box0000001/sleep";
pub(super) const START: &str = "/v1/instances/box0000001/start";

#[tokio::test]
async fn pause_confirms_sleep_and_leaves_sleeping_or_stopped_instances_untouched() {
    for (status, waits, routes) in [
        (
            "running",
            1,
            &[("GET", ID), ("POST", SLEEP), ("GET", ID), ("GET", ID)][..],
        ),
        ("sleeping", 0, &[("GET", ID)][..]),
        ("stopped", 0, &[("GET", ID)][..]),
        ("waking", 1, &[("GET", ID), ("GET", ID)][..]),
        ("stopping", 1, &[("GET", ID), ("GET", ID)][..]),
    ] {
        let fixture = Fixture::start().await;
        fixture.server.reply(read(status));
        if status == "running" {
            fixture.server.reply(ack(200, "sleeping"));
            fixture.server.reply(read("running"));
        }
        if waits > 0 {
            fixture.server.reply(read("sleeping"));
        }
        let result = fixture.backend.pause_sandbox(provider_ref()).await;
        assert_eq!(result.unwrap(), sandbox(SandboxState::Paused), "{status}");
        assert_requests(&fixture, routes);
        assert_eq!(fixture.pacer.waits(), vec![Duration::from_secs(2); waits]);
    }
}

#[tokio::test]
async fn only_memory_not_saved_confirms_a_502_sleep() {
    let fixture = Fixture::start().await;
    fixture.server.reply(read("running"));
    fixture.server.reply(Reply::error(502, "memory_not_saved"));
    fixture.server.reply(read("sleeping"));
    let paused = fixture.backend.pause_sandbox(provider_ref()).await.unwrap();
    assert_eq!(paused, sandbox(SandboxState::Paused));
    fixture.server.reply(read("running"));
    fixture
        .server
        .reply(Reply::error(502, "provisioning_failed"));
    let result = fixture.backend.pause_sandbox(provider_ref()).await;
    assert_unavailable(&result.unwrap_err());
    assert_requests(
        &fixture,
        &[
            ("GET", ID),
            ("POST", SLEEP),
            ("GET", ID),
            ("GET", ID),
            ("POST", SLEEP),
        ],
    );
    assert!(fixture.pacer.waits().is_empty());
}

#[tokio::test]
async fn ambiguous_power_replies_wait_and_retry_only_from_the_observed_source_state() {
    for (route, source, goal, state) in [
        (SLEEP, "running", "sleeping", SandboxState::Paused),
        (START, "sleeping", "running", SandboxState::Ready),
    ] {
        let fixture = Fixture::start().await;
        for reply in [
            Reply::error(409, "try_again"),
            Reply::error(400, "invalid_request"),
            Reply::disconnect(),
        ] {
            fixture.server.reply(read(source));
            fixture.server.reply(reply);
        }
        fixture.server.reply(read(source));
        fixture.server.reply(ack(200, goal));
        fixture.server.reply(read(goal));
        let result = change(&fixture, route).await;
        assert_eq!(result.unwrap(), sandbox(state), "{route}");
        let mut routes = [("GET", ID), ("POST", route)].repeat(4);
        routes.push(("GET", ID));
        assert_requests(&fixture, &routes);
        assert_eq!(fixture.pacer.waits(), [Duration::from_secs(2); 3]);

        let fixture = Fixture::start().await;
        fixture.server.reply(read(source));
        fixture.server.reply(Reply::error(409, "try_again"));
        fixture.server.reply(read(goal));
        let result = change(&fixture, route).await;
        assert_eq!(result.unwrap(), sandbox(state), "{route}");
        assert_requests(&fixture, &[("GET", ID), ("POST", route), ("GET", ID)]);
        assert_eq!(fixture.pacer.waits(), [Duration::from_secs(2)]);
    }
}

#[tokio::test]
async fn resume_reads_until_ready_after_start_and_only_reads_running_instances() {
    for (source, status, pending) in [("sleeping", 200, 0), ("stopped", 202, 2)] {
        let fixture = Fixture::start().await;
        fixture.server.reply(read(source));
        fixture.server.reply(ack(
            status,
            if pending == 0 { "running" } else { "starting" },
        ));
        for _ in 0..pending {
            fixture.server.reply(read("starting"));
        }
        fixture.server.reply(read("running"));
        let resumed = fixture
            .backend
            .resume_sandbox(provider_ref())
            .await
            .unwrap();
        assert_eq!(resumed, sandbox(SandboxState::Ready), "{source}");
        let mut routes = vec![("GET", ID), ("POST", START)];
        routes.extend(vec![("GET", ID); pending + 1]);
        assert_requests(&fixture, &routes);
        assert_eq!(fixture.pacer.waits(), vec![Duration::from_secs(2); pending]);
    }

    let fixture = Fixture::start().await;
    fixture.server.reply(read("running"));
    let resumed = fixture
        .backend
        .resume_sandbox(provider_ref())
        .await
        .unwrap();
    assert_eq!(resumed, sandbox(SandboxState::Ready));
    assert_requests(&fixture, &[("GET", ID)]);
    assert!(fixture.pacer.waits().is_empty());
}

/// Runs the operation for the expected mutation path.
pub(super) async fn change(
    fixture: &Fixture,
    route: &str,
) -> sandbox_interface::Result<BackendSandbox> {
    match route {
        SLEEP => fixture.backend.pause_sandbox(provider_ref()).await,
        START => fixture.backend.resume_sandbox(provider_ref()).await,
        _ => panic!("unexpected power route: {route}"),
    }
}

/// Scripts a read of a well-formed resumable instance.
pub(super) fn read(status: &str) -> Reply {
    Reply::json(200, row(status))
}

/// Gives a resumable instance the selected status.
pub(super) fn row(status: &str) -> Value {
    let mut row = instance_for(INSTANCE_ID, &idle_body());
    row["status"] = json!(status);
    row
}

/// Returns the provider reference used in the scripted reads.
pub(super) fn provider_ref() -> ProviderRef {
    ProviderRef::new(INSTANCE_ID)
}

/// Builds the expected sandbox reply for the scripted instance.
pub(super) fn sandbox(state: SandboxState) -> BackendSandbox {
    BackendSandbox {
        provider_ref: provider_ref(),
        state,
    }
}

fn ack(status: u16, state: &str) -> Reply {
    Reply::json(status, json!({"id": INSTANCE_ID, "status": state}))
}
