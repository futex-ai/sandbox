//! Exact template names on snapshot operations that use a provider read.

use std::fmt::Debug;

use sandbox_interface::{Error, ProviderRef, Result, SandboxSnapshots};
use serde_json::json;

use super::{
    snapshot_fixture::{PINNED, TEMPLATE, capture_request, inspect_request, with_field},
    support::{BACKEND_ID, Fixture, assertions::assert_requests},
};

#[tokio::test]
async fn wrong_template_name_blocks_capture_before_the_source_read() {
    let fixture = fixture_with_wrong_name().await;
    let result = fixture.backend.create_snapshot(capture_request()).await;
    assert_unavailable_after_template_read(&fixture, result);
}

#[tokio::test]
async fn wrong_template_name_makes_snapshot_inspection_unavailable() {
    let fixture = fixture_with_wrong_name().await;
    let result = fixture.backend.inspect_snapshot(inspect_request()).await;
    assert_unavailable_after_template_read(&fixture, result);
}

#[tokio::test]
async fn wrong_template_name_blocks_snapshot_delete() {
    let fixture = fixture_with_wrong_name().await;
    let result = fixture
        .backend
        .delete_snapshot(ProviderRef::new(PINNED))
        .await;
    assert_unavailable_after_template_read(&fixture, result);
}

async fn fixture_with_wrong_name() -> Fixture {
    let fixture = Fixture::start().await;
    fixture
        .server
        .reply(with_field("name", json!("different-template")));
    fixture
}

#[track_caller]
fn assert_unavailable_after_template_read<T: Debug>(fixture: &Fixture, result: Result<T>) {
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == BACKEND_ID),
        "{result:?}"
    );
    assert_requests(fixture, &[("GET", TEMPLATE)]);
}
