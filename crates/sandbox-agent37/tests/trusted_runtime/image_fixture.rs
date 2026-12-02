//! Run the isolated image loader against disposable runtime state.

use std::process::{Command, Output};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_runtime_assets::trusted_runtime::image;

use super::{
    fixture::{Fixture, root_python},
    terminal_fixture::namespace_python,
};

const LOADER: &str = include_str!("../../src/trusted_runtime/helpers/image_loader.py");
/// Run an image fixture with a private process table and disposable mounts.
pub(super) fn run(fixture: &Fixture, script: &str, case: &str) -> Output {
    run_with_helpers(fixture, script, case, &image::helper_source(""))
}

/// Run the same fixture with an adapter's composed image source.
pub(super) fn run_with_helpers(
    fixture: &Fixture,
    script: &str,
    case: &str,
    helpers: &str,
) -> Output {
    let source = format!("{}\n{script}", include_str!("image_fixture.py"));
    let driver = format!(
        "import base64;exec(base64.b64decode('{}'))",
        STANDARD.encode(source)
    );
    namespace_python(&driver, true)
        .args([STANDARD.encode(LOADER), STANDARD.encode(helpers)])
        .arg(case)
        .args([&fixture.home, &fixture.workspace])
        .args([&fixture.controller, &fixture.account.name])
        .output()
        .unwrap()
}

/// Run the staging helper on the fixture's own native upload and state paths.
pub(super) fn clean_staging(fixture: &Fixture) -> Output {
    let source = image::helper_source("");
    let mut command: Command = root_python(LOADER);
    command
        .args([&STANDARD.encode(source), "image_staging_entry"])
        .args([
            STANDARD.encode(&fixture.controller),
            STANDARD.encode(fixture.staging_root.to_str().unwrap()),
            STANDARD.encode(fixture.state.to_str().unwrap()),
        ])
        .output()
        .unwrap()
}
