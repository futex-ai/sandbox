//! Run the isolated image loader against disposable runtime state.

use std::process::{Command, Output};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_boat::BoatSandboxBackend;

use super::{
    fixture::{Fixture, root_python},
    terminal_fixture::namespace_python,
};

const LOADER: &str = include_str!("../../src/trusted_runtime/helpers/image_loader.py");
const CLEAN_FIXTURE_STAGING: &str = "
def image_fixture_staging(controller_name, stage, state):
    controller = image_controller(controller_name)
    return image_remove_completed_staging(stage, state, controller.pw_uid)
";

/// Run an image fixture with a private process table and disposable mounts.
pub(super) fn run(fixture: &Fixture, script: &str, case: &str) -> Output {
    let source = format!("{}\n{script}", include_str!("image_fixture.py"));
    let driver = format!(
        "import base64;exec(base64.b64decode('{}'))",
        STANDARD.encode(source)
    );
    namespace_python(&driver, true)
        .args([
            STANDARD.encode(LOADER),
            STANDARD.encode(BoatSandboxBackend::IMAGE_HELPER_SOURCE),
        ])
        .arg(case)
        .args([&fixture.home, &fixture.workspace])
        .args([&fixture.controller, &fixture.account.name])
        .output()
        .unwrap()
}

/// Run the staging helper on the fixture's own native upload and state paths.
pub(super) fn clean_staging(fixture: &Fixture) -> Output {
    let helpers = BoatSandboxBackend::IMAGE_HELPER_SOURCE;
    let source = format!("{helpers}\n{CLEAN_FIXTURE_STAGING}");
    let stage = fixture.home.join(".sandbox-boat");
    let mut command: Command = root_python(LOADER);
    command
        .args([&STANDARD.encode(source), "image_fixture_staging"])
        .args([
            STANDARD.encode(&fixture.controller),
            STANDARD.encode(stage.to_str().unwrap()),
            STANDARD.encode(fixture.state.to_str().unwrap()),
        ])
        .output()
        .unwrap()
}
