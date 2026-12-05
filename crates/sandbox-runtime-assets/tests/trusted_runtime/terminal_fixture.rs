//! Real-UID terminal attempts with an isolated login profile.

use std::{
    path::PathBuf,
    process::{Child, Command, ExitStatus, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    fixture::{Attempt, Fixture, digest, read_root_file, root_python},
    helper_sources::LOADER,
};

const LOGIN: &str = include_str!("terminal_login.py");
pub(super) const INPUT_FILE: &str = "terminal-input";
pub(super) const SUPERVISE: &str = "terminal-supervise";
pub(super) const PREFIX: &str = "test.terminal_v1-";
const WAIT: Duration = Duration::from_secs(10);

/// Separate storage and stable request IDs for one terminal.
pub(super) struct TerminalFixture {
    pub(super) fixture: Fixture,
    pub(super) storage: PathBuf,
    pub(super) terminal_id: String,
    operation_id: String,
}

impl TerminalFixture {
    pub(super) fn new() -> Self {
        let fixture = Fixture::new();
        Self {
            storage: PathBuf::from(fixture.layout().terminal_storage_path()),
            terminal_id: Uuid::new_v4().to_string(),
            operation_id: Uuid::new_v4().to_string(),
            fixture,
        }
    }

    pub(super) fn manifest(&self) -> Value {
        json!({
            "terminal_id": self.terminal_id,
            "operation_id": self.operation_id,
            "tag_prefix": PREFIX,
        })
    }

    pub(super) fn start_attempt(&self, limit: usize) -> Attempt<'_> {
        let mut manifest = self.manifest();
        manifest["log_limit"] = json!(limit);
        manifest["cwd"] = json!(self.fixture.workspace);
        self.fixture.attempt(manifest)
    }

    pub(super) fn restore_manifest(&self) -> Value {
        let mut manifest = self.manifest();
        manifest["drive_directory"] = json!(self.fixture.temporary.path().join("drive-data"));
        manifest["drive_mount"] = json!(self.fixture.temporary.path().join("drive-mount"));
        manifest
    }

    pub(super) fn init(&self) {
        assert_result(
            &self.fixture.attempt(self.manifest()).run("terminal-init"),
            0,
            b"",
        );
    }

    pub(super) fn identity(&self, manifest: Value) -> Output {
        self.fixture.attempt(manifest).run("terminal-identity")
    }

    pub(super) fn mutation(&self, identity: &Value) -> Value {
        let mut manifest = self.manifest();
        manifest["expected"] = json!({
            "boot_id":identity["boot_id"],
            "pid":identity["pid"],
            "start":identity["start"],
        });
        manifest
    }

    pub(super) fn input_attempt(&self, identity: &Value, bytes: &[u8]) -> Attempt<'_> {
        let mut manifest = self.mutation(identity);
        manifest["expected_size"] = json!(bytes.len());
        manifest["expected_digest"] = json!(digest(bytes));
        let attempt = self.fixture.attempt(manifest);
        attempt.stage(INPUT_FILE, bytes);
        attempt
    }

    pub(super) fn assert_input_removed(&self, attempt: &Attempt<'_>) {
        assert!(!attempt.staged_path(INPUT_FILE).exists());
    }

    pub(super) fn file(&self, suffix: &str) -> PathBuf {
        self.storage.join(format!("{}.{suffix}", self.terminal_id))
    }

    pub(super) fn record(&self) -> Value {
        serde_json::from_slice(&read_root_file(&self.file("identity.json"))).unwrap()
    }

    pub(super) fn capture_path(&self) -> PathBuf {
        self.file("capture.json")
    }

    pub(super) fn assert_capture_outcome(&self, record: &Value, state: &str) {
        let actual: Value = serde_json::from_slice(&read_root_file(&self.capture_path())).unwrap();
        assert_eq!(actual, capture_outcome(record, state));
    }

    pub(super) fn write_capture_outcome(&self, record: &Value, state: &str) {
        let result =
            root_python("import os,sys;os.umask(0o077);open(sys.argv[1], 'w').write(sys.argv[2])")
                .arg(self.capture_path())
                .arg(format!("{}\n", capture_outcome(record, state)))
                .output()
                .unwrap();
        assert_result(&result, 0, b"");
    }

    pub(super) fn assert_identity_state(&self, record: &Value, state: &str) {
        let mut expected = record.clone();
        expected["state"] = json!(state);
        let wire = format!("{expected}\n");
        assert_result(&self.identity(self.manifest()), 0, wire.as_bytes());
    }

    pub(super) fn wait_for_output(&self, expected: &[u8]) {
        let output = root_python(
            "import os,sys,time\nend=time.monotonic()+10\nwhile time.monotonic()<end:\n try:\n  if sys.argv[2].encode() in open(sys.argv[1],'rb').read(): sys.exit(0)\n except FileNotFoundError: pass\n time.sleep(.01)\nsys.exit(1)",
        )
        .arg(self.file("log"))
        .arg(std::str::from_utf8(expected).unwrap())
        .output()
        .unwrap();
        assert_result(&output, 0, b"");
    }

    pub(super) fn start(&self, attempt: &Attempt<'_>, profile: &str) -> TerminalProcess {
        self.start_with_loader(attempt, profile, LOADER)
    }

    pub(super) fn start_with_loader(
        &self,
        attempt: &Attempt<'_>,
        profile: &str,
        loader: &str,
    ) -> TerminalProcess {
        let profile_path = self.prepare_profile(attempt, profile);
        let child = namespace_python(LOGIN, false)
            .arg(profile_path)
            .arg(loader)
            .args(attempt.loader_args(SUPERVISE))
            .arg(format!("{PREFIX}{}", self.terminal_id))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        TerminalProcess(Some(child))
    }

    pub(super) fn prepare_profile(&self, attempt: &Attempt<'_>, profile: &str) -> PathBuf {
        let profile_path = self
            .fixture
            .temporary
            .path()
            .join(format!("profile-{}", attempt.id));
        let prepared = root_python(
            "import os,sys;open(sys.argv[1],'w').write(sys.argv[2]);os.chmod(sys.argv[1],0o644)",
        )
        .arg(&profile_path)
        .arg(profile)
        .output()
        .unwrap();
        assert_result(&prepared, 0, b"");
        profile_path
    }
}

fn capture_outcome(record: &Value, state: &str) -> Value {
    json!({
        "boot_id": record["boot_id"],
        "operation_id": record["operation_id"],
        "pid": record["pid"],
        "start": record["start"],
        "state": state,
        "tag": record["tag"],
    })
}

impl Attempt<'_> {
    pub(super) fn run_input(&self) -> Output {
        self.command("terminal-input")
            .arg("10000")
            .output()
            .unwrap()
    }
}

/// Root test command in a mount namespace, optionally with a private process table.
pub(super) fn namespace_python(code: &str, private_pids: bool) -> Command {
    let mut command = Command::new("sudo");
    command.args(["-n", "/usr/bin/unshare", "--mount"]);
    if private_pids {
        command.args(["--pid", "--fork", "--kill-child", "--mount-proc"]);
    }
    command.args([
        "/usr/bin/timeout",
        "--kill-after=3s",
        "20s",
        "/usr/bin/env",
        "-i",
        "/usr/bin/python3",
        "-I",
        "-S",
        "-c",
        code,
    ]);
    command
}

/// Exact helper completion excludes diagnostics and unexpected output.
pub(super) fn assert_result(output: &Output, code: i32, value: &[u8]) {
    assert_eq!(output.status.code(), Some(code), "{:?}", output.stderr);
    assert_eq!(output.stdout, value);
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
}

/// Waits for the process-exit event with a hang guard.
fn wait(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "terminal helper did not exit");
        thread::park_timeout(Duration::from_millis(10));
    }
}

/// Keeps the bounded test launcher alive until the helper exits.
pub(super) struct TerminalProcess(Option<Child>);

impl TerminalProcess {
    pub(super) fn wait(mut self, code: i32) {
        wait(self.0.as_mut().unwrap());
        assert_result(
            &self.0.take().unwrap().wait_with_output().unwrap(),
            code,
            b"",
        );
    }
}

impl Drop for TerminalProcess {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.wait();
        }
    }
}
