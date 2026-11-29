//! Image startup, cache, staging, and measurement with real files and users.

use std::{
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
fn image_token_cleanup_refuses_a_startup_symlink_and_preserves_the_target() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-symlink");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_edits_token_words_and_preserves_owner_and_mode() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-rewrite");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_refuses_residual_token_text_without_rewriting_startup_files() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-residue");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_uses_logical_lines_in_here_documents() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-continued-heredoc");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_treats_carriage_return_as_part_of_a_here_document_line() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-cr-heredoc");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_preserves_ansi_c_quotes_and_stops_at_them_in_profile() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-ansi-quote");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_removes_a_token_word_with_an_embedded_carriage_return() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-cr-value");
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_checks_both_startup_files_before_replacing_either() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "token-preflight");
    assert_result(&result, 0, b"");
}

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
    publish_marker(&fenced, "finished", &fenced.id);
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
