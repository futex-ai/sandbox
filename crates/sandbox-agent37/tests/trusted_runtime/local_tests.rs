//! Real-UID tests for the Agent37 transport and bootstrap helpers.

use std::process::Command;

use sandbox_agent37::Agent37SandboxBackend;
use sandbox_runtime_assets::{REGULAR_FILE_CLEANUP, REGULAR_FILE_WRITE};

const FIXTURE: &str = concat!(
    include_str!("file_transport_fixture.py"),
    include_str!("resize_fixture.py"),
    include_str!("runtime_fixture.py")
);
const ACCOUNTS: &str = include_str!("../../src/runtime/helpers/accounts.py");
const CONTROLLER: &str = include_str!("../../src/runtime/helpers/controller.py");
const LISTENERS: &str = include_str!("../../src/runtime/helpers/listeners.py");
const WATCHDOG: &str = include_str!("../../src/runtime/helpers/watchdog.py");
const CHUNK: &str = include_str!("../../src/runtime/helpers/chunk.py");
const SPOOL: &str = include_str!("../../src/runtime/helpers/spool.py");
const SUPERVISOR: &str = include_str!("../../src/runtime/helpers/supervisor.py");
const READER: &str = include_str!("../../src/runtime/helpers/reader.py");
const PINNED_BOOTSTRAP: &str = include_str!("../../src/trusted_runtime/helpers/bootstrap.py");
const PINNED_LOADER: &str = include_str!("../../src/trusted_runtime/helpers/loader.py");
const PINNED_ABANDON: &str = include_str!("../../src/trusted_runtime/helpers/abandon.py");
const PINNED_COMMON: &str = include_str!("../../src/trusted_runtime/helpers/common.py");
const PINNED_PROCESS: &str = include_str!("../../src/trusted_runtime/helpers/process.py");
const PINNED_FILES: &str = include_str!("../../src/trusted_runtime/helpers/files.py");
const WORKLOAD_EXEC: &str = include_str!("../../src/runtime/helpers/workload_exec.py");
const RESIZE_SUPERVISOR: &str =
    include_str!("../../src/trusted_runtime/helpers/screen_resize_supervisor.py");
const FILE_ACTION: &str = include_str!("../../src/runtime/helpers/file_action.py");

fn probe(name: &str) {
    let controller = Command::new("/usr/bin/id").arg("-un").output().unwrap();
    let controller = std::str::from_utf8(&controller.stdout).unwrap().trim();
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
            "AGENT37_MANAGED_TOKEN=disabled",
            "AGENT37_STARTER_TOKEN=disabled",
            "OPENCLAW_STARTER_TOKEN=disabled",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-c",
            FIXTURE,
            name,
            controller,
            ACCOUNTS,
            CONTROLLER,
            Agent37SandboxBackend::BOOTSTRAP_PREFLIGHT_SOURCE,
            LISTENERS,
            WATCHDOG,
            Agent37SandboxBackend::BOOTSTRAP_CHECKS_SOURCE,
            CHUNK,
            SPOOL,
            SUPERVISOR,
            READER,
            WORKLOAD_EXEC,
            PINNED_BOOTSTRAP,
            PINNED_LOADER,
            PINNED_ABANDON,
            PINNED_COMMON,
            PINNED_PROCESS,
            PINNED_FILES,
            FILE_ACTION,
            REGULAR_FILE_WRITE,
            REGULAR_FILE_CLEANUP,
            Agent37SandboxBackend::RESIZE_PROCESS_SOURCE,
            RESIZE_SUPERVISOR,
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), name);
}

#[test]
fn chunk_helper_enforces_offsets_digest_and_private_publication() {
    probe("chunks");
}

#[test]
fn listener_guard_refuses_foreign_socket_aliases_and_accepts_workload_listeners() {
    probe("listeners");
}

#[test]
fn listener_guard_accepts_only_the_root_agent37_init_socket_and_ssh_server() {
    probe("platform_listeners");
}

#[test]
fn preflight_reads_the_entrypoint_environment_behind_the_vm_init() {
    probe("vm_first_process");
}

#[test]
fn listener_guard_rejects_ambiguous_unix_listener_rows() {
    probe("unix_listener_table");
}

#[test]
fn watchdog_kills_workload_across_process_groups_and_after_deadline() {
    probe("watchdog");
}

#[test]
fn long_poll_reader_keeps_exact_offsets_across_ring_wrap_and_proves_exit() {
    probe("poll");
}

#[test]
fn bootstrap_checks_real_default_uid_token_override_and_mount_ownership() {
    probe("bootstrap");
}

#[test]
fn workload_changes_directory_only_with_its_own_access() {
    probe("cwd");
}

#[test]
fn detached_wrapper_runs_the_pinned_supervisor_and_waits_for_normal_eof() {
    probe("pipeline");
}

#[test]
fn resize_release_after_the_sandbox_cutoff_never_starts_the_workload() {
    probe("late_resize_release");
}

#[test]
fn resize_supervisor_outlives_the_runner_and_kills_its_helper_at_its_own_deadline() {
    probe("resize_runner_timeout");
}

#[test]
fn file_chunks_keep_controller_staging_private_and_enforce_piece_bounds() {
    probe("file_chunks");
}

#[test]
fn file_action_checks_fences_and_preserves_workload_owner_and_mode() {
    probe("file_settlement");
}

#[test]
fn file_action_does_not_acknowledge_a_signaled_loader() {
    probe("file_signal");
}
