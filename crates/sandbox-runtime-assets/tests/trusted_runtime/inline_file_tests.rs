//! Real-account checks for stdin file assembly and its payload identity.

use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_runtime_assets::trusted_runtime::{command, exit_codes};

use super::fixture::{Attempt, Fixture, read_root_file, root_python};

fn assemble(attempt: &Attempt<'_>, encoded: &str) -> Output {
    let command = command::assemble_inline(&attempt.fixture.layout(), &attempt.id, &attempt.digest);
    let mut child = Command::new("/usr/bin/bash")
        .args(["-c", &command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(encoded.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn inline_assembly_creates_the_same_private_payload_for_the_atomic_writer() {
    let fixture = Fixture::new();
    let bytes = b"binary\0\xff\r\n";
    let attempt = fixture.attempt(Attempt::write_manifest(&fixture, "file", bytes));
    let output = assemble(&attempt, &STANDARD.encode(bytes));
    assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
    assert!(output.stdout.is_empty() && output.stderr.is_empty());

    let payload = attempt.state_path("payload");
    assert_eq!(read_root_file(&payload), bytes);
    let permissions = root_python(
        "import os, stat, sys; s = os.stat(sys.argv[1]); print(s.st_uid, stat.S_IMODE(s.st_mode))",
    )
    .arg(payload)
    .output()
    .unwrap();
    assert!(permissions.status.success());
    assert_eq!(permissions.stdout, b"0 384\n");
    assert_eq!(attempt.run("write").status.code(), Some(0));
    assert_eq!(read_root_file(&fixture.destination("file")), bytes);
    assert_eq!(attempt.run("clean").status.code(), Some(0));
}

#[test]
fn inline_assembly_rejects_short_long_wrong_digest_and_invalid_base64_payloads() {
    let fixture = Fixture::new();
    for (case, encoded) in [
        ("short", STANDARD.encode(b"goo")),
        ("long", STANDARD.encode(b"goods")),
        ("wrong digest", STANDARD.encode(b"evil")),
        ("invalid base64", "!!!!!!!!".to_owned()),
    ] {
        let attempt = fixture.attempt(Attempt::write_manifest(&fixture, "file", b"good"));
        let output = assemble(&attempt, &encoded);
        assert_eq!(
            output.status.code(),
            Some(exit_codes::STAGED_PAYLOAD_INVALID),
            "{case}",
        );
        let payload_absent = root_python("import os, sys; assert not os.path.lexists(sys.argv[1])")
            .arg(attempt.state_path("payload"))
            .output()
            .unwrap();
        assert!(payload_absent.status.success(), "{case}");
        assert_eq!(attempt.run("clean").status.code(), Some(0));
    }
}
