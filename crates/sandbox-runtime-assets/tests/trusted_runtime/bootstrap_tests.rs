//! Concurrent first use exercises complete production helpers with private accounts.

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    process::Command,
};

use sandbox_runtime_assets::trusted_runtime::{
    command,
    layout::{LayoutParameters, RuntimeLayout},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    account::BOOTSTRAP,
    fixture::{Fixture, root_python},
};

const ABANDON: &str = include_str!("../../src/trusted_runtime/helpers/abandon.py");
const FIXTURE: &str = include_str!("bootstrap_fixture.py");
const PROBE: &str = include_str!("bootstrap_probe.py");

#[derive(Debug, Deserialize)]
struct Initialization {
    statuses: Vec<i32>,
    creations: usize,
    account: [u32; 2],
    workspace: [u32; 2],
    stage: [u32; 3],
    attempts: Vec<[u32; 6]>,
}

#[derive(Debug, Deserialize)]
struct Cancellation {
    status: i32,
    abandoned: Vec<i32>,
    remaining: usize,
    followup: i32,
    lock: [u32; 3],
    lock_preserved: bool,
}

fn probe(scenario: &str) -> Vec<u8> {
    let layout = RuntimeLayout::new(LayoutParameters {
        controller: "fixture-controller",
        controller_home: "/data/home",
        staging_root: "/data/home/.probe-stage",
        state_root: "/runtime/state",
        workspace: "/work/project",
        terminal_schema: "probe-terminal-identity-v1",
        terminal_process_name: "probe-terminal",
        write_temp_prefix: ".probe-write-",
    })
    .unwrap()
    .parameters();
    let temporary = tempfile::tempdir().unwrap();
    let source = format!("{FIXTURE}\n{PROBE}");
    let output = root_python(&source)
        .args([BOOTSTRAP, ABANDON])
        .arg(temporary.path())
        .args([
            scenario,
            layout.controller_home,
            layout.staging_root,
            layout.state_root,
            layout.workspace,
            layout.controller,
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn concurrent_first_bootstraps_keep_one_account_and_workspace_owner() {
    let observed: Initialization = serde_json::from_slice(&probe("account")).unwrap();
    assert_eq!(observed.statuses, [0, 0, 0], "{observed:?}");
    assert_eq!(observed.creations, 1);
    assert_eq!(observed.account, [10001, 10001]);
    assert_eq!(observed.workspace, [10001, 10001]);
    assert_eq!(observed.stage, [10000, 10000, 0o700]);
    assert_eq!(observed.attempts, [[10000, 10000, 0o700, 0, 0, 0o700]; 3]);
}

#[test]
fn concurrent_configured_bootstraps_never_observe_unowned_staging() {
    let observed: Initialization = serde_json::from_slice(&probe("staging")).unwrap();
    assert_eq!(observed.statuses, [0, 0, 0], "{observed:?}");
    assert_eq!(observed.creations, 0);
    assert_eq!(observed.account, [10001, 10001]);
    assert_eq!(observed.workspace, [10001, 10001]);
    assert_eq!(observed.stage, [10000, 10000, 0o700]);
    assert_eq!(observed.attempts, [[10000, 10000, 0o700, 0, 0, 0o700]; 3]);
}

#[test]
fn bootstrap_rejects_a_workspace_parent_symlink_without_creating_the_workspace() {
    let fixture = Fixture::new();
    let target = fixture.temporary.path().join("other-directory");
    let linked_parent = fixture.temporary.path().join("workspace-parent");
    let setup = root_python("import os,sys;os.mkdir(sys.argv[1]);os.symlink(*sys.argv[1:])")
        .args([&target, &linked_parent])
        .output()
        .unwrap();
    assert_eq!(setup.status.code(), Some(0), "{:?}", setup.stderr);

    let output = root_python(BOOTSTRAP)
        .args([
            &fixture.home,
            &fixture.staging_root,
            &fixture.state,
            &linked_parent.join("workspace"),
        ])
        .args([
            &fixture.controller,
            &fixture.account.name,
            "11111111111111111111111111111111",
        ])
        .output()
        .unwrap();

    assert_eq!(
        (output.status.code(), fs::read_dir(target).unwrap().count()),
        (Some(49), 0)
    );
}

#[test]
fn controller_owned_state_ancestor_requires_explicit_bootstrap_permission() {
    let fixture = Fixture::new();
    let data = fixture.home.join("data");
    fs::create_dir(&data).unwrap();
    let state = data.join("state");
    let layout = RuntimeLayout::new(LayoutParameters {
        state_root: state.to_str().unwrap(),
        ..fixture.layout().parameters()
    })
    .unwrap();
    let attempt = "11111111111111111111111111111111";
    let run = |command: String| {
        Command::new("/usr/bin/bash")
            .args(["-c", &command])
            .output()
            .unwrap()
    };

    let default = command::bootstrap(&layout, &fixture.account.name, attempt);
    assert_eq!(run(default).status.code(), Some(49));
    assert!(!state.try_exists().unwrap());
    let permitted =
        command::bootstrap_with_controller_ancestor(&layout, &fixture.account.name, attempt);
    assert_eq!(run(permitted).status.code(), Some(0));
    let info = fs::symlink_metadata(state).unwrap();
    assert_eq!(
        (info.uid(), info.gid(), info.mode() & 0o7777),
        (0, 0, 0o700)
    );
}

#[test]
fn abandon_removes_both_attempt_directories_at_configured_paths() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(json!({"operation": "terminal_init"}));
    let directories_exist = || {
        let output = root_python(
            "import json,os,sys; print(json.dumps([os.path.lexists(p) for p in sys.argv[1:]]))",
        )
        .args([attempt.staged_path(""), fixture.state.join(&attempt.id)])
        .output()
        .unwrap();
        assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
        serde_json::from_slice::<[bool; 2]>(&output.stdout).unwrap()
    };
    assert_eq!(directories_exist(), [true, true]);

    let output = root_python(ABANDON)
        .args([&fixture.staging_root, &fixture.state])
        .arg(&attempt.id)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
    assert_eq!(directories_exist(), [false, false], "staging and state");
}

#[test]
fn bootstrap_rejects_a_writable_nested_staging_parent_without_creating_staging() {
    let fixture = Fixture::new();
    let parent = fixture.home.join("shared");
    fs::create_dir(&parent).unwrap();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o777)).unwrap();
    let staging = parent.join("staging");
    let workspace = fixture.temporary.path().join("new-workspace");

    let output = root_python(BOOTSTRAP)
        .args([&fixture.home, &staging, &fixture.state, &workspace])
        .args([
            &fixture.controller,
            &fixture.account.name,
            "11111111111111111111111111111111",
        ])
        .output()
        .unwrap();
    assert_eq!(
        (
            output.status.code(),
            fs::read_dir(parent).unwrap().count(),
            workspace.try_exists().unwrap(),
        ),
        (Some(49), 0, false),
        "exit status, staging parent entries, and workspace existence"
    );
}

#[test]
fn cancelled_bootstrap_waiting_for_initialization_cannot_recreate_attempt_state() {
    for scenario in ["cancel", "cancel-no-stage"] {
        let observed: Cancellation = serde_json::from_slice(&probe(scenario)).unwrap();
        assert_eq!(observed.status, 49, "{scenario}: {observed:?}");
        assert_eq!(observed.abandoned, [0, 0]);
        assert_eq!(observed.remaining, 0);
        assert_eq!(observed.followup, 0);
        assert_eq!(observed.lock, [0, 0, 0o600]);
        assert!(observed.lock_preserved);
    }
}
