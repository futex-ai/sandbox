//! Real-UID terminal capture failures and identity resolution.

use serde_json::json;

use super::{
    fixture::{read_root_file, root_python},
    helper_sources::LOADER,
    terminal_fixture::{TerminalFixture, assert_result},
};

const FAIL_CAPTURE_DIRECTORY_SYNC: &str = r#"
import errno
import os

replace = os.replace
sync = os.fsync

def replace_then_fail_sync(source, target, *, src_dir_fd, dst_dir_fd):
    replace(source, target, src_dir_fd=src_dir_fd, dst_dir_fd=dst_dir_fd)
    if target.endswith('.capture.json'):
        os.replace = replace
        def fail_sync(fd):
            if fd != dst_dir_fd:
                return sync(fd)
            os.fsync = sync
            raise OSError(errno.EIO, 'test directory sync failure')
        os.fsync = fail_sync

os.replace = replace_then_fail_sync
"#;

#[test]
fn terminal_supervisor_keeps_capture_pending_when_directory_sync_fails() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal
        .start_with_loader(
            &attempt,
            "printf 'captured\\n'; exit 0",
            &format!("{FAIL_CAPTURE_DIRECTORY_SYNC}\n{LOADER}"),
        )
        .wait(49);

    let record = terminal.record();
    terminal.assert_capture_outcome(&record, "pending");
    terminal.assert_identity_state(&record, "failed");
    assert_eq!(read_root_file(&terminal.file("log")), b"captured\r\n");
}

#[test]
fn terminal_supervisor_kill_reports_failed_capture() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    let _supervisor = terminal.start(
        &attempt,
        "printf 'capture-ready\\n'; IFS= read -r input; exit 0",
    );
    terminal.wait_for_output(b"capture-ready\r\n");
    let record = terminal.record();
    let killed = root_python(
        "import os,select,signal,sys\nfd=os.pidfd_open(int(sys.argv[1]))\nsignal.pidfd_send_signal(fd,signal.SIGKILL)\npoll=select.poll()\npoll.register(fd,select.POLLIN)\nassert poll.poll(10000)",
    )
    .arg(record["pid"].to_string())
    .output()
    .unwrap();
    assert_result(&killed, 0, b"");
    terminal.assert_identity_state(&record, "failed");
    terminal.assert_capture_outcome(&record, "pending");
}

#[test]
fn terminal_identity_reports_failed_for_unbound_or_missing_capture_outcome() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal.start(&attempt, "exit 0").wait(0);
    let record = terminal.record();

    let mut different_operation = record.clone();
    different_operation["operation_id"] = json!("00000000-0000-0000-0000-000000000000");
    terminal.write_capture_outcome(&different_operation, "complete");
    terminal.assert_identity_state(&record, "failed");

    let result = root_python("import os,sys;os.unlink(sys.argv[1])")
        .arg(terminal.capture_path())
        .output()
        .unwrap();
    assert_result(&result, 0, b"");
    terminal.assert_identity_state(&record, "failed");

    let close = terminal.fixture.attempt(terminal.mutation(&record));
    assert_result(&close.run("terminal-close"), 0, b"");
    assert_result(&close.run("terminal-close"), 0, b"");
    terminal.assert_identity_state(&record, "failed");
}
