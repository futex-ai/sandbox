//! Agent37 image size across the retained filesystems with real mounts and UIDs.

use sandbox_runtime_assets::trusted_runtime::image;

use super::{fixture::Fixture, image_fixture, terminal_fixture::assert_result};

const SCRIPT: &str = include_str!("image_mount_fixture.py");
const EXTENSION: &str = concat!(
    include_str!("../../src/runtime/helpers/accounts.py"),
    include_str!("../../src/runtime/helpers/mounts.py"),
    include_str!("../../src/runtime/helpers/image_measure.py")
);

#[test]
fn image_size_includes_the_billed_mount_without_counting_one_filesystem_twice() {
    for case in [
        "separate-filesystem",
        "same-filesystem",
        "same-device-under-separate-filesystem",
        "empty-disk",
        "empty-root",
    ] {
        check(case);
    }
}

#[test]
fn image_size_refuses_a_missing_billed_mount() {
    check("missing-mount");
}

#[test]
fn image_size_refuses_a_partial_billed_mount_total() {
    check("partial-disk");
}

#[test]
fn image_size_refuses_a_symlink_in_the_billed_mount_path() {
    check("symlink-parent");
}

fn check(case: &str) {
    let fixture = Fixture::new();
    let result =
        image_fixture::run_with_helpers(&fixture, SCRIPT, case, &image::helper_source(EXTENSION));
    assert_eq!(
        result.status.code(),
        Some(0),
        "{case}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_result(&result, 0, b"");
}
