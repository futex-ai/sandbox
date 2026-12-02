//! Marker visibility during a partial write by the production release action.

use serde_json::json;

use super::{
    fixture::{Fixture, read_root_file, root_python},
    helper_sources::LOADER,
};

#[test]
fn release_marker_stays_absent_until_write_completes() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(json!({"operation": "process"}));
    let marker = attempt.state_path("release");
    let output = root_python(include_str!("marker_publication.py"))
        .arg(LOADER)
        .arg(&marker)
        .args(attempt.loader_args("release"))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "absent\n",
        "the release marker must stay absent during a partial write"
    );
    assert_eq!(read_root_file(&marker), attempt.id.as_bytes());
    assert_eq!(attempt.run("release").status.code(), Some(0));
}
