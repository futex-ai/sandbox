//! Listener ownership checks with real users in a new Linux namespace.

use std::process::Command;

const FIXTURE: &str = include_str!("port_guard_fixture.py");
const GUARD: &str = concat!(
    include_str!("../../src/runtime/helpers/accounts.py"),
    include_str!("../../src/runtime/helpers/listeners.py"),
    include_str!("../../src/runtime/helpers/port_guard.py")
);

#[test]
fn port_guard_accepts_empty_and_workload_owned_tcp_ports() {
    probe("workload_ports");
}

#[test]
fn port_guard_refuses_root_ipv4_and_ipv6_tcp_ports() {
    probe("foreign_ports");
}

#[test]
fn port_guard_refuses_foreign_listeners_on_other_ports() {
    probe("other_ports");
}

#[test]
fn port_guard_refuses_foreign_listeners_without_a_workload_account() {
    probe("missing_workload");
}

#[test]
fn port_guard_rejects_malformed_decimal_ports() {
    probe("malformed_port");
}

#[test]
fn port_guard_requires_root_and_a_distinct_workload_uid() {
    probe("unsafe_identity");
}

fn probe(name: &str) {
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
            "/usr/bin/python3",
            "-I",
            "-S",
            "-c",
            FIXTURE,
            name,
            GUARD,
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
