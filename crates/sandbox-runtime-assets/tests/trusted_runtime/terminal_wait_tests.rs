//! Record-aware terminal reads and lock release between checks.

use std::{
    fs,
    io::{Read, Write},
    process::{Output, Stdio},
};

use serde_json::{Value, json};

use super::{
    fixture::{Attempt, digest, read_root_file, root_python},
    helper_sources::LOADER,
    terminal_fixture::{TerminalFixture, TerminalProcess, assert_result},
};

const READY: &str = "identity-wait-ready\r\n";
const NO_SLEEP: &str = "time.sleep = lambda _: os._exit(89)";
const REPLACEMENT: &str = "replacement-log-data\n";
const REPLACE_AFTER_UNLOCK: &str = r#"
transcript, replacement = sys.argv[1:3]
del sys.argv[1:3]
flock = fcntl.flock
def replace_after_unlock(fd, operation):
    flock(fd, operation)
    if operation == fcntl.LOCK_UN:
        os.unlink(transcript)
        with open(transcript, 'wb') as output:
            output.write(replacement.encode('ascii'))
fcntl.flock = replace_after_unlock
"#;
const APPEND_ON_SLEEP: &str = r#"
transcript, added = sys.argv[1:3]
del sys.argv[1:3]
time.monotonic = lambda: 0
appended = False
def append_on_sleep(seconds):
    global appended
    if appended:
        os._exit(90)
    assert 0 < seconds <= 0.25
    with open(transcript, 'ab') as output:
        output.write(added.encode('ascii'))
    appended = True
time.sleep = append_on_sleep
"#;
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
fn terminal_read_exports_the_exact_range_and_preserves_the_plain_record() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let mut record = terminal.record();
    let identity = terminal.fixture.attempt(terminal.mutation(&record));
    record["state"] = json!("ready");
    let expected = format!("{record}\n");
    assert_result(&identity.run("terminal-identity"), 0, expected.as_bytes());
    let output = identity_with_clock(&identity, NO_SLEEP, "2:4:30000");
    assert_read(&identity, &output, &record, b"enti", READY.len());
    let output = identity_with_clock(&identity, EXPIRE_WAIT, &format!("{}:4:5000", READY.len()));
    assert_read(&identity, &output, &record, b"", READY.len());
    let output = identity_with_clock(&identity, NO_SLEEP, "268435456:268435456:0");
    assert_read(&identity, &output, &record, b"", READY.len());
    close(&terminal);
    supervisor.wait(143);
}

#[test]
fn terminal_read_returns_bytes_appended_during_the_wait() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let output = root_python(&clock_loader(APPEND_ON_SLEEP))
        .arg(terminal.file("log"))
        .arg("growing")
        .args(identity.loader_args("terminal-identity"))
        .arg(format!("{}:4:30000", READY.len()))
        .output()
        .unwrap();
    let mut record = terminal.record();
    record["state"] = json!("ready");
    close(&terminal);
    supervisor.wait(143);
    assert_read(&identity, &output, &record, b"grow", READY.len() + 7);
}

#[test]
fn terminal_read_retains_the_log_opened_before_unlock() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let output = root_python(&clock_loader(REPLACE_AFTER_UNLOCK))
        .arg(terminal.file("log"))
        .arg(REPLACEMENT)
        .args(identity.loader_args("terminal-identity"))
        .arg("1:4:0")
        .output()
        .unwrap();
    let mut record = terminal.record();
    record["state"] = json!("ready");
    assert_eq!(
        read_root_file(&terminal.file("log")),
        REPLACEMENT.as_bytes()
    );
    assert_read(&identity, &output, &record, b"dent", READY.len());
    close(&terminal);
    supervisor.wait(143);
}

#[test]
fn terminal_read_refuses_missing_and_nonregular_logs_with_a_present_record() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let log = terminal.file("log");
    assert_result(
        &root_python("import os,sys; os.unlink(sys.argv[1])")
            .arg(&log)
            .output()
            .unwrap(),
        0,
        b"",
    );
    assert_result(&identity_with_clock(&identity, NO_SLEEP, "0:4:0"), 44, b"");
    assert_result(
        &root_python("import os,sys; os.mkfifo(sys.argv[1],0o600)")
            .arg(log)
            .output()
            .unwrap(),
        0,
        b"",
    );
    assert_result(
        &identity_with_clock(&identity, NO_SLEEP, "0:4:30000"),
        46,
        b"",
    );
    close(&terminal);
    supervisor.wait(143);
}

#[test]
fn terminal_read_releases_the_storage_lock_and_returns_when_the_supervisor_exits() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let mut child = root_python(&clock_loader(SYNC_SLEEP))
        .args(identity.loader_args("terminal-identity"))
        .arg(format!("{}:4:30000", READY.len()))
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
    assert_read(
        &identity,
        &child.wait_with_output().unwrap(),
        &record,
        b"",
        READY.len(),
    );
}

#[test]
fn terminal_read_rejects_malformed_and_out_of_bounds_arguments() {
    let terminal = TerminalFixture::new();
    let supervisor = start(&terminal);
    let identity = terminal.fixture.attempt(terminal.manifest());
    for argument in [
        "0:1",
        "268435457:4:1",
        "0:268435457:1",
        "0:4:30001",
        "-1:4:1",
        "0:-1:1",
        "0:4:-1",
        "00:4:1",
        "0:04:1",
        "0:4:01",
        "0:4:+1",
        "0:4:1:2",
    ] {
        let output = identity_with_clock(&identity, NO_SLEEP, argument);
        assert_eq!(output.status.code(), Some(49), "argument {argument}");
        assert_eq!(output.stdout, b"", "argument {argument}");
        assert_eq!(output.stderr, b"", "argument {argument}");
    }
    close(&terminal);
    supervisor.wait(143);
}

fn assert_read(
    attempt: &Attempt<'_>,
    output: &Output,
    record: &Value,
    bytes: &[u8],
    total_size: usize,
) {
    assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let (line, header) = stdout.split_once('\n').unwrap_or_default();
    assert_eq!(line, record.to_string());
    let header: Value = serde_json::from_str(header).unwrap_or_default();
    let sizes = if bytes.is_empty() {
        vec![]
    } else {
        vec![bytes.len()]
    };
    assert_eq!(
        header,
        json!({
            "version":1, "attempt":attempt.id, "total_size":total_size,
            "sizes":sizes, "digest":digest(bytes),
        })
    );
    let staged = (0..sizes.len())
        .flat_map(|index| fs::read(attempt.staged_path(&format!("chunk-{index}"))).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(staged, bytes);
    assert_result(
        &root_python("import os,sys; sys.exit(os.path.lexists(sys.argv[1]))")
            .arg(attempt.state_path("finished"))
            .output()
            .unwrap(),
        0,
        b"",
    );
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
