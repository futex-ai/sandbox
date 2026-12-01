//! The shipped resize supervisor terminates the workload process group.

use serde_json::{Value, json};

use super::fixture::Fixture;

const SUPERVISOR: &str =
    include_str!("../../src/trusted_runtime/helpers/screen_resize_supervisor.py");
const FIXTURE: &str = include_str!("screen_resize_deadline.py");

#[test]
fn shipped_resize_supervisor_kills_the_helper_and_child_at_deadline() {
    let fixture = Fixture::new();
    let source = serde_json::to_string(SUPERVISOR).unwrap();
    let workspace = serde_json::to_string(&fixture.workspace).unwrap();
    let output = fixture.workload(&format!("{FIXTURE}\nrun({source}, {workspace})"));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report,
        json!({
            "supervisor_status": 124,
            "clock_advanced": true,
            "helper_reaped_by_supervisor": true,
            "child_status": -9,
            "uid": fixture.account.uid
        }),
        "deadline expiry must kill both members of the resize process group"
    );
}
