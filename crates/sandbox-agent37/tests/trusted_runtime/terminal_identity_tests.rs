//! Real-UID request selection, input delivery, and retained terminal state.

use std::{
    fs,
    io::Read,
    process::{Child, Command, Stdio},
};

use serde_json::{Value, json};

use super::{
    fixture::{read_root_file, root_python},
    terminal_fixture::{PREFIX, TerminalFixture, assert_result},
};

fn write_record(terminal: &TerminalFixture, bytes: &[u8]) {
    let output = root_python(
        "import os,sys;open(sys.argv[1],'wb').write(bytes.fromhex(sys.argv[2]));os.chmod(sys.argv[1],0o600)",
    )
    .arg(terminal.file("identity.json"))
    .arg(bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
    .output()
    .unwrap();
    assert_result(&output, 0, b"");
}

#[test]
fn terminal_input_acknowledges_exact_pty_bytes_and_erases_the_upload() {
    let terminal = TerminalFixture::new();
    terminal.init();
    let attempt = terminal.start_attempt(8192);
    let child = terminal.start(
        &attempt,
        r#"
exec /usr/bin/python3 -I -S -c '
import os,tty
tty.setraw(0)
os.write(1,b"input-ready\n")
received=bytearray()
while len(received)<7:
 received.extend(os.read(0,7-len(received)))
os.write(1,received)
'
"#,
    );
    terminal.wait_for_output(b"input-ready\n");
    let record = terminal.record();
    let input = terminal.input_attempt(&record, b"wrong peer");
    let mut replacement = root_python(include_str!("terminal_socket_replacement.py"))
        .arg(terminal.file("sock"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_ready(&mut replacement);
    let rejected = input.run_input();
    let checked = replacement.wait_with_output().unwrap();
    assert_result(&rejected, 49, b"");
    assert_result(&checked, 0, b"");
    terminal.assert_input_removed(&input);

    let input = terminal.input_attempt(&record, b"\0\xffab\r\n\x04");
    assert_result(&input.run_input(), 0, b"{}\n");
    terminal.assert_input_removed(&input);
    child.wait(0);
    assert_eq!(
        read_root_file(&terminal.file("log")),
        b"input-ready\n\0\xffab\r\n\x04"
    );

    let input = terminal.input_attempt(&record, b"exited");
    assert_result(&input.run_input(), 49, b"");
    terminal.assert_input_removed(&input);
}

#[test]
fn terminal_input_distinguishes_a_pty_timeout_from_an_identity_conflict() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    let child = terminal.start(
        &attempt,
        r#"exec /usr/bin/python3 -I -S -c '
import os,signal,tty
tty.setraw(0)
os.write(1,b"not-reading-input\n")
while True: signal.pause()
'"#,
    );
    terminal.wait_for_output(b"not-reading-input\n");
    let record = terminal.record();
    let input = terminal.input_attempt(&record, &vec![b'x'; 16 * 1024]);
    assert_result(&input.run_input(), 50, b"");
    terminal.assert_input_removed(&input);
    assert_result(&input.run("terminal-close"), 0, b"");
    child.wait(143);
    terminal.assert_identity_state(&record, "exited");
    terminal.assert_capture_outcome(&record, "complete");
}

#[test]
fn terminal_identity_rejects_invalid_records_and_fences_stale_selectors() {
    let terminal = TerminalFixture::new();
    terminal.init();
    let attempt = terminal.start_attempt(8192);
    let child = terminal.start(
        &attempt,
        "printf 'identity-ready\\n'; IFS= read -r input; exit 0",
    );
    terminal.wait_for_output(b"identity-ready\r\n");
    let record = terminal.record();

    let mut wrong_boot = record.clone();
    wrong_boot["boot_id"] = json!("00000000-0000-0000-0000-000000000000");
    let mut wrong_start = record.clone();
    wrong_start["start"] = json!("0");
    for conflict in [&wrong_boot, &wrong_start] {
        write_record(&terminal, &serde_json::to_vec(conflict).unwrap());
        assert_result(&terminal.identity(terminal.manifest()), 49, b"");
        let mutation = terminal.input_attempt(conflict, b"stale selector");
        assert_result(&mutation.run_input(), 49, b"");
        terminal.assert_input_removed(&mutation);
        assert_result(&mutation.run("terminal-close"), 49, b"");
        let supervisor = root_python(
            "import os,select,sys\npid=int(sys.argv[1]);fd=os.pidfd_open(pid)\nstart=open(f'/proc/{pid}/stat').read().rsplit(') ',1)[1].split()[19]\nassert start==sys.argv[2]\np=select.poll();p.register(fd,select.POLLIN);assert not p.poll(0)",
        )
        .arg(record["pid"].as_u64().unwrap().to_string())
        .arg(record["start"].as_str().unwrap())
        .output()
        .unwrap();
        assert_result(&supervisor, 0, b"");
    }

    let mut reused_pid = record.clone();
    reused_pid["pid"] = json!(std::process::id());
    reused_pid["start"] = json!("0");
    write_record(&terminal, &serde_json::to_vec(&reused_pid).unwrap());
    assert_result(&terminal.identity(terminal.manifest()), 49, b"");

    let mut record_version = record.clone();
    record_version["schema"] = json!(format!(
        "{}-unrecognized",
        record["schema"].as_str().unwrap()
    ));
    let mut extra_field = record.clone();
    extra_field["extra"] = json!(null);
    let mut wrong_operation = record.clone();
    wrong_operation["operation_id"] = json!("00000000-0000-0000-0000-000000000000");
    let repeated_key = [
        b"{\"pid\":1,".as_slice(),
        &serde_json::to_vec(&record).unwrap()[1..],
    ]
    .concat();
    for invalid in [
        b"{".to_vec(),
        serde_json::to_vec(&record_version).unwrap(),
        serde_json::to_vec(&extra_field).unwrap(),
        serde_json::to_vec(&wrong_operation).unwrap(),
        repeated_key,
        vec![b' '; 1025],
    ] {
        write_record(&terminal, &invalid);
        assert_result(&terminal.identity(terminal.manifest()), 49, b"");
    }
    write_record(&terminal, &serde_json::to_vec(&record).unwrap());
    let mut additional = root_python(
        "import ctypes,os,signal,sys;signal.alarm(10);assert ctypes.CDLL(None).prctl(15,sys.argv[1].encode('ascii'),0,0,0)==0;os.write(1,b'ready');os.read(0,1)",
    )
    .arg(terminal.fixture.layout().parameters().terminal_process_name)
    .arg("terminal-supervise")
    .arg(format!("{PREFIX}{}", terminal.terminal_id))
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    wait_for_ready(&mut additional);
    let duplicate = terminal.identity(terminal.manifest());
    let mutation = terminal.input_attempt(&record, b"duplicate tag");
    let rejected_input = mutation.run_input();
    let rejected_close = mutation.run("terminal-close");
    assert_eq!(additional.wait().unwrap().code(), Some(0));
    assert_result(&duplicate, 49, b"");
    assert_result(&rejected_input, 49, b"");
    assert_result(&rejected_close, 49, b"");

    let input = terminal.input_attempt(&record, b"\n");
    assert_result(&input.run_input(), 0, b"{}\n");
    child.wait(0);

    for (exited, capture) in [(&wrong_boot, "pending"), (&reused_pid, "complete")] {
        write_record(&terminal, &serde_json::to_vec(exited).unwrap());
        terminal.write_capture_outcome(exited, capture);
        terminal.assert_identity_state(exited, "exited");
        let close = terminal.fixture.attempt(terminal.mutation(exited));
        assert_result(&close.run("terminal-close"), 0, b"");
    }
    assert_untagged_conflict(&terminal, record);
}

fn assert_untagged_conflict(terminal: &TerminalFixture, mut record: Value) {
    let mut untagged = Command::new("/usr/bin/cat")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = untagged.id();
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let (_, fields) = stat.rsplit_once(") ").unwrap();
    let start = fields.split_whitespace().nth(19).unwrap();
    let boot_id = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    record["pid"] = json!(pid);
    record["start"] = json!(start);
    record["boot_id"] = json!(boot_id.trim());
    write_record(terminal, &serde_json::to_vec(&record).unwrap());

    let inspection = terminal.identity(terminal.manifest());
    let close = terminal.fixture.attempt(terminal.mutation(&record));
    let rejected_close = close.run("terminal-close");
    assert_eq!(untagged.wait().unwrap().code(), Some(0));
    assert_result(&inspection, 49, b"");
    assert_result(&rejected_close, 49, b"");
}

fn wait_for_ready(child: &mut Child) {
    let mut ready = [0; 5];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut ready)
        .unwrap();
    assert_eq!(&ready, b"ready");
}

#[test]
fn terminal_close_ends_the_session_and_retains_the_record_and_transcript() {
    let terminal = TerminalFixture::new();
    terminal.init();
    let attempt = terminal.start_attempt(8192);
    let child = terminal.start(
        &attempt,
        r#"
trap '' TERM
/usr/bin/python3 -I -S -c '
import os,signal
signal.signal(signal.SIGTERM,signal.SIG_IGN)
open("foreground-pid","w").write(str(os.getpid()))
os.write(1,b"ignoring-term\n")
signal.pause()
'
"#,
    );
    terminal.wait_for_output(b"ignoring-term\r\n");
    let record = terminal.record();
    let before = read_root_file(&terminal.file("log"));
    let close = terminal.fixture.attempt(terminal.mutation(&record));
    assert_result(&close.run("terminal-close"), 0, b"");
    child.wait(137);
    assert_result(&close.run("terminal-close"), 0, b"");
    terminal.assert_identity_state(&record, "exited");
    terminal.assert_capture_outcome(&record, "complete");
    assert_eq!(terminal.record(), record);
    assert!(read_root_file(&terminal.file("log")).starts_with(&before));
    let pid = read_root_file(&terminal.fixture.destination("foreground-pid"));
    let output = root_python("import os,select,sys\ntry: fd=os.pidfd_open(int(sys.argv[1]))\nexcept ProcessLookupError: sys.exit(0)\np=select.poll();p.register(fd,select.POLLIN);sys.exit(not bool(p.poll(0)))")
        .arg(std::str::from_utf8(&pid).unwrap()).output().unwrap();
    assert_result(&output, 0, b"");
}
