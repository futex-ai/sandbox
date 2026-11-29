//! Real-UID request selection, input delivery, and retained terminal state.

use std::{
    fs,
    io::Read,
    process::{Child, Command, Stdio},
};

use serde_json::{Value, json};

use super::{
    fixture::{read_root_file, root_python},
    terminal_fixture::{INPUT_FILE, PREFIX, TerminalFixture, assert_result},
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

fn assert_upload_removed(terminal: &TerminalFixture, attempt: &str) {
    assert!(
        !terminal
            .fixture
            .home
            .join(".sandbox-boat")
            .join(attempt)
            .join(INPUT_FILE)
            .exists()
    );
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
    let input = terminal.fixture.attempt(terminal.mutation(&record));
    input.stage(INPUT_FILE, b"wrong peer");
    let mut replacement = root_python(include_str!("terminal_socket_replacement.py"))
        .arg(terminal.file("sock"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_ready(&mut replacement);
    let rejected = input.run("terminal-input");
    let checked = replacement.wait_with_output().unwrap();
    assert_result(&rejected, 49, b"");
    assert_result(&checked, 0, b"");
    assert_upload_removed(&terminal, &input.id);

    let input = terminal.fixture.attempt(terminal.mutation(&record));
    input.stage(INPUT_FILE, b"\0\xffab\r\n\x04");
    assert_result(&input.run("terminal-input"), 0, b"{}\n");
    assert_upload_removed(&terminal, &input.id);
    child.wait(0);
    assert_eq!(
        read_root_file(&terminal.file("log")),
        b"input-ready\n\0\xffab\r\n\x04"
    );

    let input = terminal.fixture.attempt(terminal.mutation(&record));
    input.stage(INPUT_FILE, b"exited");
    assert_result(&input.run("terminal-input"), 49, b"");
    assert_upload_removed(&terminal, &input.id);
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
    let input = terminal
        .fixture
        .attempt(terminal.mutation(&terminal.record()));
    input.stage(INPUT_FILE, &vec![b'x'; 4 * 1024 * 1024]);
    assert_result(&input.run("terminal-input"), 50, b"");
    assert_upload_removed(&terminal, &input.id);
    assert_result(&input.run("terminal-close"), 0, b"");
    child.wait(143);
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
        let mutation = terminal.fixture.attempt(terminal.mutation(conflict));
        mutation.stage(INPUT_FILE, b"stale selector");
        assert_result(&mutation.run("terminal-input"), 49, b"");
        assert_upload_removed(&terminal, &mutation.id);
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
    record_version["schema"] = json!("sandbox-boat-terminal-identity-v2");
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
        "import ctypes,os,signal;signal.alarm(10);assert ctypes.CDLL(None).prctl(15,b'boat-terminal',0,0,0)==0;os.write(1,b'ready');os.read(0,1)",
    )
    .arg("terminal-supervise")
    .arg(format!("{PREFIX}{}", terminal.terminal_id))
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    wait_for_ready(&mut additional);
    let duplicate = terminal.identity(terminal.manifest());
    let mutation = terminal.fixture.attempt(terminal.mutation(&record));
    mutation.stage(INPUT_FILE, b"duplicate tag");
    let rejected_input = mutation.run("terminal-input");
    let rejected_close = mutation.run("terminal-close");
    assert_eq!(additional.wait().unwrap().code(), Some(0));
    assert_result(&duplicate, 49, b"");
    assert_result(&rejected_input, 49, b"");
    assert_result(&rejected_close, 49, b"");

    let input = terminal.fixture.attempt(terminal.mutation(&record));
    input.stage(INPUT_FILE, b"\n");
    assert_result(&input.run("terminal-input"), 0, b"{}\n");
    child.wait(0);

    for exited in [&wrong_boot, &reused_pid] {
        write_record(&terminal, &serde_json::to_vec(exited).unwrap());
        assert_exited(&terminal, exited);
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

fn assert_exited(terminal: &TerminalFixture, record: &Value) {
    let mut expected = record.clone();
    expected["state"] = json!("exited");
    let output = serde_json::to_string(&expected).unwrap() + "\n";
    assert_result(
        &terminal.identity(terminal.manifest()),
        0,
        output.as_bytes(),
    );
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
    assert_exited(&terminal, &record);
    assert_eq!(terminal.record(), record);
    assert!(read_root_file(&terminal.file("log")).starts_with(&before));
    let pid = read_root_file(&terminal.fixture.destination("foreground-pid"));
    let output = root_python("import os,select,sys\ntry: fd=os.pidfd_open(int(sys.argv[1]))\nexcept ProcessLookupError: sys.exit(0)\np=select.poll();p.register(fd,select.POLLIN);sys.exit(not bool(p.poll(0)))")
        .arg(std::str::from_utf8(&pid).unwrap()).output().unwrap();
    assert_result(&output, 0, b"");
}
