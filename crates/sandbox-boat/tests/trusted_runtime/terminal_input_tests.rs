//! Real-UID delivery of verified bytes through the terminal socket and PTY.

use super::{
    fixture::{digest, read_root_file},
    terminal_fixture::{INPUT_FILE, TerminalFixture, TerminalProcess, assert_result},
};

const INPUT_LIMIT: usize = 4 * 1024 * 1024;
const READY: &[u8] = b"input-reader-ready\n";

#[test]
fn terminal_input_rejects_wrong_digest_before_delivering_bytes() {
    let terminal = TerminalFixture::new();
    let expected = b"expected";
    let child = start_reader(&terminal, expected.len());
    let record = terminal.record();
    let input = terminal.input_attempt(&record, expected);
    input.stage(INPUT_FILE, b"modified");
    assert_result(&input.run("terminal-input"), 51, b"");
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

fn start_reader(terminal: &TerminalFixture, size: usize) -> TerminalProcess {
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
    let child = terminal.start(&attempt, &profile);
    terminal.wait_for_output(READY);
    child
}

fn assert_delivery(terminal: &TerminalFixture, bytes: &[u8]) {
    let input = terminal.input_attempt(&terminal.record(), bytes);
    assert_result(&input.run("terminal-input"), 0, b"{}\n");
    terminal.assert_input_removed(&input);
}

fn assert_received(terminal: &TerminalFixture, bytes: &[u8]) {
    let mut transcript = READY.to_vec();
    transcript.extend(format!("{}\n", digest(bytes)).bytes());
    assert_eq!(read_root_file(&terminal.file("log")), transcript);
}
