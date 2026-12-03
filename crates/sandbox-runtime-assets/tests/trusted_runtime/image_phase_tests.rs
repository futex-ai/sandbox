//! Image shells use the production supervisor's workload identity and isolated startup.

use std::{
    fs,
    io::{BufRead, BufReader},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::fixture::Fixture;

const CAPTURE: &str = include_str!("../../src/trusted_runtime/helpers/image_capture.py");

#[test]
fn image_setup_and_verification_run_as_workload_without_startup_files() {
    let fixture = Fixture::new();
    let uid = fixture.account.uid;
    assert_ne!(uid, 0);
    let home = fixture.destination("workload-home");
    let startup = "printf unexpected > \"$HOME/startup-ran\"\nexit 0\n";
    let module = fixture.destination("subprocess.py");
    let plant = fixture.workload(&format!(
        "from pathlib import Path\nhome = Path({home:?})\nhome.mkdir()\n\
        for name in ('.profile', '.bash_profile', '.bashrc', 'shell-env'):\n    \
        (home / name).write_text({startup:?})\n\
        Path({module:?}).write_text(\"raise RuntimeError('workload module ran')\")"
    ));
    assert_eq!(plant.status.code(), Some(0), "{:?}", plant.stderr);
    let envs = json!({
        "HOME": home,
        "ENV": home.join("shell-env"),
        "BASH_ENV": home.join("shell-env"),
        "PYTHONPATH": fixture.workspace,
    });
    let setup = format!(
        "test \"$(id -u)\" -eq {uid}\ntest ! -e \"$HOME/startup-ran\"\nprintf setup > setup-ran"
    );
    assert_eq!(
        run_phase(&fixture, &setup, &envs),
        (Vec::new(), b"0\n".to_vec())
    );
    let verify = format!(
        "test \"$(id -u)\" -eq {uid}\ntest ! -e \"$HOME/startup-ran\"\n\
        test \"$(cat setup-ran)\" = setup\nprintf verified > verify-ran"
    );
    assert_eq!(
        run_phase(&fixture, &verify, &envs),
        (Vec::new(), b"0\n".to_vec())
    );
    assert_eq!(
        fs::read(fixture.destination("verify-ran")).unwrap(),
        b"verified"
    );
    assert!(!home.join("startup-ran").exists());
}

#[test]
fn image_capture_drains_both_streams_after_the_tail_is_full() {
    let fixture = Fixture::new();
    let envs = json!({});
    let small = r"printf 'a\377'; printf 'b\000c' >&2; exit 7";
    assert_eq!(
        run_phase(&fixture, small, &envs),
        (vec![0; 5], b"7\n".to_vec())
    );

    let large = "head -c 8192 /dev/zero\nprintf 'private-output' >&2\n\
        printf done > drained\nkill -TERM $$";
    assert_eq!(
        run_phase(&fixture, large, &envs),
        (vec![0; 4097], b"-15\n".to_vec())
    );
    assert_eq!(fs::read(fixture.destination("drained")).unwrap(), b"done");
}

fn run_phase(fixture: &Fixture, script: &str, envs: &Value) -> (Vec<u8>, Vec<u8>) {
    let attempt = fixture.attempt(json!({
        "operation": "process",
        "command": "/usr/bin/python3",
        "args": ["-I", "-S", "-c", CAPTURE, "4096", format!("set -eu\n{script}")],
        "cwd": null,
        "envs": envs,
        "timeout_ms": 10000,
    }));
    let mut child = attempt.supervise();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let hello: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(hello["kind"], "hello");
    assert_eq!(attempt.run("release").status.code(), Some(0));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut pid = None;
    let mut exit = None;
    loop {
        let frame: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        match frame["kind"].as_str().unwrap() {
            "started" => pid = frame["pid"].as_u64(),
            "stdout" => stdout.extend(STANDARD.decode(frame["data"].as_str().unwrap()).unwrap()),
            "stderr" => stderr.extend(STANDARD.decode(frame["data"].as_str().unwrap()).unwrap()),
            "exited" => {
                exit = frame["exit_code"].as_i64().zip(frame["exited"].as_bool());
            }
            "success" => break,
            _ => panic!("unexpected helper frame"),
        }
    }
    assert!(pid.is_some_and(|pid| pid > 0));
    assert_eq!(exit, Some((0, true)));
    assert_eq!(attempt.run("ack").status.code(), Some(0));
    assert_eq!(child.wait().unwrap().code(), Some(0));
    (stdout, stderr)
}
