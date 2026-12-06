//! Image cleanup against real users, mounts, and Linux process identities.

use super::{fixture::Fixture, image_fixture, terminal_fixture::assert_result};

const SCRIPT: &str = include_str!("image_process_fixture.py");

#[test]
fn image_scrub_kills_term_ignoring_helpers_unmounts_the_drive_and_cleans_temporary_files() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "scrub");
    assert_result(&result, 0, b"");
}

#[test]
fn image_scrub_fails_when_a_process_has_received_kill_but_has_not_exited() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "survivor");
    assert_result(&result, 0, b"");
}

#[test]
fn image_scrub_preserves_itself_when_its_name_is_configured() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "scrub-own-name");
    assert_result(&result, 0, b"");
}

#[test]
fn image_scrub_preserves_a_launcher_that_matches_the_configured_and_drive_names() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "scrub-parent-name");
    assert_result(&result, 0, b"");
}

#[test]
fn image_scrub_refuses_workload_credential_files_and_environment() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "credentials");
    assert_result(&result, 0, b"");
}

#[test]
fn image_scrub_accepts_empty_workload_credentials_and_ignores_other_accounts() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "empty-credential");
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_checks_credential_file_targets_through_symlinks() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "credential-links");
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_stops_the_workload_and_preserves_controller_and_root_processes() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "quiesce");
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_kills_a_term_target_after_it_restores_its_uid() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "quiesce-uid-change");
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_confirms_exit_in_a_workload_owned_user_namespace() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "quiesce-subordinate-namespace");
    assert_eq!(
        result.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_checks_credentials_after_workload_term() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "credential-on-term");
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_cleans_caches_after_workload_term() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "cache-on-term");
    assert_result(&result, 0, b"");
}

#[test]
fn image_quiesce_kills_a_workload_fork_chain() {
    let result = image_fixture::run(&Fixture::new(), SCRIPT, "fork-chain");
    assert_result(&result, 0, b"");
}
