//! Terminal exec helpers with separate Linux controller and workload accounts.

use std::process::Command;

use crate::trusted_runtime::manifest::source_map;

const FIXTURE: &str = concat!(
    include_str!("terminal_transfer_actions.py"),
    include_str!("terminal_transfer_fixture.py"),
);
const ACCOUNTS: &str = include_str!("account.py");
const INPUT: &str = concat!(
    include_str!("../../src/runtime/helpers/terminal_stage.py"),
    include_str!("../../src/runtime/helpers/terminal_input_stage.py"),
);
const BOOTSTRAP: &str = include_str!("../../src/trusted_runtime/helpers/bootstrap.py");
const LOADER: &str = include_str!("../../src/trusted_runtime/helpers/loader.py");
const LOGIN: &str = include_str!("terminal_login.py");
const TOOLS: &str = concat!(
    include_str!("../../src/runtime/helpers/accounts.py"),
    include_str!("../../src/runtime/helpers/terminal_tools.py"),
);
const ACTION: &str = concat!(
    include_str!("../../src/runtime/helpers/terminal_stage.py"),
    include_str!("../../src/trusted_runtime/helpers/terminal_storage.py"),
    include_str!("../../src/runtime/helpers/terminal_input_bundle.py"),
    include_str!("../../src/runtime/helpers/terminal_action.py"),
);

fn probe(name: &str) {
    let sources = serde_json::to_string(&source_map()).unwrap();
    let output = Command::new("/usr/bin/sudo")
        .args([
            "-n",
            "/usr/bin/unshare",
            "--net",
            "--pid",
            "--fork",
            "--mount-proc",
            "/usr/bin/env",
            "-i",
            "LC_ALL=C.UTF-8",
            "TZ=UTC",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-c",
            FIXTURE,
            name,
            INPUT,
            ACCOUNTS,
            BOOTSTRAP,
            LOADER,
            LOGIN,
            TOOLS,
            ACTION,
            &sources,
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, format!("{name}\n").as_bytes());
    assert!(output.stderr.is_empty(), "{name}: {:?}", output.stderr);
}

#[test]
fn terminal_input_creates_one_private_key_per_attempt() {
    probe("input_key_creation");
}

#[test]
fn terminal_input_refuses_missing_and_symlinked_keys() {
    probe("input_key_required");
}

#[test]
fn terminal_stage_checks_offsets_digest_and_private_publication() {
    probe("input_staging");
}

#[test]
fn terminal_stage_enforces_the_total_limit_and_publishes_empty_input() {
    probe("input_limits");
}

#[test]
fn terminal_stage_refuses_to_replace_published_input() {
    probe("input_no_replacement");
}

#[test]
fn terminal_transfers_refuse_symlinked_directories_and_unsafe_mode() {
    probe("stage_paths");
}

#[test]
fn terminal_stage_delivers_binary_input_to_a_live_pinned_supervisor() {
    probe("input_delivery");
}

#[test]
fn terminal_tools_require_safe_executables() {
    probe("terminal_tools");
}

#[test]
fn terminal_collected_actions_return_busy_while_the_storage_is_locked() {
    probe("action_busy");
}

#[test]
fn terminal_collected_action_expires_the_loader_in_its_interpreter() {
    probe("action_expires");
}

#[test]
fn terminal_wrapped_identity_passes_through_the_pinned_record() {
    probe("action_identity");
}

#[test]
fn terminal_wrapped_input_refuses_tampered_staging_before_delivery() {
    probe("action_refuses_input");
}

#[test]
fn terminal_wrapped_input_keeps_the_pinned_expiry_result() {
    probe("action_input_expires");
}

#[test]
fn terminal_restore_clears_storage_and_preserves_a_drive_like_workspace() {
    probe("restore_preserves_workspace");
}

#[test]
fn terminal_tools_require_a_shell_that_runs_as_workload() {
    probe("terminal_shell_probe");
}
