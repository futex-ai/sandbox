//! Real record resolution and lock release during an identity wait.

use std::{
    io::{Read, Write},
    process::{Output, Stdio},
};

use serde_json::json;

use super::{
    fixture::{Attempt, root_python},
    helper_sources::LOADER,
    terminal_fixture::{TerminalFixture, TerminalProcess, assert_result},
};

const READY: &str = "identity-wait-ready\r\n";
const NO_SLEEP: &str = "time.sleep = lambda _: os._exit(89)";
const EXPIRE_WAIT: &str = r#"
now = 0
time.monotonic = lambda: now
def expire(seconds):
    global now
    assert now == 0 and seconds == 0.25
    now = 5.25
time.sleep = expire
"#;
const SYNC_SLEEP: &str = r#"
def wait_for_close(seconds):
    assert 0 < seconds <= 0.25
    directory = os.open(sys.argv[2], os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
    finally:
        os.close(directory)
    os.write(1, b'waiting\n')
    assert os.read(0,1) == b'!'
time.sleep = wait_for_close
"#;

#[test]
fn terminal_wait_returns_available_output_and_preserves_the_plain_record() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let mut record = terminal.record();
    record["state"] = json!("ready");
    let expected = format!("{record}\n");
    assert_result(&identity.run("terminal-identity"), 0, expected.as_bytes());
    assert_result(
        &identity_with_clock(&identity, NO_SLEEP, "0:30000"),
        0,
        expected.as_bytes(),
    );
    assert_result(
        &identity_with_clock(&identity, EXPIRE_WAIT, &format!("{}:5000", READY.len())),
        0,
        expected.as_bytes(),
    );
    assert_result(
        &root_python("import os,sys; os.unlink(sys.argv[1]); os.mkfifo(sys.argv[1],0o600)")
            .arg(terminal.file("log"))
            .output()
            .unwrap(),
        0,
        b"",
    );
    assert_result(
        &identity_with_clock(&identity, NO_SLEEP, "0:30000"),
        0,
        expected.as_bytes(),
    );
    close(&terminal);
    supervisor.wait(143);
}

#[test]
fn terminal_wait_releases_the_storage_lock_and_returns_when_the_supervisor_exits() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let mut child = root_python(&clock_loader(SYNC_SLEEP))
        .args(identity.loader_args("terminal-identity"))
        .arg(format!("{}:30000", READY.len()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut waiting = [0; 8];
    let mark = child.stdout.as_mut().unwrap().read_exact(&mut waiting);
    assert_eq!(mark.ok().map(|()| waiting), Some(*b"waiting\n"));
    close(&terminal);
    supervisor.wait(143);
    child.stdin.take().unwrap().write_all(b"!").unwrap();
    let mut record = terminal.record();
    record["state"] = json!("exited");
    assert_result(
        &child.wait_with_output().unwrap(),
        0,
        format!("{record}\n").as_bytes(),
    );
}

#[test]
fn terminal_wait_rejects_malformed_and_out_of_bounds_arguments() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    for argument in [
        "0:0",
        "0:30001",
        "268435457:1",
        "-1:1",
        "00:1",
        "0:01",
        "0:1:1",
        "1",
    ] {
        assert_result(&identity_with_clock(&identity, NO_SLEEP, argument), 49, b"");
    }
    close(&terminal);
    supervisor.wait(143);
}

fn identity_with_clock(identity: &Attempt<'_>, clock: &str, argument: &str) -> Output {
    root_python(&clock_loader(clock))
        .args(identity.loader_args("terminal-identity"))
        .arg(argument)
        .output()
        .unwrap()
}

fn clock_loader(clock: &str) -> String {
    format!("import fcntl,os,sys,time\n{clock}\nexec(compile({LOADER:?}, '<loader>', 'exec'))")
}

fn start(terminal: &TerminalFixture) -> TerminalProcess {
    let supervisor = terminal.start(
        &terminal.start_attempt(8192),
        "printf 'identity-wait-ready\\n'; exec /usr/bin/timeout 10s /usr/bin/sleep 30",
    );
    terminal.wait_for_output(READY.as_bytes());
    supervisor
}

fn close(terminal: &TerminalFixture) {
    let command = terminal
        .fixture
        .attempt(terminal.mutation(&terminal.record()));
    assert_result(&command.run("terminal-close"), 0, b"");
}
