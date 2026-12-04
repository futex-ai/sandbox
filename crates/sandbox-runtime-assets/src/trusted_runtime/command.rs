//! Isolated Python commands for the trusted attempt lifecycle.

use base64::{Engine, engine::general_purpose::STANDARD};
use thiserror::Error;

use super::layout::RuntimeLayout;

const BOOTSTRAP: &str = include_str!("helpers/bootstrap.py");
const LOADER: &str = include_str!("helpers/loader.py");
const ABANDON: &str = include_str!("helpers/abandon.py");
const SUDO_PREFIX: &str = "/usr/bin/sudo -n ";

/// A request that cannot form a trusted helper command.
#[derive(Debug, Error)]
pub enum CommandError {
    /// The terminal tag is empty or contains unsupported characters.
    #[error("[sandbox-runtime-assets/command] invalid terminal launch tag")]
    InvalidTerminalTag,
}

/// Allocates controller staging and root state for an attempt.
pub fn bootstrap(layout: &RuntimeLayout<'_>, workload: &str, attempt: &str) -> String {
    let layout = layout.parameters();
    python(
        BOOTSTRAP,
        &[
            layout.controller_home,
            layout.staging_root,
            layout.state_root,
            layout.workspace,
            layout.controller,
            workload,
            attempt,
        ],
    )
}

/// Allows a controller-owned ancestor while keeping root ownership of the state directory.
pub fn bootstrap_with_controller_ancestor(
    layout: &RuntimeLayout<'_>,
    workload: &str,
    attempt: &str,
) -> String {
    let mut command = bootstrap(layout, workload, attempt);
    push_argument(&mut command, "controller-ancestor");
    command
}

/// Loads the verified bundle and dispatches one trusted helper action.
pub fn loader(
    layout: &RuntimeLayout<'_>,
    attempt: &str,
    digest: &str,
    action: &str,
    argument: Option<&str>,
) -> String {
    let layout = layout.parameters();
    let mut command = python(
        LOADER,
        &[
            layout.staging_root,
            layout.state_root,
            layout.controller,
            attempt,
            digest,
            action,
        ],
    );
    if let Some(argument) = argument {
        push_argument(&mut command, argument);
    }
    command
}

/// Starts an isolated supervisor whose events remain available after the launcher exits.
pub fn detached_supervise(layout: &RuntimeLayout<'_>, attempt: &str, digest: &str) -> String {
    loader(layout, attempt, digest, "supervise", Some("detached"))
}

/// Assembles a manifest-verified file payload from base64 on stdin.
pub fn assemble_inline(layout: &RuntimeLayout<'_>, attempt: &str, digest: &str) -> String {
    loader(layout, attempt, digest, "assemble", Some("stdin"))
}

/// Puts the exact supervisor action and its tag in the final two argv positions.
pub fn terminal_launch(
    layout: &RuntimeLayout<'_>,
    attempt: &str,
    digest: &str,
    tag: &str,
) -> Result<String, CommandError> {
    if tag.is_empty()
        || !tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(CommandError::InvalidTerminalTag);
    }
    Ok(loader(
        layout,
        attempt,
        digest,
        "terminal-supervise",
        Some(tag),
    ))
}

/// Starts a terminal supervisor with null standard descriptors.
pub fn terminal_launch_detached(
    layout: &RuntimeLayout<'_>,
    attempt: &str,
    digest: &str,
    tag: &str,
) -> Result<String, CommandError> {
    let mut command = terminal_launch(layout, attempt, digest, tag)?;
    command.insert_str(SUDO_PREFIX.len(), "/usr/bin/setsid -f ");
    command.push_str(" < /dev/null > /dev/null 2>&1");
    Ok(command)
}

/// Removes staging and root state even if bundle upload did not complete.
pub fn abandon(layout: &RuntimeLayout<'_>, attempt: &str) -> String {
    let layout = layout.parameters();
    python(ABANDON, &[layout.staging_root, layout.state_root, attempt])
}

/// Returns the native path to a file in a controller staging attempt.
pub fn staged_path(layout: &RuntimeLayout<'_>, attempt: &str, name: &str) -> String {
    format!("{}/{attempt}/{name}", layout.parameters().staging_root)
}

fn python(source: &str, args: &[&str]) -> String {
    let encoded = STANDARD.encode(source);
    let mut command = format!(
        "{SUDO_PREFIX}/usr/bin/env -i /usr/bin/python3 -I -S -c 'import base64;exec(base64.b64decode(\"{encoded}\"))'"
    );
    for arg in args {
        push_argument(&mut command, arg);
    }
    command
}

pub(super) fn push_argument(command: &mut String, argument: &str) {
    command.push(' ');
    if !argument.is_empty()
        && argument
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/'))
    {
        command.push_str(argument);
    } else {
        command.push('\'');
        command.push_str(&argument.replace('\'', "'\\''"));
        command.push('\'');
    }
}

#[cfg(test)]
#[path = "_tests_/terminal_command_tests.rs"]
mod terminal_command_tests;
