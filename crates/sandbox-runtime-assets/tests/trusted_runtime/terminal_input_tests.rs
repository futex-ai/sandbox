//! Real-UID delivery of verified bytes through the terminal socket and PTY.

use super::{
    fixture::{digest, read_root_file, root_python},
    helper_sources::LOADER,
    terminal_fixture::{INPUT_FILE, TerminalFixture, TerminalProcess, assert_result},
};

const INPUT_LIMIT: usize = 4 * 1024 * 1024;
const READY: &[u8] = b"input-reader-ready\n";
const CLOCK_WRAPPER: &str = include_str!("terminal_input_clock.py");
const CLOCK_BUDGET_MS: u64 = 3000;
const CLOCK_PAYLOAD_SIZE: usize = 2 * 1024 * 1024;

#[test]
fn terminal_input_rejects_wrong_digest_before_delivering_bytes() {
    let terminal = TerminalFixture::new();
    let expected = b"expected";
    let child = start_reader(&terminal, expected.len());
    let record = terminal.record();
    let input = terminal.input_attempt(&record, expected);
    input.stage(INPUT_FILE, b"modified");
    assert_result(&input.run_input(), 51, b"");
    terminal.assert_input_removed(&input);

    assert_delivery(&terminal, expected);
    child.wait(0);
    assert_received(&terminal, expected);
}

#[test]
fn terminal_input_delivers_and_acknowledges_the_full_limit() {
    let terminal = TerminalFixture::new();
    let data = [0, 0xff, b'\n', 0x04].repeat(INPUT_LIMIT / 4);
    let child = start_reader(&terminal, data.len());
    assert_delivery(&terminal, &data);
    child.wait(0);
    assert_received(&terminal, &data);
}

#[test]
fn terminal_input_sender_checks_the_cutoff_after_sending_the_payload() {
    assert_delivery_after_delay(ClockPeer::Sender);

    let terminal = TerminalFixture::new();
    let child = terminal.start(
        &terminal.start_attempt(8192),
        "/usr/bin/stty raw -echo\nprintf 'input-reader-ready\\n'\nexec /usr/bin/cat >/dev/null",
    );
    terminal.wait_for_output(READY);
    assert_clock_input(&terminal, ClockPeer::Sender, true, 50, b"");
    let close = terminal
        .fixture
        .attempt(terminal.mutation(&terminal.record()));
    assert_result(&close.run("terminal-close"), 0, b"");
    child.wait(143);
}

#[test]
fn terminal_input_supervisor_checks_the_cutoff_before_writing_to_the_pty() {
    assert_delivery_after_delay(ClockPeer::Supervisor);

    let terminal = TerminalFixture::new();
    let child = start_reader_with_loader(
        &terminal,
        CLOCK_PAYLOAD_SIZE,
        &clock_loader(ClockPeer::Supervisor, true),
    );
    assert_clock_input(&terminal, ClockPeer::Supervisor, true, 50, b"");

    let expired = terminal.input_attempt(&terminal.record(), b"expired before dispatch");
    let rejected = expired.command("terminal-input").arg("0").output().unwrap();
    assert_result(&rejected, 53, b"");
    terminal.assert_input_removed(&expired);

    let followup = vec![b'y'; CLOCK_PAYLOAD_SIZE];
    assert_delivery(&terminal, &followup);
    child.wait(0);
    assert_received(&terminal, &followup);
}

#[derive(Clone, Copy)]
enum ClockPeer {
    Sender,
    Supervisor,
}

fn clock_loader(peer: ClockPeer, expires: bool) -> String {
    let peer = match peer {
        ClockPeer::Sender => "sender",
        ClockPeer::Supervisor => "supervisor",
    };
    let expires = if expires { "True" } else { "False" };
    format!("{CLOCK_WRAPPER}\nrun({LOADER:?}, {peer:?}, {expires}, {CLOCK_BUDGET_MS})")
}

fn assert_delivery_after_delay(peer: ClockPeer) {
    let terminal = TerminalFixture::new();
    let child = match peer {
        ClockPeer::Sender => start_reader(&terminal, CLOCK_PAYLOAD_SIZE),
        ClockPeer::Supervisor => {
            start_reader_with_loader(&terminal, CLOCK_PAYLOAD_SIZE, &clock_loader(peer, false))
        }
    };
    assert_clock_input(&terminal, peer, false, 0, b"{}\n");
    child.wait(0);
    assert_received(&terminal, &vec![b'x'; CLOCK_PAYLOAD_SIZE]);
}

fn assert_clock_input(
    terminal: &TerminalFixture,
    peer: ClockPeer,
    expires: bool,
    code: i32,
    stdout: &[u8],
) {
    let data = vec![b'x'; CLOCK_PAYLOAD_SIZE];
    let input = terminal.input_attempt(&terminal.record(), &data);
    let mut command = match peer {
        ClockPeer::Sender => root_python(&clock_loader(peer, expires)),
        ClockPeer::Supervisor => root_python(LOADER),
    };
    let output = command
        .args(input.loader_args("terminal-input"))
        .arg(CLOCK_BUDGET_MS.to_string())
        .output()
        .unwrap();
    assert_result(&output, code, stdout);
    terminal.assert_input_removed(&input);
}

fn start_reader(terminal: &TerminalFixture, size: usize) -> TerminalProcess {
    start_reader_with_loader(terminal, size, LOADER)
}

fn start_reader_with_loader(
    terminal: &TerminalFixture,
    size: usize,
    loader: &str,
) -> TerminalProcess {
    let attempt = terminal.start_attempt(8192);
    let profile = format!(
        r#"exec /usr/bin/python3 -I -S -c '
import hashlib,os,sys,tty
tty.setraw(0)
os.write(1,b"input-reader-ready\n")
remaining = int(sys.argv[1])
digest = hashlib.sha256()
while remaining:
    chunk = os.read(0, min(remaining, 65536))
    if not chunk:
        raise EOFError()
    remaining -= len(chunk)
    digest.update(chunk)
os.write(1,digest.hexdigest().encode() + b"\n")
' {size}"#,
    );
    let child = terminal.start_with_loader(&attempt, &profile, loader);
    terminal.wait_for_output(READY);
    child
}

fn assert_delivery(terminal: &TerminalFixture, bytes: &[u8]) {
    let input = terminal.input_attempt(&terminal.record(), bytes);
    assert_result(&input.run_input(), 0, b"{}\n");
    terminal.assert_input_removed(&input);
}

fn assert_received(terminal: &TerminalFixture, bytes: &[u8]) {
    let mut transcript = READY.to_vec();
    transcript.extend(format!("{}\n", digest(bytes)).bytes());
    assert_eq!(read_root_file(&terminal.file("log")), transcript);
}
