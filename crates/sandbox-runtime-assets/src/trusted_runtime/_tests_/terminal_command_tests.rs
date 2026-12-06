//! Shell form and exact final argv for a detached terminal supervisor.

use super::{CommandError, terminal_launch, terminal_launch_detached};
use crate::trusted_runtime::layout::{LayoutParameters, RuntimeLayout};

fn layout() -> RuntimeLayout<'static> {
    RuntimeLayout::new(LayoutParameters {
        controller: "controller",
        controller_home: "/data/home",
        staging_root: "/data/home/stage",
        state_root: "/data/state",
        workspace: "/workspace",
        terminal_schema: "terminal-identity-v1",
        terminal_process_name: "test-terminal",
        write_temp_prefix: ".test-write-",
    })
    .unwrap()
}

#[test]
fn terminal_detached_launcher_redirects_stdio_without_changing_python_argv() {
    let layout = layout();
    let tag = "test.terminal_v1-canonical-id";
    let regular = terminal_launch(&layout, "attempt", "digest", tag).unwrap();
    let detached = terminal_launch_detached(&layout, "attempt", "digest", tag).unwrap();
    let python = regular.strip_prefix("/usr/bin/sudo -n ").unwrap();
    assert_eq!(
        detached,
        format!("/usr/bin/sudo -n /usr/bin/setsid -f {python} < /dev/null > /dev/null 2>&1"),
    );
    assert!(python.ends_with(&format!(
        " /data/home/stage /data/state controller attempt digest terminal-supervise {tag}",
    )));
}

#[test]
fn terminal_detached_launcher_refuses_empty_and_unsafe_tags() {
    for tag in ["", "unsafe;echo", "unsafe space"] {
        assert!(matches!(
            terminal_launch_detached(&layout(), "attempt", "digest", tag),
            Err(CommandError::InvalidTerminalTag)
        ));
    }
}
