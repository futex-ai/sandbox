//! Boat deadline reservations at the provider TTL limit.

use chrono::{TimeDelta, Utc};
use serde_json::json;

use super::{
    access_gate_reservation_tests::{assert_refresh, idle_fixture, read_file},
    access_gate_tests::{idle_sandbox, sandbox_path},
    support::{state::Override, wire::Reply},
};

#[tokio::test]
async fn access_caps_a_sandbox_read_above_boats_ttl_limit() {
    let fixture = idle_fixture(20).await;
    fixture.state.lock().unwrap().on_sandbox_read = Some(|row| {
        row["archiveAfter"] = json!(Utc::now() + TimeDelta::seconds(2_592_005));
    });

    read_file(&fixture).await;

    assert_refresh(&fixture, 0, "PATCH", &sandbox_path());
    assert_eq!(fixture.captured()[1].body, json!({"ttlSeconds":2592000}));
}

#[tokio::test]
async fn access_caps_a_deadline_remembered_from_a_write_reply() {
    let fixture = idle_fixture(2_592_000).await;
    fixture.state.lock().unwrap().deadline_clock = || Utc::now() + TimeDelta::seconds(5);
    read_file(&fixture).await;
    assert_refresh(&fixture, 0, "PATCH", &sandbox_path());
    assert_eq!(fixture.captured()[1].body, json!({"ttlSeconds":2592000}));

    fixture.state.lock().unwrap().overrides.push_back(Override {
        method: "GET".to_owned(),
        path: sandbox_path(),
        reply: Reply::json(
            200,
            json!({"ok":true,"type":"sandbox.info","sandbox":idle_sandbox()}),
        ),
    });
    let before = fixture.captured().len();
    read_file(&fixture).await;

    assert_refresh(&fixture, before, "PATCH", &sandbox_path());
    assert_eq!(
        fixture.captured()[before + 1].body,
        json!({"ttlSeconds":2592000})
    );
}
