//! Disposable real-UID fixtures for isolated trusted entry points.

use std::{
    fs,
    ops::{Deref, DerefMut},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

use sandbox_runtime_assets::trusted_runtime::{
    command,
    layout::{LayoutParameters, RuntimeLayout},
    manifest::{Bundle, Manifest},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::account::{self, Account, BOOTSTRAP};
use super::helper_sources::LOADER;

pub struct Fixture {
    pub temporary: TempDir,
    pub home: PathBuf,
    pub staging_root: PathBuf,
    pub state: PathBuf,
    pub workspace: PathBuf,
    pub controller: String,
    pub account: Account,
}

pub struct Attempt<'a> {
    pub fixture: &'a Fixture,
    pub id: String,
    pub digest: String,
}

impl Fixture {
    pub fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        fs::set_permissions(temporary.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let home = temporary.path().join("controller");
        let staging_root = home.join(".test-stage");
        let state = temporary.path().join("state");
        let workspace = temporary.path().join("workspace");
        fs::create_dir(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o700)).unwrap();
        let controller = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout)
            .unwrap()
            .trim()
            .to_owned();
        assert!(
            Command::new("sudo")
                .args(["-n", "chown", "root:root"])
                .arg(temporary.path())
                .status()
                .unwrap()
                .success()
        );
        let account = account::select(&home, &staging_root, &state, &workspace, &controller);
        Self {
            temporary,
            home,
            staging_root,
            state,
            workspace,
            controller,
            account,
        }
    }
    pub(super) fn layout(&self) -> RuntimeLayout<'_> {
        RuntimeLayout::new(LayoutParameters {
            controller: &self.controller,
            controller_home: self.home.to_str().unwrap(),
            staging_root: self.staging_root.to_str().unwrap(),
            state_root: self.state.to_str().unwrap(),
            workspace: self.workspace.to_str().unwrap(),
            terminal_schema: "test-terminal-identity-v1",
            terminal_process_name: "test-terminal",
            write_temp_prefix: ".test-write-",
        })
        .unwrap()
    }

    pub fn attempt(&self, manifest: Value) -> Attempt<'_> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let output = root_python(BOOTSTRAP)
            .args([
                self.home.to_str().unwrap(),
                self.staging_root.to_str().unwrap(),
                self.state.to_str().unwrap(),
                self.workspace.to_str().unwrap(),
                &self.controller,
                &self.account.name,
                &id,
            ])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "bootstrap: {:?}",
            output.stderr
        );
        let mut bundle = serde_json::to_value(Bundle::new(
            &self.layout(),
            id.clone(),
            self.account.name.clone(),
            Manifest::TerminalInit,
        ))
        .unwrap();
        bundle["manifest"] = manifest;
        let bundle = serde_json::to_vec(&bundle).unwrap();
        let digest = digest(&bundle);
        let attempt = Attempt {
            fixture: self,
            id,
            digest,
        };
        attempt.stage("bundle.json", &bundle);
        attempt
    }
    pub fn workload(&self, code: &str) -> Output {
        Command::new("sudo")
            .args([
                "-n",
                "-u",
                &self.account.name,
                "/usr/bin/env",
                "-i",
                "/usr/bin/python3",
                "-I",
                "-S",
                "-c",
                code,
            ])
            .output()
            .unwrap()
    }
    pub fn destination(&self, name: &str) -> PathBuf {
        self.workspace.join(name)
    }
}

impl Attempt<'_> {
    /// Returns the staged file path or the attempt directory for an empty name.
    pub(super) fn staged_path(&self, name: &str) -> PathBuf {
        let path = command::staged_path(&self.fixture.layout(), &self.id, name);
        PathBuf::from(path.trim_end_matches('/'))
    }

    pub fn stage(&self, name: &str, bytes: &[u8]) {
        fs::write(self.staged_path(name), bytes).unwrap();
    }
    pub fn command(&self, action: &str) -> Command {
        let mut command = root_python(LOADER);
        command.args(self.loader_args(action));
        command
    }
    pub(super) fn loader_args<'a>(&'a self, action: &'a str) -> [&'a str; 6] {
        [
            self.fixture.staging_root.to_str().unwrap(),
            self.fixture.state.to_str().unwrap(),
            &self.fixture.controller,
            &self.id,
            &self.digest,
            action,
        ]
    }
    pub fn run(&self, action: &str) -> Output {
        self.command(action).output().unwrap()
    }
    pub fn write_manifest(fixture: &Fixture, path: &str, bytes: &[u8]) -> Value {
        json!({"operation":"write","root":fixture.workspace,"path":path,
            "expected_size":bytes.len(),"expected_digest":digest(bytes),"retain_fence":true})
    }
    pub fn state_path(&self, name: &str) -> PathBuf {
        self.fixture.state.join(&self.id).join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert!(
            Command::new("sudo")
                .args(["-n", "rm", "-rf", "--"])
                .arg(self.temporary.path())
                .status()
                .unwrap()
                .success()
        );
    }
}

pub fn root_python(source: &str) -> Command {
    let mut command = Command::new("sudo");
    command.args([
        "-n",
        "/usr/bin/env",
        "-i",
        "/usr/bin/python3",
        "-I",
        "-S",
        "-c",
        source,
    ]);
    command
}

pub fn read_root_file(path: &Path) -> Vec<u8> {
    let output = root_python("import sys;sys.stdout.buffer.write(open(sys.argv[1], 'rb').read())")
        .arg(path)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "root read: {:?}",
        output.stderr
    );
    output.stdout
}

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub struct Supervisor<'a, 'b> {
    attempt: &'a Attempt<'b>,
    child: Child,
}

impl<'a, 'b> Attempt<'b> {
    pub fn supervise(&'a self) -> Supervisor<'a, 'b> {
        Supervisor {
            attempt: self,
            child: self
                .command("supervise")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        }
    }
}
impl Deref for Supervisor<'_, '_> {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}
impl DerefMut for Supervisor<'_, '_> {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}
impl Drop for Supervisor<'_, '_> {
    fn drop(&mut self) {
        let _ = self.attempt.run("terminate");
        let _ = self.attempt.run("ack");
        let _ = self.child.wait();
    }
}
