//! Real detached supervisor, offset reads, and boot fencing.

use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Command, Output, Stdio},
    time::Duration,
};

use sandbox_runtime_assets::trusted_runtime::{
    attach::{self, Decoder, Frame},
    command,
};
use serde_json::{Value, json};

use super::{
    fixture::{Attempt, Fixture, read_root_file, root_python},
    helper_sources::LOADER,
};

const BUDGET: Duration = Duration::from_secs(10);
const OVERRIDE_LOADER: &str = r#"
import sys

loader, boot_id, log_limit = sys.argv[1:4]
namespace = {'__name__': 'test_loader'}
exec(compile(loader, '<production-loader>', 'exec'), namespace)
options = {}
if boot_id:
    options['boot_id_path'] = boot_id
if log_limit:
    options['event_log_limit'] = int(log_limit)
try:
    namespace['load'](*sys.argv[4:], **options)
except Exception:
    raise SystemExit(49)
"#;

fn process(fixture: &Fixture, script: &str) -> Value {
    json!({
        "operation":"process", "command":"/usr/bin/python3",
        "args":["-I","-S","-c",script], "cwd":fixture.workspace, "envs":{},
        "timeout_ms":10000
    })
}

fn shell(command: &str) -> Command {
    let mut shell = Command::new("/usr/bin/bash");
    shell.args(["-c", command]);
    shell
}

fn launch(attempt: &Attempt<'_>) {
    let command =
        command::detached_supervise(&attempt.fixture.layout(), &attempt.id, &attempt.digest);
    let launched = shell(&command).output().unwrap();
    assert!(launched.status.success(), "{:?}", launched.stderr);
    assert!(launched.stdout.is_empty());
    assert!(launched.stderr.is_empty());
}

fn read_log(attempt: &Attempt<'_>, offset: u64, duration: Duration) -> Command {
    let command = attach::command(
        &attempt.fixture.layout(),
        &attempt.id,
        &attempt.digest,
        offset,
        duration,
    )
    .unwrap();
    shell(&command)
}

fn frames(attempt: &Attempt<'_>, offset: u64, output: Output) -> (Vec<u8>, Frame) {
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(output.stderr.is_empty());
    let mut decoder = Decoder::new(&attempt.id, offset);
    let mut bytes = Vec::new();
    let mut terminal = None;
    for line in output.stdout.lines() {
        match decoder.frame(line.unwrap().as_bytes()).unwrap() {
            Frame::Data(data) => bytes.extend(data),
            frame => assert!(terminal.replace(frame).is_none()),
        }
    }
    assert_eq!(decoder.offset(), offset + bytes.len() as u64);
    (bytes, terminal.unwrap())
}

fn root_record(attempt: &Attempt<'_>, file: &str) -> Value {
    serde_json::from_slice(&read_root_file(&attempt.state_path(file))).unwrap()
}

fn overridden(attempt: &Attempt<'_>, action: &str, boot_id: &str, cap: &str) -> Command {
    let mut helper = root_python(OVERRIDE_LOADER);
    helper
        .args([LOADER, boot_id, cap])
        .args(attempt.loader_args(action));
    helper
}

fn running(pid: u64) -> bool {
    let Ok(status) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let phase = status.rsplit_once(") ").unwrap().1.as_bytes()[0];
    !matches!(phase, b'Z' | b'X' | b'x')
}

#[test]
fn detached_launcher_returns_with_private_log_and_attach_resumes_exact_offsets() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(process(&fixture, "print('detached')"));
    launch(&attempt);
    let supervisor = root_record(&attempt, "supervisor.json");
    assert_eq!(supervisor["attempt"], attempt.id);
    assert!(running(supervisor["pid"].as_u64().unwrap()));
    let mode = root_python(
        "import os,stat,sys; s=os.stat(sys.argv[1]); print(s.st_uid,stat.S_IMODE(s.st_mode))",
    )
    .arg(attempt.state_path("events.log"))
    .output()
    .unwrap();
    assert_eq!(mode.stdout, b"0 384\n");

    let start = 3;
    let first = read_log(&attempt, start, Duration::from_millis(250))
        .output()
        .unwrap();
    let (prefix, frame) = frames(&attempt, start, first);
    assert!(matches!(frame, Frame::Reconnect));
    let initial = read_root_file(&attempt.state_path("events.log"));
    assert_eq!(prefix, initial[start as usize..]);
    assert!(!prefix.is_empty());

    let next = initial.len() as u64;
    assert!(attempt.run("release").status.success());
    let mut attach = read_log(&attempt, next, BUDGET)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(attach.stdout.take().unwrap());
    let mut decoder = Decoder::new(&attempt.id, next);
    let mut data = Vec::new();
    loop {
        let mut line = Vec::new();
        assert_ne!(output.read_until(b'\n', &mut line).unwrap(), 0);
        assert_eq!(line.pop(), Some(b'\n'));
        let Frame::Data(bytes) = decoder.frame(&line).unwrap() else {
            panic!("attach ended before the success event");
        };
        data.extend(bytes);
        if data.ends_with(b"\"kind\":\"success\"}\n") {
            break;
        }
    }
    assert!(attempt.run("ack").status.success());
    let mut line = String::new();
    assert_ne!(output.read_line(&mut line).unwrap(), 0);
    assert!(matches!(
        decoder.frame(line.trim_end().as_bytes()).unwrap(),
        Frame::End
    ));
    assert_eq!(output.read_line(&mut line).unwrap(), 0);
    assert!(attach.wait().unwrap().success());
    let log = read_root_file(&attempt.state_path("events.log"));
    assert_eq!(data, log[next as usize..]);
    assert!(
        data.windows(b"ZGV0YWNoZWQK".len())
            .any(|part| part == b"ZGV0YWNoZWQK")
    );
    assert!(attempt.run("clean").status.success());
}

#[test]
fn log_cap_ends_the_supervisor_and_kills_the_workload_group() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(process(
        &fixture,
        "import os,signal\nif not (pid := os.fork()): signal.pause()\nopen('descendant','w').write(str(pid))\nos.write(1,b'x'*4096)\nsignal.pause()",
    ));
    let launched = overridden(&attempt, "supervise", "", "2048")
        .arg("detached")
        .output()
        .unwrap();
    assert!(launched.status.success());
    assert!(attempt.run("release").status.success());
    let mut read = overridden(&attempt, "attach", "", "2048");
    let (log, frame) = frames(&attempt, 0, read.arg("0:10000").output().unwrap());
    assert!(matches!(frame, Frame::End));
    assert!(log.len() <= 2048);
    let child = root_record(&attempt, "child.json");
    let descendant: u64 = fs::read_to_string(fixture.destination("descendant"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(!running(child["pid"].as_u64().unwrap()));
    let killed = root_python(
        "import pathlib,sys,time\np=pathlib.Path('/proc',sys.argv[1],'stat')\nfor _ in range(1000):\n try:\n  if p.read_text().rsplit(') ',1)[1][0] in 'ZXx': break\n except FileNotFoundError: break\n time.sleep(.01)\nelse: raise SystemExit(1)",
    )
    .arg(descendant.to_string())
    .output()
    .unwrap();
    assert!(killed.status.success());
    assert!(attempt.run("clean").status.success());
}

#[test]
fn drained_unfinished_log_reports_lost_when_the_supervisor_is_gone() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(process(&fixture, "raise SystemExit(99)"));
    launch(&attempt);
    let pid = root_record(&attempt, "supervisor.json")["pid"]
        .as_u64()
        .unwrap();
    let stopped = root_python("import os,signal,sys;os.kill(int(sys.argv[1]),signal.SIGKILL)")
        .arg(pid.to_string())
        .output()
        .unwrap();
    assert!(stopped.status.success());
    let (bytes, frame) = frames(&attempt, 0, read_log(&attempt, 0, BUDGET).output().unwrap());
    assert!(!bytes.is_empty());
    assert!(matches!(frame, Frame::Lost));
    assert!(attempt.run("terminate").status.success());
    assert!(attempt.run("clean").status.success());
}

#[test]
fn terminate_stops_the_surviving_workload_and_allows_cleanup_after_supervisor_loss() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(process(&fixture, "import signal; signal.pause()"));
    launch(&attempt);
    assert!(attempt.run("release").status.success());
    let result = root_python(include_str!("orphaned_process.py"))
        .arg(LOADER)
        .args(attempt.loader_args("terminate"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn terminate_signals_each_surviving_group_member_by_pidfd_after_supervisor_loss() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(process(
        &fixture,
        "import os, pathlib, signal\nif not (pid := os.fork()): signal.pause()\n\
         pathlib.Path('member.tmp').write_text(str(pid))\nos.rename('member.tmp', 'member')\nsignal.pause()",
    ));
    launch(&attempt);
    assert_eq!(attempt.run("release").status.code(), Some(0));
    let result = root_python(include_str!("orphaned_process.py"))
        .arg(LOADER)
        .args(attempt.loader_args("terminate"))
        .arg(fixture.destination("member"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn terminate_succeeds_without_killing_a_matching_pid_from_another_boot() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(process(&fixture, "pass"));
    let output = root_python(include_str!("process_boot_fence.py"))
        .args([OVERRIDE_LOADER, LOADER, fixture.account.name.as_str()])
        .args(attempt.loader_args("terminate"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
