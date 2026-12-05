//! Real-account checks for the InstaBox image helper's scoped disk operations.

use std::process::Command;

use sandbox_instabox::InstaboxSandboxBackend;
use sandbox_runtime_assets::trusted_runtime::image;

const FIXTURE: &str = include_str!("runtime_image/fixture.py");

fn check(scenario: &str) {
    let login = Command::new("/usr/bin/id").arg("-un").output().unwrap();
    assert!(login.status.success());
    let controller = std::str::from_utf8(&login.stdout).unwrap().trim();
    let command = image::root_command(
        InstaboxSandboxBackend::image_helper_source(),
        image::MEASURE,
        &[],
    );
    let result = Command::new("/usr/bin/sudo")
        .args([
            "-n",
            "/usr/bin/env",
            "-i",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-c",
        ])
        .args([FIXTURE, &command, controller, scenario])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{scenario}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn image_port_token_cleanup_removes_the_store_and_its_records() {
    check("store-records");
}

#[test]
fn image_port_token_cleanup_unlinks_a_store_symlink_without_touching_its_target() {
    check("store-symlink");
}

#[test]
fn image_port_token_cleanup_refuses_a_state_root_with_group_bits() {
    check("store-mode");
}

#[test]
fn image_port_token_cleanup_accepts_absent_state_and_store() {
    check("store-absent");
}

#[test]
fn image_port_agent_check_refuses_workload_read_access_or_ownership() {
    check("agent-readable");
    check("agent-owned");
}

#[test]
fn image_port_agent_check_accepts_a_private_or_missing_credential() {
    check("agent-private");
    check("agent-absent");
}

#[test]
fn image_port_agent_check_refuses_workload_ownership_under_a_private_parent() {
    check("agent-hidden-owned");
}

#[test]
fn image_port_agent_check_accepts_root_ownership_under_a_private_parent() {
    check("agent-hidden-private");
}

#[test]
fn image_swap_scrub_zeroes_every_byte_including_a_swap_header() {
    check("swap-header");
}

#[test]
fn image_swap_scrub_advances_by_the_actual_number_of_bytes_written() {
    check("swap-short-write");
}

#[test]
fn image_swap_scrub_deactivates_an_escaped_active_path_before_overwriting() {
    check("swap-active");
}

#[test]
fn image_swap_scrub_leaves_bytes_untouched_after_a_failed_or_unconfirmed_swapoff() {
    check("swapoff-failed");
    check("swapoff-unconfirmed");
}

#[test]
fn image_swap_scrub_refuses_symlinks_and_hard_links_without_touching_the_target() {
    check("swap-symlink");
    check("swap-hard-link");
}

#[test]
fn image_swap_scrub_accepts_a_missing_file_only_when_inactive() {
    check("swap-missing");
    check("swap-missing-active");
}
