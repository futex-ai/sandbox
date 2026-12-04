//! The production detached terminal launcher under real Linux UIDs.

use std::{
    io::{BufRead, BufReader, Read, Write},
    process::Stdio,
};

use sandbox_runtime_assets::trusted_runtime::command;

use super::{
    fixture::read_root_file,
    terminal_fixture::{PREFIX, TerminalFixture, assert_result, namespace_python},
};

const LAUNCH_AND_STOP: &str = r#"
import os
import select
import signal
import subprocess
import sys

profile, command = sys.argv[1:]
subprocess.run(['/usr/bin/mount', '--bind', profile, '/etc/profile'], check=True)
launch = subprocess.run(['/usr/bin/bash', '-c', command], input=b'',
                        capture_output=True, timeout=10)
if launch.returncode != 0:
    raise SystemExit(launch.returncode)
assert launch.stdout == launch.stderr == b''
print('launched', flush=True)

pid = sys.stdin.readline()
if not pid:
    raise SystemExit(1)
pid = int(pid)
pidfd = os.pidfd_open(pid)
try:
    assert all(os.readlink(f'/proc/{pid}/fd/{fd}') == '/dev/null' for fd in range(3))
    with open(f'/proc/{pid}/cmdline', 'rb') as cmdline:
        sys.stdout.buffer.write(cmdline.read())
finally:
    try:
        signal.pidfd_send_signal(pidfd, signal.SIGTERM)
        stopped = select.poll()
        stopped.register(pidfd, select.POLLIN)
        assert stopped.poll(10_000), 'supervisor did not exit'
    finally:
        os.close(pidfd)
"#;

#[test]
fn terminal_detached_launcher_closes_its_streams_and_starts_the_tagged_supervisor() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    let profile = terminal.prepare_profile(
        &attempt,
        "printf 'detached-terminal-ready\\n'; exec /usr/bin/sleep 30",
    );
    let tag = format!("{PREFIX}{}", terminal.terminal_id);
    let command = command::terminal_launch_detached(
        &terminal.fixture.layout(),
        &attempt.id,
        &attempt.digest,
        &tag,
    )
    .unwrap();
    let mut launcher = namespace_python(LAUNCH_AND_STOP, true)
        .arg(profile)
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(launcher.stdout.take().unwrap());
    let mut launched = String::new();
    stdout.read_line(&mut launched).unwrap();
    assert_eq!(launched, "launched\n");

    let transcript = b"detached-terminal-ready\r\n";
    terminal.wait_for_output(transcript);
    let record = terminal.record();
    assert_eq!(record["terminal_id"], terminal.terminal_id);
    assert_eq!(record["operation_id"], terminal.manifest()["operation_id"]);
    assert_eq!(record["tag"], tag);
    assert_eq!(read_root_file(&terminal.file("log")), transcript);
    writeln!(launcher.stdin.take().unwrap(), "{}", record["pid"]).unwrap();

    let mut cmdline = Vec::new();
    stdout.read_to_end(&mut cmdline).unwrap();
    assert_result(&launcher.wait_with_output().unwrap(), 0, b"");
    let words: Vec<_> = cmdline.split(|&byte| byte == 0).collect();
    assert!(words.ends_with(&[b"terminal-supervise", tag.as_bytes(), b""]));
}
