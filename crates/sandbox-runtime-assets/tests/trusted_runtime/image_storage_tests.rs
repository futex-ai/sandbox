//! Image cache, staging, and measurement with real files and users.

use std::{
    fs,
    io::{BufRead, BufReader, Lines},
    path::Path,
};

use serde_json::{Value, json};

use super::{
    fixture::{Attempt, Fixture, read_root_file, root_python},
    image_fixture,
    terminal_fixture::assert_result,
};

const SCRIPT: &str = include_str!("image_storage_fixture.py");

#[test]
fn image_cache_cleanup_unlinks_child_symlinks_and_refuses_a_symlink_parent() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "cache");
    assert_result(&result, 0, b"");
}

#[test]
fn image_loader_refuses_standalone_cache_cleanup() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "cache-entry-refused");
    assert_result(&result, 0, b"");
}

#[test]
fn image_size_observes_apparent_bytes_and_rejects_a_partial_traversal_total() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "size");
    assert_result(&result, 0, b"");
}

#[test]
fn image_staging_cleanup_removes_completed_attempts_and_preserves_active_state_and_fences() {
    let fixture = Fixture::new();
    let completed = fixture.attempt(process_manifest());
    complete(&completed);
    assert_eq!(
        read_root_file(&completed.state_path("finished")),
        completed.id.as_bytes()
    );
    let active = fixture.attempt(process_manifest());
    let mut active_supervisor = active.supervise();
    let mut frames = BufReader::new(active_supervisor.stdout.take().unwrap()).lines();
    assert_eq!(next_frame(&mut frames)["kind"], "hello");

    let incomplete = fixture.attempt(process_manifest());
    publish_marker(&incomplete, "finished", "");
    let fenced = fixture.attempt(Attempt::write_manifest(
        &fixture,
        "not-created",
        b"unwritten",
    ));
    assert_result(&fenced.run("reconcile"), 0, b"");
    let fence = fixture.state.join("fences").join(&fenced.id);
    let staging = fixture.home.join(".sandbox-boat");
    assert!(staging.join(&completed.id).join("bundle.json").is_file());

    let result = image_fixture::clean_staging(&fixture);
    assert_result(&result, 0, b"__SANDBOX_IMAGE_STAGING_CLEANED__");

    assert!(!staging.join(&completed.id).exists());
    assert!(staging.join(&active.id).join("bundle.json").is_file());
    assert!(staging.join(&incomplete.id).join("bundle.json").is_file());
    assert_eq!(read_root_file(&incomplete.state_path("finished")), b"");
    assert!(staging.join(&fenced.id).join("bundle.json").is_file());
    assert_eq!(
        read_root_file(&active.state_path("claimed")),
        active.id.as_bytes()
    );
    assert_eq!(
        read_root_file(&fenced.state_path("finished")),
        fenced.id.as_bytes()
    );
    let result = root_python(
        "import os,sys\nassert not os.path.lexists(sys.argv[1])\nprint(os.readlink(sys.argv[2]),end='')",
    )
    .arg(fixture.state.join(&completed.id))
    .arg(&fence)
    .output()
    .unwrap();
    assert_result(&result, 0, b"revoked");
    assert!(active_supervisor.try_wait().unwrap().is_none());
}

#[test]
fn image_staging_keeps_its_completion_decision_with_atomic_write_leftovers() {
    const LEFTOVER: &str = ".write_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let fixture = Fixture::new();
    let completed = fixture.attempt(process_manifest());
    complete(&completed);
    let active = fixture.attempt(process_manifest());
    let staging = fixture.home.join(".sandbox-boat");
    for attempt in [&completed, &active] {
        write_fixture_file(&attempt.state_path(LEFTOVER), &attempt.id);
        write_fixture_file(&staging.join(&attempt.id).join(LEFTOVER), "partial");
    }

    let result = image_fixture::clean_staging(&fixture);
    assert_result(&result, 0, b"__SANDBOX_IMAGE_STAGING_CLEANED__");

    assert!(!staging.join(&completed.id).exists());
    let result = root_python("import os,sys; assert not os.path.lexists(sys.argv[1])")
        .arg(fixture.state.join(&completed.id))
        .output()
        .unwrap();
    assert_result(&result, 0, b"");
    assert_eq!(
        read_root_file(&active.state_path(LEFTOVER)),
        active.id.as_bytes()
    );
    assert_eq!(
        read_root_file(&staging.join(&active.id).join(LEFTOVER)),
        b"partial"
    );
    assert!(staging.join(&active.id).join("bundle.json").is_file());
}

#[test]
fn image_staging_cleanup_removes_completed_file_reads_without_clean() {
    let fixture = Fixture::new();
    let prepared = fixture.workload(&format!(
        "open({:?}, 'wb').write(b'file contents')",
        fixture.destination("exported")
    ));
    assert_result(&prepared, 0, b"");
    let read_manifest = |path: &str| json!({"operation":"read","root":fixture.workspace,"path":path,"offset":0,"max_bytes":100});
    let exported = fixture.attempt(read_manifest("exported"));
    let output = exported.run("read");
    assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
    assert_eq!(
        fs::read(fixture.staging_root.join(&exported.id).join("chunk-0")).unwrap(),
        b"file contents"
    );
    let missing = fixture.attempt(read_manifest("missing"));
    assert_result(&missing.run("read"), 44, b"");
    assert!(
        fixture
            .staging_root
            .join(&missing.id)
            .join("bundle.json")
            .is_file()
    );

    let cleaned = image_fixture::clean_staging(&fixture);
    assert_result(&cleaned, 0, b"__SANDBOX_IMAGE_STAGING_CLEANED__");
    assert_attempt_removed(&exported);
    assert_attempt_removed(&missing);
}

#[test]
fn image_staging_cleanup_removes_completed_file_write_without_clean() {
    let fixture = Fixture::new();
    let bytes = b"confirmed write";
    let attempt = fixture.attempt(Attempt::write_manifest(&fixture, "file", bytes));
    attempt.stage("chunk-0", bytes);
    assert_result(&attempt.run("assemble"), 0, b"");
    let cleaned = image_fixture::clean_staging(&fixture);
    assert_result(&cleaned, 0, b"__SANDBOX_IMAGE_STAGING_CLEANED__");
    assert_result(&attempt.run("write"), 0, b"");
    assert!(
        fixture
            .staging_root
            .join(&attempt.id)
            .join("bundle.json")
            .is_file()
    );

    let cleaned = image_fixture::clean_staging(&fixture);
    assert_result(&cleaned, 0, b"__SANDBOX_IMAGE_STAGING_CLEANED__");
    assert_attempt_removed(&attempt);
    assert_eq!(read_root_file(&fixture.destination("file")), bytes);
}

fn assert_attempt_removed(attempt: &Attempt<'_>) {
    assert!(
        !attempt
            .fixture
            .staging_root
            .join(&attempt.id)
            .try_exists()
            .unwrap(),
        "completed attempt remains in controller staging"
    );
    let result = root_python("import os,sys; assert not os.path.lexists(sys.argv[1])")
        .arg(attempt.fixture.state.join(&attempt.id))
        .output()
        .unwrap();
    assert_result(&result, 0, b"");
}

fn process_manifest() -> Value {
    json!({"operation": "process", "command": "/bin/true", "args": [],
        "cwd": null, "envs": {}, "timeout_ms": 10000})
}

fn complete(attempt: &Attempt<'_>) {
    let mut child = attempt.supervise();
    let mut frames = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(next_frame(&mut frames)["kind"], "hello");
    assert_result(&attempt.run("release"), 0, b"");
    assert_eq!(next_frame(&mut frames)["kind"], "started");
    let exit = next_frame(&mut frames);
    assert_eq!(exit["kind"], "exited");
    assert_eq!(exit["exit_code"], 0);
    assert_eq!(exit["exited"], true);
    assert_eq!(next_frame(&mut frames)["kind"], "success");
    assert_result(&attempt.run("ack"), 0, b"");
    assert_eq!(child.wait().unwrap().code(), Some(0));
}

fn publish_marker(attempt: &Attempt<'_>, name: &str, value: &str) {
    write_fixture_file(&attempt.state_path(name), value);
}

fn write_fixture_file(path: &Path, value: &str) {
    let result = root_python(
        "import os,sys\n\
         path,value=sys.argv[1:]\n\
         fd=os.open(path,os.O_WRONLY|os.O_EXCL|os.O_CREAT,0o600)\n\
         with os.fdopen(fd,'wb') as stream: stream.write(value.encode('ascii'))",
    )
    .arg(path)
    .arg(value)
    .output()
    .unwrap();
    assert_result(&result, 0, b"");
}

fn next_frame(lines: &mut Lines<impl BufRead>) -> Value {
    serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
}
