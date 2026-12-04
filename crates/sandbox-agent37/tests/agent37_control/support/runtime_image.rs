//! Image helper replies for the local exec plane.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

use super::{
    runtime_files::FileFixture,
    runtime_frames::{Frame, PollStep},
    runtime_routes::Action,
    wire::shell_arguments,
};

const CAPTURE: &str = include_str!("../../../src/trusted_runtime/helpers/image_capture.py");
const LOADER: &str = include_str!("../../../src/trusted_runtime/helpers/image_loader.py");

pub(crate) const STEPS: [Action; 4] = [
    Action::ImageScrub,
    Action::ImageQuiesce,
    Action::ImageStaging,
    Action::ImageMeasure,
];

pub(super) fn action(source: &str, args: &[String]) -> Option<Action> {
    if source != LOADER {
        return None;
    }
    Some(match args[1].as_str() {
        "image_scrub_entry" => Action::ImageScrub,
        "image_quiesce_entry" => Action::ImageQuiesce,
        "image_staging_entry" => Action::ImageStaging,
        "image_measure_retained" => Action::ImageMeasure,
        _ => panic!("unexpected image entry"),
    })
}

pub(crate) fn acknowledgment(step: Action) -> &'static str {
    match step {
        Action::ImageScrub => "__SANDBOX_IMAGE_SCRUBBED__",
        Action::ImageQuiesce => "__SANDBOX_IMAGE_QUIESCED__",
        Action::ImageStaging => "__SANDBOX_IMAGE_STAGING_CLEANED__",
        Action::ImageMeasure => "__SANDBOX_IMAGE_SIZE__=4294967319",
        _ => panic!("unexpected image action"),
    }
}

pub(crate) fn arguments(command: &str) -> Option<(Action, Vec<String>)> {
    let (_, encoded) = command.split_once("'import base64;exec(base64.b64decode(\"")?;
    let (loader, suffix) = encoded.split_once("\"))'")?;
    let source = String::from_utf8(STANDARD.decode(loader).ok()?).ok()?;
    let args = shell_arguments(suffix);
    let step = action(&source, &args)?;
    Some((
        step,
        args[2..]
            .iter()
            .map(|argument| String::from_utf8(STANDARD.decode(argument).unwrap()).unwrap())
            .collect(),
    ))
}

pub(super) fn phase_polls(
    files: &FileFixture,
    instance: &str,
    manifest: &Value,
) -> Option<Vec<PollStep>> {
    let script = script(manifest)?.strip_prefix("set -eu\n").unwrap();
    let code = match script {
        "kill -TERM $$" => -15,
        _ => {
            if let Some(path) = script.strip_prefix("test -f ") {
                let (root, path) = path.rsplit_once('/').unwrap();
                i16::from(!files.contains(instance, root, path))
            } else {
                script
                    .strip_prefix("exit ")
                    .map_or(0, |code| code.parse().unwrap())
            }
        }
    };
    Some(vec![PollStep::running(vec![
        Frame::Start(123),
        Frame::Stderr(format!("{code}\n").into_bytes()),
        Frame::Exit(0, true),
        Frame::Success,
    ])])
}

pub(crate) fn script(manifest: &Value) -> Option<&str> {
    let argv = manifest["args"].as_array()?;
    let capture = argv.get(9)?.as_str()?;
    if capture != CAPTURE {
        return None;
    }
    assert_eq!(argv[5..9], ["/usr/bin/python3", "-I", "-S", "-c"]);
    assert_eq!(argv[10], "4096");
    assert_eq!(manifest["envs"], serde_json::json!({}));
    argv.get(11)?.as_str()
}
