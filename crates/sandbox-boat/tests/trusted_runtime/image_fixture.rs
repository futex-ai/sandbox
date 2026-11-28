//! Run the isolated image loader against disposable runtime state.

use std::process::{Command, Output};

use base64::{Engine, engine::general_purpose::STANDARD};

use super::{
    fixture::{Fixture, root_python},
    terminal_fixture::namespace_python,
};

macro_rules! image_sources {
    ($($name:literal),+ $(,)?) => {
        concat!($(include_str!(concat!("../../src/trusted_runtime/helpers/image_", $name, ".py")), "\n"),+)
    };
}

const LOADER: &str = image_sources!("loader");
const HELPERS: &str = image_sources!(
    "accounts",
    "paths",
    "processes",
    "scrub",
    "cache_cleanup",
    "token",
    "staging",
    "measure",
);
const CLEAN_FIXTURE_STAGING: &str = "
def image_fixture_staging(controller_name, stage, state):
    controller = image_controller(controller_name)
    return image_remove_completed_staging(stage, state, controller.pw_uid)
";

/// Run an image fixture with a private process table and disposable mounts.
pub(super) fn run(fixture: &Fixture, script: &str, case: &str) -> Output {
    let driver = format!("{}\n{script}", include_str!("image_fixture.py"));
    namespace_python(&driver, true)
        .args([LOADER, HELPERS, case])
        .args([&fixture.home, &fixture.workspace])
        .args([&fixture.controller, &fixture.account.name])
        .output()
        .unwrap()
}

/// Run the staging helper on the fixture's own native upload and state paths.
pub(super) fn clean_staging(fixture: &Fixture) -> Output {
    let source = format!("{HELPERS}\n{CLEAN_FIXTURE_STAGING}");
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
