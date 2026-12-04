//! Checks the real port-token helper with root privileges and private test directories.

use std::process::Command;

use sandbox_runtime_assets::trusted_runtime::image;

const HELPER: &str = include_str!("../src/trusted_runtime/helpers/port_tokens.py");
const FIXTURE: &str = include_str!("runtime_port_tokens/fixture.py");

fn check(scenario: &str) {
    let output = Command::new("/usr/bin/id").arg("-un").output().unwrap();
    assert!(output.status.success());
    let controller = std::str::from_utf8(&output.stdout).unwrap().trim();
    let command = image::root_command(HELPER, "port_token_entry", &[]);
    let output = Command::new("/usr/bin/sudo")
        .args([
            "-n",
            "/usr/bin/env",
            "-i",
            "/usr/bin/python3",
            "-I",
            "-S",
            "-c",
            FIXTURE,
            &command,
            controller,
            scenario,
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{scenario}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn root_port_tokens_claim_store_read_and_release() {
    check("lifecycle");
}

#[test]
fn root_port_tokens_active_foreign_lease_fences_writes() {
    check("active");
}

#[test]
fn root_port_tokens_expired_or_skewed_leases_can_be_reclaimed() {
    check("expired");
    check("clock-skew");
}

#[test]
fn root_port_tokens_current_claim_clears_only_the_callers_lease() {
    check("current");
}

#[test]
fn root_port_tokens_state_is_private_and_discards_a_stale_temporary() {
    check("layout");
}

#[test]
fn root_port_tokens_refuse_unsafe_paths() {
    for case in [
        "symlink-state",
        "symlink-ports",
        "loose-state",
        "loose-ports",
        "writable-parent",
        "foreign-parent",
        "noncanonical",
    ] {
        check(case);
    }
}

#[test]
fn root_port_tokens_refuse_unsafe_records_and_locks() {
    for case in [
        "foreign-record",
        "loose-record",
        "symlink-record",
        "fifo-record",
        "oversized-record",
        "foreign-lock",
        "loose-lock",
        "fifo-lock",
    ] {
        check(case);
    }
}

#[test]
fn root_port_tokens_malformed_records_count_as_missing() {
    check("malformed");
}

#[test]
fn root_port_tokens_refuse_invalid_manifests() {
    check("manifest");
}
