//! Exact PTY input delivery from the terminal helper's stdin.

use std::{
    io::Write,
    process::{Output, Stdio},
};

use serde_json::json;

use super::{
    fixture::{Attempt, digest, read_root_file},
    terminal_fixture::{INPUT_FILE, TerminalFixture, TerminalProcess, assert_result},
};

const BYTES: &[u8] = b"\0\xffab\r\n\x04";
const ENCODED: &[u8] = b"AP9hYg0KBA==";
const READY: &[u8] = b"inline-ready\n";

#[test]
fn terminal_inline_input_delivers_exact_bytes_without_a_payload_file() {
    let terminal = TerminalFixture::new();
    let child = reader(&terminal);
    let input = input_attempt(&terminal, BYTES.len(), BYTES);
    assert_result(&run(&input, "stdin:10000", ENCODED), 0, b"{}\n");
    terminal.assert_input_removed(&input);
    child.wait(0);
    assert_transcript(&terminal);
}

#[test]
fn terminal_inline_input_rejects_length_digest_and_encoding_before_delivery() {
    let terminal = TerminalFixture::new();
    let child = reader(&terminal);
    for (size, bytes, encoded) in [
        (BYTES.len(), b"wrong!!".as_slice(), ENCODED),
        (BYTES.len(), BYTES, &ENCODED[..ENCODED.len() - 1]),
        (BYTES.len(), BYTES, b"AP9hYg0KB!=="),
        (BYTES.len(), BYTES, b"AP9hYg0KBA==\n"),
        (BYTES.len() + 1, BYTES, ENCODED),
    ] {
        let input = input_attempt(&terminal, size, bytes);
        input.stage(INPUT_FILE, b"sentinel");
        assert_result(&run(&input, "stdin:10000", encoded), 51, b"");
        assert_eq!(
            std::fs::read(input.staged_path(INPUT_FILE)).unwrap(),
            b"sentinel"
        );
    }
    assert_eq!(read_root_file(&terminal.file("log")), READY);
    let input = input_attempt(&terminal, BYTES.len(), BYTES);
    assert_result(&run(&input, "stdin:10000", ENCODED), 0, b"{}\n");
    child.wait(0);
    assert_transcript(&terminal);
}

#[test]
fn terminal_inline_input_refuses_malformed_budget_arguments() {
    let terminal = TerminalFixture::new();
    let child = reader(&terminal);
    let input = input_attempt(&terminal, BYTES.len(), BYTES);
    for argument in [
        "stdin:",
        "stdin:01",
        "stdin:-1",
        "stdin:27001",
        "stdin:+1",
        "stdIn:10000",
    ] {
        assert_result(&run(&input, argument, ENCODED), 49, b"");
    }
    assert_result(&run(&input, "stdin:10000", ENCODED), 0, b"{}\n");
    child.wait(0);
    assert_transcript(&terminal);
}

fn run(attempt: &Attempt<'_>, argument: &str, encoded: &[u8]) -> Output {
    let mut child = attempt
        .command("terminal-input")
        .arg(argument)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(encoded).unwrap();
    child.wait_with_output().unwrap()
}

fn input_attempt<'a>(terminal: &'a TerminalFixture, size: usize, bytes: &[u8]) -> Attempt<'a> {
    let mut manifest = terminal.mutation(&terminal.record());
    manifest["expected_size"] = json!(size);
    manifest["expected_digest"] = json!(digest(bytes));
    terminal.fixture.attempt(manifest)
}

fn reader(terminal: &TerminalFixture) -> TerminalProcess {
    let child = terminal.start(
        &terminal.start_attempt(8192),
        r#"exec /usr/bin/python3 -I -S -c '
import os,signal,tty
signal.alarm(10)
tty.setraw(0)
os.write(1,b"inline-ready\n")
data=bytearray()
while len(data)<7:
 data.extend(os.read(0,7-len(data)))
os.write(1,data)
'"#,
    );
    terminal.wait_for_output(READY);
    child
}

fn assert_transcript(terminal: &TerminalFixture) {
    assert_eq!(
        read_root_file(&terminal.file("log")),
        [READY, BYTES].concat()
    );
}
