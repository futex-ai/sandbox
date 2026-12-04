//! Terminal storage below a controller-owned directory, through the real loader.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use sandbox_runtime_assets::trusted_runtime::{
    command,
    manifest::{Bundle, Manifest},
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    fixture::{Attempt, digest, root_python},
    terminal_fixture::{TerminalFixture, assert_result, namespace_python},
};

struct ControllerStorage {
    terminal: TerminalFixture,
    data: PathBuf,
}

impl ControllerStorage {
    fn new() -> Self {
        let mut terminal = TerminalFixture::new();
        let data = terminal.fixture.temporary.path().join("data");
        terminal.fixture.home = data.join("home");
        let output = root_python(
            "import os,pwd,sys; data,home,user=sys.argv[1:]; entry=pwd.getpwnam(user); os.mkdir(data,0o755); os.mkdir(home,0o700); os.chown(home,entry.pw_uid,entry.pw_gid)",
        )
        .arg(&data)
        .arg(&terminal.fixture.home)
        .arg(&terminal.fixture.controller)
        .output()
        .unwrap();
        assert_result(&output, 0, b"");
        terminal.fixture.staging_root = terminal.fixture.home.join("staging");
        terminal.fixture.state = data.join("state");
        terminal.storage = terminal.fixture.state.join("terminals");
        Self { terminal, data }
    }

    fn attempt(&self, manifest: Value, opt_in: bool) -> Attempt<'_> {
        let fixture = &self.terminal.fixture;
        let id = Uuid::new_v4().simple().to_string();
        let layout = fixture.layout();
        let bootstrap =
            command::bootstrap_with_controller_ancestor(&layout, &fixture.account.name, &id);
        let output = Command::new("/bin/bash")
            .args(["-c", &bootstrap])
            .output()
            .unwrap();
        assert_result(&output, 0, b"");
        let mut bundle = serde_json::to_value(Bundle::new(
            &layout,
            id.clone(),
            fixture.account.name.clone(),
            Manifest::TerminalInit,
        ))
        .unwrap();
        bundle["manifest"] = manifest;
        if opt_in {
            bundle["terminal_controller_ancestor"] = json!(true);
        }
        let bytes = serde_json::to_vec(&bundle).unwrap();
        let attempt = Attempt {
            fixture,
            id,
            digest: digest(&bytes),
        };
        attempt.stage("bundle.json", &bytes);
        attempt
    }
}

fn change_owner(path: &Path, user: &str) {
    let output = Command::new("sudo")
        .args(["-n", "/usr/bin/chown", "--", user])
        .arg(path)
        .output()
        .unwrap();
    assert_result(&output, 0, b"");
}

fn change_mode(path: &Path, mode: &str) {
    let output = Command::new("sudo")
        .args(["-n", "/usr/bin/chmod", "--", mode])
        .arg(path)
        .output()
        .unwrap();
    assert_result(&output, 0, b"");
}

#[test]
fn terminal_controller_storage_initializes_inspects_and_cleans_under_opt_in() {
    let storage = ControllerStorage::new();
    let terminal = &storage.terminal;
    change_owner(&storage.data, &terminal.fixture.controller);
    let init = storage.attempt(terminal.manifest(), true);
    let mut launch = terminal.manifest();
    launch["log_limit"] = json!(8192);
    let launch = storage.attempt(launch, true);
    let identity = storage.attempt(terminal.manifest(), true);
    let restore = storage.attempt(terminal.restore_manifest(), true);

    assert_result(&init.run("terminal-init"), 0, b"");
    let child = terminal.start(
        &launch,
        "printf 'controller-ancestor-ready\\n'; exec /usr/bin/timeout 10s /usr/bin/sleep 30",
    );
    terminal.wait_for_output(b"controller-ancestor-ready\r\n");
    let mut record = terminal.record();
    record["state"] = json!("ready");
    assert_result(
        &identity.run("terminal-identity"),
        0,
        format!("{record}\n").as_bytes(),
    );

    let close = storage.attempt(terminal.mutation(&record), true);
    assert_result(&close.run("terminal-close"), 0, b"");
    child.wait(143);

    assert_result(&restore_in_namespace(&restore), 0, b"");
    let removed = root_python("import os,sys; assert not os.path.lexists(sys.argv[1])")
        .arg(&terminal.storage)
        .output()
        .unwrap();
    assert_result(&removed, 0, b"");
    assert_result(&identity.run("terminal-identity"), 44, b"");
    let recreated = root_python(
        "import os, stat, sys\n\
         info = os.lstat(sys.argv[1])\n\
         assert stat.S_ISDIR(info.st_mode)\n\
         assert info.st_uid == 0\n\
         assert stat.S_IMODE(info.st_mode) == 0o700",
    )
    .arg(&terminal.storage)
    .output()
    .unwrap();
    assert_result(&recreated, 0, b"");
}

#[test]
fn terminal_controller_storage_rejects_writable_foreign_and_root_state_owners() {
    let storage = ControllerStorage::new();
    let terminal = &storage.terminal;
    let legacy = storage.attempt(terminal.manifest(), false);
    let opted_in = storage.attempt(terminal.manifest(), true);

    change_owner(&storage.data, &terminal.fixture.controller);
    assert_result(&legacy.run("terminal-init"), 49, b"");
    for mode in ["0775", "0757", "1775"] {
        change_mode(&storage.data, mode);
        assert_result(&opted_in.run("terminal-init"), 49, b"");
    }
    change_mode(&storage.data, "0755");
    change_owner(&storage.data, &terminal.fixture.account.name);
    assert_result(&opted_in.run("terminal-init"), 49, b"");
    change_owner(&storage.data, &terminal.fixture.controller);
    change_mode(&terminal.fixture.state, "0755");
    assert_result(&opted_in.run("terminal-init"), 49, b"");
    assert_result(&opted_in.run("terminal-identity"), 49, b"");
    change_mode(&terminal.fixture.state, "0700");
    change_owner(&terminal.fixture.state, &terminal.fixture.controller);
    assert_result(&opted_in.run("terminal-init"), 49, b"");

    change_owner(&storage.data, "root");
    change_owner(&terminal.fixture.state, "root");
    change_mode(&terminal.fixture.state, "0755");
    assert_result(&legacy.run("terminal-init"), 0, b"");
    change_mode(&storage.data, "0777");
    assert_result(&legacy.run("terminal-init"), 49, b"");
    assert_result(&opted_in.run("terminal-init"), 49, b"");
}

#[test]
fn terminal_controller_storage_keeps_restored_drive_paths_root_only() {
    let storage = ControllerStorage::new();
    let terminal = &storage.terminal;
    change_owner(&storage.data, &terminal.fixture.controller);
    let drive = storage.data.join("drive");
    fs::create_dir(&drive).unwrap();
    let mut manifest = terminal.restore_manifest();
    manifest["drive_directory"] = json!(drive);
    manifest["drive_mount"] = json!(storage.data.join("drive-mount"));
    let restore = storage.attempt(manifest, true);
    assert_result(&restore_in_namespace(&restore), 49, b"");
    assert!(drive.is_dir());
}

fn restore_in_namespace(restore: &Attempt<'_>) -> std::process::Output {
    namespace_python(
        "import sys;exec(compile(sys.argv.pop(1), '<loader>', 'exec'))",
        true,
    )
    .arg(super::helper_sources::LOADER)
    .args(restore.loader_args("terminal-restore-cleanup"))
    .stdin(Stdio::null())
    .output()
    .unwrap()
}
