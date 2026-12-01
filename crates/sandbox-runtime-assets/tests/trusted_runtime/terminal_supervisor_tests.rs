//! Trusted PTY launch, confinement, and exact transcript bounds.

use std::fs;

use serde_json::json;

use super::{
    fixture::{read_root_file, root_python},
    helper_sources::LOADER,
    terminal_fixture::{PREFIX, SUPERVISE, TerminalFixture, assert_result, namespace_python},
};

#[test]
fn terminal_supervisor_confines_the_login_shell_and_records_its_identity() {
    let terminal = TerminalFixture::new();
    assert_result(&terminal.identity(terminal.manifest()), 44, b"");
    let attempt = terminal.start_attempt(8192);
    let profile = format!(
        r#"/usr/bin/python3 -I -S -c '
import json,os,socket,subprocess,sys
shell = int(sys.argv[1])
status = dict(line.split(":\t", 1) for line in open("/proc/%d/status" % shell) if ":\t" in line)
env = dict(item.split(b"=",1) for item in open("/proc/%d/environ" % shell,"rb").read().strip(b"\0").split(b"\0"))
env = {{key.decode(): value.decode() for key,value in env.items()}}
descriptors = []
for fd in os.listdir("/proc/self/fd"):
    try:
        os.readlink("/proc/self/fd/" + fd)
    except FileNotFoundError:
        continue
    descriptors.append(fd)
denied = []
for check in (lambda: os.listdir(sys.argv[2]), lambda: socket.socket(socket.AF_UNIX).connect(sys.argv[3])):
    try:
        check()
    except PermissionError:
        denied.append(True)
    else:
        denied.append(False)
print(json.dumps(dict(uids=os.getresuid(),gids=os.getresgid(),groups=os.getgroups(),
    expected_gid=__import__("pwd").getpwuid(os.getuid()).pw_gid, env=env, denied=denied,
    nnp=status["NoNewPrivs"].strip(),fds=sorted(descriptors),
    sudo=subprocess.call(["/usr/bin/sudo","-n","/usr/bin/id"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL))))
' "$$" {storage:?} {socket:?} > shell-result
/usr/bin/stty size
printf 'shell-probed\n'
IFS= read -r command
exit 0"#,
        storage = terminal.storage,
        socket = terminal.file("sock"),
    );
    let child = terminal.start(&attempt, &profile);
    terminal.wait_for_output(b"shell-probed\r\n");
    let record = terminal.record();
    let pid = record["pid"].as_u64().unwrap();
    let boot_id = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start = stat.rsplit_once(") ").unwrap().1.split_whitespace().nth(19);
    let expected = json!({
        "boot_id":boot_id.trim(),"operation_id":terminal.manifest()["operation_id"],
        "pid":pid,"schema":terminal.fixture.layout().parameters().terminal_schema,"start":start.unwrap(),
        "tag":format!("{PREFIX}{}", terminal.terminal_id),"terminal_id":terminal.terminal_id,
    });
    assert_eq!(record, expected);
    terminal.assert_capture_outcome(&record, "pending");
    let mut ready = expected;
    ready["state"] = json!("ready");
    let expected_wire = serde_json::to_string(&ready).unwrap() + "\n";
    assert_result(
        &terminal.identity(terminal.manifest()),
        0,
        expected_wire.as_bytes(),
    );
    let result = read_root_file(&terminal.fixture.destination("shell-result"));
    let result: serde_json::Value = serde_json::from_slice(&result).unwrap();
    let uid = terminal.fixture.account.uid;
    assert_eq!(result["uids"], json!([uid, uid, uid]));
    let gid = result["expected_gid"].as_u64().unwrap();
    assert_eq!(result["gids"], json!([gid, gid, gid]));
    assert_eq!(result["groups"], json!([]));
    assert_eq!(result["nnp"], "1");
    assert_ne!(result["sudo"], 0);
    assert_eq!(result["denied"], json!([true, true]));
    assert_eq!(result["fds"], json!(["0", "1", "2"]));
    let account = terminal
        .fixture
        .workload("import os,pwd;print(pwd.getpwuid(os.getuid()).pw_dir)");
    let home = String::from_utf8(account.stdout).unwrap();
    let name = &terminal.fixture.account.name;
    assert_eq!(
        result["env"],
        json!({
            "PATH":"/usr/local/bin:/usr/bin:/bin","HOME":home.trim(),"USER":name,"LOGNAME":name,
            "SHELL":"/bin/bash","LANG":"C.UTF-8","LC_ALL":"C.UTF-8","TERM":"xterm-256color"
        })
    );
    assert_eq!(
        read_root_file(&terminal.file("log")),
        b"40 120\r\nshell-probed\r\n"
    );

    assert!(
        !terminal
            .fixture
            .home
            .join(".sandbox-boat")
            .join(&attempt.id)
            .exists()
    );
    let modes = root_python(
        "import os,sys;assert not os.path.lexists(sys.argv[1]);print([(s.st_uid,oct(s.st_mode&0o777)) for s in map(os.lstat,sys.argv[2:])])",
    )
    .arg(terminal.fixture.state.join(&attempt.id))
    .args([&terminal.storage, &terminal.file("log"), &terminal.file("identity.json"), &terminal.file("sock"), &terminal.capture_path()])
    .output()
    .unwrap();
    assert_result(
        &modes,
        0,
        b"[(0, '0o700'), (0, '0o600'), (0, '0o600'), (0, '0o600'), (0, '0o600')]\n",
    );
    let input = terminal.input_attempt(&record, b"\n");
    assert_result(&input.run_input(), 0, b"{}\n");
    child.wait(0);
}

#[test]
fn terminal_supervisor_clips_login_output_and_drains_overflow() {
    for limit in [0, 1, 1023, 1025] {
        let terminal = TerminalFixture::new();
        let attempt = terminal.start_attempt(limit);
        let child = terminal.start(
            &attempt,
            r#"/usr/bin/python3 -I -S -c 'import sys;sys.stdout.buffer.write(b"01234567"*131072)'
exit 37"#,
        );
        child.wait(37);
        let captured = read_root_file(&terminal.file("log"));
        assert_eq!(captured.len(), limit);
        assert_eq!(captured, b"01234567".repeat(129)[..limit]);
        let record = terminal.record();
        terminal.assert_identity_state(&record, "exited");
        terminal.assert_capture_outcome(&record, "complete");
    }
}

#[test]
fn terminal_supervisor_drains_the_recorder_after_a_transcript_write_error() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8 * 1024 * 1024);
    let identity = terminal.fixture.attempt(terminal.manifest());
    let output = namespace_python(include_str!("terminal_transcript_failure.py"), true)
        .arg(LOADER)
        .arg(&terminal.storage)
        .arg(&terminal.fixture.workspace)
        .arg(terminal.capture_path())
        .args(attempt.loader_args(SUPERVISE))
        .arg(format!("{PREFIX}{}", terminal.terminal_id))
        .args(identity.loader_args("terminal-identity"))
        .output()
        .unwrap();
    assert_result(&output, 0, b"");
}

#[test]
fn terminal_rejects_a_limit_above_the_shared_ceiling_before_creating_storage() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(268_435_457);
    terminal.start(&attempt, "exit 0").wait(49);
    let exists = root_python("import os,sys;print(os.path.lexists(sys.argv[1]))")
        .arg(&terminal.storage)
        .output()
        .unwrap();
    assert_result(&exists, 0, b"False\n");
    let attempt = terminal.start_attempt(268_435_456);
    terminal.start(&attempt, "exit 0").wait(0);
}

#[test]
fn terminal_storage_rejects_symlinks_before_create_or_cleanup() {
    let terminal = TerminalFixture::new();
    let target = terminal.fixture.temporary.path().join("target");
    let attempt = terminal.fixture.attempt(terminal.restore_manifest());
    let output = root_python(
        "import os,sys;os.mkdir(sys.argv[1],0o700);open(sys.argv[1]+'/keep','wb').write(b'keep');os.symlink(*sys.argv[1:])",
    )
    .args([&target, &terminal.storage])
    .output()
    .unwrap();
    assert_result(&output, 0, b"");
    let actions = ["terminal-init", "terminal-restore-cleanup"];
    for action in actions {
        assert_result(&attempt.run(action), 46, b"");
    }
    let output = root_python("import os,sys;os.unlink(sys.argv[1])")
        .arg(&terminal.storage)
        .output()
        .unwrap();
    assert_result(&output, 0, b"");

    let source = r#"
import os
import sys

loader, state, target, *args = sys.argv[1:]
sys.argv = [sys.argv[0], *args]
saved = state + '-saved'
chdir = os.chdir

def replace_state_after_bundle_read(path):
    chdir(path)
    os.rename(state, saved)
    os.symlink(target, state)

os.chdir = replace_state_after_bundle_read
try:
    exec(loader)
finally:
    if os.path.islink(state):
        os.unlink(state)
    if os.path.isdir(saved):
        os.rename(saved, state)
"#;
    for action in actions {
        let output = root_python(source)
            .arg(LOADER)
            .args([&terminal.fixture.state, &target])
            .args(attempt.loader_args(action))
            .output()
            .unwrap();
        assert_result(&output, 46, b"");
    }
    terminal.init();
    let output = root_python("import os,sys;os.symlink(*sys.argv[1:])")
        .args([&target.join("keep"), &terminal.file("log")])
        .output()
        .unwrap();
    assert_result(&output, 0, b"");
    let attempt = terminal.start_attempt(100);
    terminal.start(&attempt, "exit 0").wait(46);
    assert_eq!(read_root_file(&target.join("keep")), b"keep");
    let output = root_python("import os,sys;print(sorted(os.listdir(sys.argv[1])))")
        .arg(target)
        .output()
        .unwrap();
    assert_result(&output, 0, b"['keep']\n");
}
