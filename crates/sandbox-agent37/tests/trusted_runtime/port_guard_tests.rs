//! Listener ownership checks with real users in a new Linux namespace.

use std::process::{Command, Output};

use sandbox_agent37::Agent37SandboxBackend;

use super::{
    helper_sources::LOADER,
    terminal_fixture::{PREFIX, SUPERVISE, TerminalFixture},
};

const FIXTURE: &str = include_str!("port_guard_fixture.py");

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
fn listener_guard_rejects_a_socket_that_opens_during_the_check() {
    probe("listener_opens");
}

#[test]
fn listener_guard_rejects_a_socket_that_changes_during_the_check() {
    probe("listener_changes");
}

#[test]
fn listener_guard_accepts_a_socket_closing_when_the_workload_account_exists() {
    probe("listener_closes");
}

#[test]
fn listener_guard_rejects_a_socket_closing_before_the_workload_account_exists() {
    probe("listener_closes_without_workload");
}

#[test]
fn port_guard_rejects_a_listener_that_opens_on_the_requested_port_during_the_check() {
    probe("requested_port_listener_opens");
}

#[test]
fn port_guard_rejects_a_listener_that_changes_on_the_requested_port_during_the_check() {
    probe("requested_port_listener_changes");
}

#[test]
fn port_guard_rejects_a_listener_that_closes_on_the_requested_port_during_the_check() {
    probe("requested_port_listener_closes");
}

#[test]
fn port_guard_accepts_a_root_terminal_supervisor_with_proven_socket_storage() {
    let terminal = TerminalFixture::new();
    let attempt = terminal.start_attempt(8192);
    let output = probe_command("terminal_supervisor")
        .arg(LOADER)
        .arg(&terminal.fixture.workspace)
        .arg(&terminal.fixture.account.name)
        .arg(terminal.file("sock"))
        .args(attempt.loader_args(SUPERVISE))
        .arg(format!("{PREFIX}{}", terminal.terminal_id))
        .output()
        .unwrap();
    assert_probe("terminal_supervisor", &output);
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
    let output = probe_command(name).output().unwrap();
    assert_probe(name, &output);
}

fn assert_probe(name: &str, output: &Output) {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, format!("{name}\n").as_bytes());
    assert!(output.stderr.is_empty());
}

fn probe_command(name: &str) -> Command {
    let mut command = Command::new("/usr/bin/sudo");
    command.args([
        "-n",
        "/usr/bin/unshare",
        "--net",
        "--pid",
        "--fork",
        "--kill-child",
        "--mount-proc",
        "/usr/bin/env",
        "-i",
        "/usr/bin/python3",
        "-I",
        "-S",
        "-c",
        FIXTURE,
        name,
        Agent37SandboxBackend::PORT_GUARD_SOURCE,
    ]);
    command
}
