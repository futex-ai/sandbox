//! Real mount and process cleanup in isolated Linux namespaces.

use super::{
    helper_sources::LOADER,
    terminal_fixture::{PREFIX, SUPERVISE, TerminalFixture, assert_result, namespace_python},
};

#[test]
fn terminal_restored_cleanup_unmounts_drives_and_removes_terminal_state() {
    run_restore_fixture("mounted");
}

#[test]
fn terminal_restored_cleanup_finishes_terminal_work_before_a_drive_failure() {
    run_restore_fixture("symlink");
}

#[test]
fn terminal_restored_cleanup_keeps_drive_on_helper_check_failure() {
    run_restore_fixture("pgrep_failure");
}

fn run_restore_fixture(scenario: &str) {
    let terminal = TerminalFixture::new();
    let supervisor = terminal.start_attempt(8192);
    let manifest = terminal.restore_manifest();
    let restore = terminal.fixture.attempt(manifest.clone());
    let output = namespace_python(include_str!("terminal_restore.py"), true)
        .arg(scenario)
        .arg(LOADER)
        .arg(&terminal.storage)
        .arg(&terminal.terminal_id)
        .arg(terminal.capture_path())
        .arg(&terminal.fixture.account.name)
        .arg(terminal.fixture.layout().parameters().terminal_process_name)
        .arg(manifest["drive_directory"].as_str().unwrap())
        .arg(manifest["drive_mount"].as_str().unwrap())
        .args(supervisor.loader_args(SUPERVISE))
        .arg(format!("{PREFIX}{}", terminal.terminal_id))
        .args(restore.loader_args("terminal-restore-cleanup"))
        .output()
        .unwrap();
    assert_result(&output, 0, b"");
}
