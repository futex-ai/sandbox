//! Real controller-account tests for Boat's image token helper.

#![expect(
    dead_code,
    reason = "Boat uses the image portion of the shared harness"
)]

#[path = "../../../sandbox-runtime-assets/tests/trusted_runtime/account.rs"]
mod account;
#[path = "../../../sandbox-runtime-assets/tests/trusted_runtime/fixture.rs"]
mod fixture;
#[path = "../../../sandbox-runtime-assets/tests/trusted_runtime/helper_sources.rs"]
mod helper_sources;
#[path = "../../../sandbox-runtime-assets/tests/trusted_runtime/image_fixture.rs"]
mod image_fixture;
mod image_storage_tests;
#[path = "../../../sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs"]
mod terminal_fixture;
