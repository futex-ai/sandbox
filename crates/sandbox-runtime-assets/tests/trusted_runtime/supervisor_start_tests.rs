//! Working-directory permissions and cleanup after a failed process launch.

use std::fs;

use serde_json::json;

use super::{
    fixture::{Attempt, Fixture, root_python},
    helper_sources::LOADER,
};

fn exercise(attempt: &Attempt<'_>, mode: &str, scenario: &str) {
    let output = root_python(include_str!("supervisor_start.py"))
        .args([LOADER, mode, scenario])
        .arg(&attempt.fixture.workspace)
        .args(attempt.loader_args("supervise"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{mode} {scenario}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(attempt.run("clean").status.code(), Some(0));
}

#[test]
fn process_cwd_must_be_reachable_by_the_workload_in_both_supervisor_modes() {
    let fixture = Fixture::new();
    let protected = fixture.home.join("protected");
    fs::create_dir(&protected).unwrap();
    let link = fixture.workspace.join("protected-link");
    fixture.workload(&format!("import os; os.symlink({protected:?}, {link:?})"));
    assert_eq!(fs::read_link(&link).unwrap(), protected);
    for mode in ["foreground", "detached"] {
        for (cwd, scenario) in [
            (None, "workspace"),
            (Some(&protected), "denied"),
            (Some(&link), "denied"),
        ] {
            let attempt = fixture.attempt(json!({
                "operation": "process", "command": "/usr/bin/python3",
                "args": ["-I", "-S", "-c", "import os; print(os.getcwd())"],
                "cwd": cwd, "envs": {}, "timeout_ms": 10_000,
            }));
            exercise(&attempt, mode, scenario);
        }
    }
}

#[test]
fn child_record_write_failure_stops_and_reaps_the_owned_workload_in_both_modes() {
    let fixture = Fixture::new();
    for mode in ["foreground", "detached"] {
        let attempt = fixture.attempt(json!({
            "operation": "process", "command": "/usr/bin/python3",
            "args": ["-I", "-S", "-c", "import signal; signal.pause()"],
            "cwd": null, "envs": {}, "timeout_ms": 10_000,
        }));
        exercise(&attempt, mode, "record-failure");
    }
}
