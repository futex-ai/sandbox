//! Exact file bytes, confinement, integrity, and controller/workload separation.

use std::{fs, os::unix::fs::MetadataExt, process::Command};

use serde_json::{Value, json};

use super::{
    fixture::{Attempt, Fixture, read_root_file, root_python},
    helper_sources::LOADER,
};

const FAIL_FINISHED_RECORD: &str = r#"
import errno
import os
import sys

fault = sys.argv.pop(1)
link = os.link

def fail_finished_record(source, target, **kwargs):
    if target == 'finished':
        if fault == 'io':
            raise OSError(errno.EIO, 'injected completion record failure')
        fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600,
                     dir_fd=kwargs['dst_dir_fd'])
        with os.fdopen(fd, 'wb') as record:
            record.write(b'conflicting record')
    return link(source, target, **kwargs)

os.link = fail_finished_record
"#;

#[test]
fn completion_record_failures_preserve_committed_and_missing_file_results() {
    let loader = format!("{FAIL_FINISHED_RECORD}\n{LOADER}");
    let mut statuses = Vec::new();
    for fault in ["io", "conflict"] {
        let fixture = Fixture::new();
        let write = fixture.attempt(Attempt::write_manifest(&fixture, "file", b"committed"));
        write.stage("chunk-0", b"committed");
        assert_eq!(write.run("assemble").status.code(), Some(0));
        let read = fixture.attempt(
            json!({"operation":"read","root":fixture.workspace,"path":"missing","offset":0,"max_bytes":16}),
        );
        let run = |attempt: &Attempt<'_>, action| {
            let output = root_python(&loader)
                .arg(fault)
                .args(attempt.loader_args(action))
                .output()
                .unwrap();
            assert!(output.stdout.is_empty(), "{fault} {action} stdout");
            assert!(output.stderr.is_empty(), "{fault} {action} stderr");
            output.status.code()
        };
        let write_status = run(&write, "write");
        assert_eq!(read_root_file(&fixture.destination("file")), b"committed");
        statuses.push((fault, write_status, run(&read, "read")));
    }
    assert_eq!(
        statuses,
        [("io", Some(0), Some(44)), ("conflict", Some(0), Some(44))]
    );
}

#[test]
fn atomic_replace_hands_owner_and_mode_to_an_isolated_workload() {
    let fixture = Fixture::new();
    let bytes = b"new\0binary\xffcontents";
    let attempt = fixture.attempt(Attempt::write_manifest(&fixture, "file", bytes));
    let initial = fixture.workload(&format!(
        "open({:?}, 'wb').write(b'old')",
        fixture.destination("file")
    ));
    assert_eq!(initial.status.code(), Some(0));
    assert!(
        Command::new("sudo")
            .args(["-n", "chmod", "640"])
            .arg(fixture.destination("file"))
            .status()
            .unwrap()
            .success()
    );
    attempt.stage("chunk-0", bytes);
    assert_eq!(attempt.run("assemble").status.code(), Some(0));
    assert_eq!(attempt.run("write").status.code(), Some(0));
    assert_eq!(
        fixture
            .workload(&format!(
                "import sys;sys.stdout.buffer.write(open({:?}, 'rb').read())",
                fixture.destination("file")
            ))
            .stdout,
        bytes
    );
    let metadata = fs::metadata(fixture.destination("file")).unwrap();
    assert_eq!(metadata.uid(), fixture.account.uid);
    assert_eq!(metadata.mode() & 0o777, 0o640);
    let probe = fixture.workload(&format!("import os\np={:?}\nopen(p+'/own', 'wb').write(b'allowed')\nfor p in [{:?}, {:?}]:\n try:\n  open(p+'/forged', 'wb').write(b'forged')\n except PermissionError:\n  continue\n raise SystemExit(7)", fixture.workspace, fixture.home, fixture.state));
    assert_eq!(probe.status.code(), Some(0));
    assert_eq!(read_root_file(&fixture.destination("own")), b"allowed");
    assert_eq!(attempt.run("clean").status.code(), Some(0));
    assert!(!attempt.state_path("payload").exists());
    assert_eq!(
        fs::read_dir(fixture.home.join(".sandbox-boat"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn confirmed_write_leaves_only_the_bundle_without_cleanup() {
    let fixture = Fixture::new();
    let contents = [vec![0x5a; 4 * 1024 * 1024], b"last-chunk".to_vec()].concat();
    let attempt = fixture.attempt(Attempt::write_manifest(&fixture, "file", &contents));
    let (first, last) = contents.split_at(contents.len() - b"last-chunk".len());
    attempt.stage("chunk-0", first);
    attempt.stage("chunk-1", last);

    assert_eq!(attempt.run("assemble").status.code(), Some(0));
    assert_eq!(attempt.run("write").status.code(), Some(0));
    assert!(read_root_file(&fixture.destination("file")) == contents);

    let upload = fixture.home.join(".sandbox-boat").join(&attempt.id);
    let mut staged = fs::read_dir(upload)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    staged.sort();
    assert_eq!(staged, ["bundle.json"]);
}

#[test]
fn descriptor_read_returns_selected_bytes_full_size_and_rejects_nonregular_paths() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(
        json!({"operation":"read","root":fixture.workspace,"path":"file","offset":3,"max_bytes":4}),
    );
    assert_eq!(
        fixture
            .workload(&format!(
                "open({:?},'wb').write(b'0123456789')",
                fixture.destination("file")
            ))
            .status
            .code(),
        Some(0)
    );
    let output = attempt.run("read");
    assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["total_size"], 10);
    assert_eq!(result["sizes"], json!([4]));
    assert_eq!(
        fs::read(
            fixture
                .home
                .join(".sandbox-boat")
                .join(&attempt.id)
                .join("chunk-0")
        )
        .unwrap(),
        b"3456"
    );
    assert_eq!(
        super::fixture::root_python("import os,sys;os.symlink('/etc/passwd',sys.argv[1])")
            .arg(fixture.destination("link"))
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    let linked = fixture.attempt(json!({"operation":"read","root":fixture.workspace,"path":"link","offset":0,"max_bytes":100}));
    assert_eq!(linked.run("read").status.code(), Some(46));
    assert_eq!(
        super::fixture::root_python("import os,sys;os.mkdir(sys.argv[1])")
            .arg(fixture.destination("directory"))
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    let directory = fixture.attempt(json!({"operation":"read","root":fixture.workspace,"path":"directory","offset":0,"max_bytes":100}));
    assert_eq!(directory.run("read").status.code(), Some(46));
    assert_eq!(
        super::fixture::root_python("import os,sys;os.symlink('/etc',sys.argv[1])")
            .arg(fixture.destination("parent"))
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    let parent = fixture.attempt(json!({"operation":"read","root":fixture.workspace,"path":"parent/passwd","offset":0,"max_bytes":100}));
    assert_eq!(parent.run("read").status.code(), Some(46));
}

#[test]
fn same_size_staging_tamper_cannot_reach_the_atomic_writer() {
    let fixture = Fixture::new();
    let attempt = fixture.attempt(Attempt::write_manifest(&fixture, "file", b"good"));
    attempt.stage("chunk-0", b"evil");
    assert_eq!(attempt.run("assemble").status.code(), Some(51));
    assert!(!fixture.destination("file").exists());
    assert_eq!(attempt.run("reconcile-resolved").status.code(), Some(0));
    assert_eq!(attempt.run("clean").status.code(), Some(0));
    let fences = Command::new("sudo")
        .args(["-n", "find"])
        .arg(fixture.state.join("fences"))
        .args(["-mindepth", "1", "-print"])
        .output()
        .unwrap();
    assert!(fences.status.success());
    assert_eq!(fences.stdout, b"");
}
