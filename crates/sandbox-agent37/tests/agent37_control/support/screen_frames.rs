//! Screen helper output from staged process manifests.

use serde_json::{Value, json};

use super::runtime_frames::{Frame, PollStep};

const DEFAULT_HELPER: &str = "/usr/local/bin/sandbox-screen";
const SUPERVISOR: &str =
    include_str!("../../../src/trusted_runtime/helpers/screen_resize_supervisor.py");

/// Non-default screen helper used by the local template.
pub(crate) const SCREEN_HELPER: &str = "/opt/screen/custom'helper";
/// A capability reply with the shared viewport limits.
pub(crate) const CAPABILITIES: &[u8] = br#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#;
/// An exact acknowledgment for the test viewport.
pub(crate) const ACK: &[u8] = br#"{"version":1,"width":1280,"height":800}"#;

/// Supplies default screen output, with an optional discovery override.
pub(super) fn polls(
    argv: &[Value],
    capability_polls: Option<&[PollStep]>,
) -> Option<Vec<PollStep>> {
    let stdout = match argv.get(5..)? {
        [helper, action] if is_screen_helper(helper) => match action.as_str()? {
            "ensure" => Vec::new(),
            "capabilities" => {
                if let Some(polls) = capability_polls {
                    return Some(polls.to_vec());
                }
                CAPABILITIES.to_vec()
            }
            _ => return None,
        },
        [
            program,
            isolated,
            no_site,
            command,
            source,
            _,
            helper,
            action,
            width,
            height,
        ] if program == "/usr/bin/python3"
            && isolated == "-I"
            && no_site == "-S"
            && command == "-c"
            && source == SUPERVISOR
            && is_screen_helper(helper)
            && action == "resize" =>
        {
            let width = width.as_str()?.parse::<u32>().ok()?;
            let height = height.as_str()?.parse::<u32>().ok()?;
            serde_json::to_vec(&json!({"version":1, "width":width, "height":height})).unwrap()
        }
        _ => return None,
    };
    Some(screen_output(&stdout, &[], 0, true))
}

fn is_screen_helper(helper: &Value) -> bool {
    matches!(helper.as_str(), Some(DEFAULT_HELPER | SCREEN_HELPER))
}

/// Builds output polls with a terminal status and bounded frame sizes.
pub(crate) fn screen_output(
    stdout: &[u8],
    stderr: &[u8],
    exit_code: i32,
    exited: bool,
) -> Vec<PollStep> {
    let mut polls = vec![PollStep::running(vec![Frame::Start(123)])];
    polls.extend(
        stdout
            .chunks(16 * 1024)
            .map(|chunk| PollStep::running(vec![Frame::Stdout(chunk.to_vec())])),
    );
    polls.extend(
        stderr
            .chunks(16 * 1024)
            .map(|chunk| PollStep::running(vec![Frame::Stderr(chunk.to_vec())])),
    );
    polls.push(PollStep::running(vec![
        Frame::Exit(exit_code, exited),
        Frame::Success,
    ]));
    polls
}
