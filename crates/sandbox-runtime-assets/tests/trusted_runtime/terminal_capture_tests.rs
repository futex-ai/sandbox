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

const RECORDER_FAULTS: &str = include_str!("terminal_recorder_faults.py");

fn fault_loader(hook: &str) -> String {
    format!("{RECORDER_FAULTS}\n{hook}()\n{LOADER}")
}

#[test]
fn terminal_capture_drains_after_a_transcript_write_stalls_on_shell_exit() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal
        .start_with_loader(
            &attempt,
            r#"exec /usr/bin/python3 -I -S -c 'import sys;sys.stdout.buffer.write(b"01234567" * 512);sys.exit(49)'"#,
            &fault_loader("stall_transcript_write"),
        )
        .wait(49);

    let captured = read_root_file(&terminal.file("log"));
    let expected = b"01234567".repeat(512);
    assert_eq!(captured.len(), expected.len(), "final transcript length");
    assert_eq!(captured, expected);
    let record = terminal.record();
    terminal.assert_identity_state(&record, "exited");
    terminal.assert_capture_outcome(&record, "complete");
}

#[test]
fn terminal_capture_reports_failed_when_the_recorder_read_fails() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal
        .start_with_loader(
            &attempt,
            "printf 'unread output\\n'; exit 0",
            &fault_loader("fail_recorder_read"),
        )
        .wait(49);

    let record = terminal.record();
    terminal.assert_identity_state(&record, "failed");
    terminal.assert_capture_outcome(&record, "pending");
}

#[test]
fn terminal_capture_reports_failed_when_output_remains_at_the_drain_cutoff() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal
        .start_with_loader(
            &attempt,
            r#"exec /usr/bin/python3 -I -S -c 'import sys;sys.stdout.buffer.write(b"01234567" * 512);sys.exit(49)'"#,
            &fault_loader("expire_drain_on_pty_read"),
        )
        .wait(49);

    let captured = read_root_file(&terminal.file("log"));
    let expected = b"01234567".repeat(512);
    assert!(!captured.is_empty());
    assert!(captured.len() < expected.len());
    assert!(expected.starts_with(&captured));
    let record = terminal.record();
    terminal.assert_identity_state(&record, "failed");
    terminal.assert_capture_outcome(&record, "pending");
}

#[test]
fn terminal_capture_completes_when_an_outside_process_holds_the_pty() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal
        .start(
            &attempt,
            r#"exec /usr/bin/python3 -I -S -c '
import os, subprocess
recorder = os.pidfd_open(os.getppid())
subprocess.Popen(["/usr/bin/python3", "-I", "-S", "-c",
    "import select,sys;select.select([int(sys.argv[1])], [], [])", str(recorder)],
    start_new_session=True, pass_fds=(recorder,))
os.write(1, b"shell output\n")
'"#,
        )
        .wait(0);

    let record = terminal.record();
    terminal.assert_identity_state(&record, "exited");
    terminal.assert_capture_outcome(&record, "complete");
    assert_eq!(read_root_file(&terminal.file("log")), b"shell output\r\n");
}

#[test]
fn terminal_capture_completes_when_close_precedes_shell_start() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    terminal
        .start_with_loader(
            &attempt,
            "printf 'shell ran\\n'; exit 5",
            &fault_loader("close_before_shell_start"),
        )
        .wait(0);

    let record = terminal.record();
    terminal.assert_identity_state(&record, "exited");
    terminal.assert_capture_outcome(&record, "complete");
    assert_eq!(read_root_file(&terminal.file("log")), b"");
}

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
