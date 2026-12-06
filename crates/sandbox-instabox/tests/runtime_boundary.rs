//! Real-account checks against disposable desktop and credential paths.

use std::process::Command;

const HELPER: &str = include_str!("../src/trusted_runtime/helpers/boundary.py");
const FIXTURE: &str = include_str!("runtime_boundary/fixture.py");

fn check(scenario: &str) {
    let output = Command::new("/usr/bin/id").arg("-un").output().unwrap();
    assert!(output.status.success());
    let controller = std::str::from_utf8(&output.stdout).unwrap().trim();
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
            HELPER,
            controller,
            scenario,
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn live_display_one_socket_refuses_desktop_without_stopping_it() {
    check("unix-socket");
    check("abstract-socket");
}

#[test]
fn loopback_and_wildcard_vnc_listeners_refuse_desktop_without_stopping_it() {
    for address in [
        "127.0.0.1",
        "127.0.0.2",
        "::1",
        "::ffff:127.0.0.2",
        "::ffff:127.0.0.1",
        "0.0.0.0",
        "::",
        "::ffff:0.0.0.0",
    ] {
        check(&format!("tcp-{address}"));
    }
}

#[test]
fn non_loopback_vnc_listener_allows_workload_boundary() {
    check("tcp-192.0.2.1");
}

#[test]
fn active_tigervnc_service_refuses_desktop_without_stopping_it() {
    check("unit");
}

#[test]
fn foreign_desktop_lock_files_are_preserved_and_refuse_work() {
    check("foreign-lock");
    check("foreign-socket");
}

#[test]
fn writable_profile_file_or_parent_refuses_even_through_a_symlink() {
    check("profile");
    check("profile-owner");
    check("profile-parent");
    check("profile-target");
}

#[test]
fn readable_port_agent_and_listable_or_searchable_secrets_refuse_work() {
    check("port-agent");
    check("list-secrets");
    check("enter-secrets");
}

#[test]
fn block_requires_private_home_and_confirmed_unit_masks() {
    check("home");
    check("mask");
}

#[test]
fn desktop_block_is_root_owned_exact_and_idempotent() {
    check("success");
}
