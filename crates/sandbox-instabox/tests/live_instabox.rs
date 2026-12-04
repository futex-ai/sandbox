//! Opt-in live coverage for the public InstaBox adapter capabilities.

#![cfg(feature = "live-instabox")]

#[path = "live_instabox/capacity_tests.rs"]
mod capacity_tests;
#[path = "live_instabox/image_tests.rs"]
mod image_tests;
#[path = "live_instabox/ingress_tests.rs"]
mod ingress_tests;
#[path = "live_instabox/ingress_workload.rs"]
mod ingress_workload;
#[path = "live_instabox/lifecycle_tests.rs"]
mod lifecycle_tests;
#[path = "live_instabox/one_shot_tests.rs"]
mod one_shot_tests;
#[path = "live_instabox/process_file_tests.rs"]
mod process_file_tests;
#[path = "live_instabox/resumable_tests.rs"]
mod resumable_tests;
#[path = "live_instabox/sandbox_cleanup.rs"]
mod sandbox_cleanup;
#[path = "live_instabox/sandboxes.rs"]
mod sandboxes;
#[path = "live_instabox/screen_tests.rs"]
mod screen_tests;
#[path = "live_instabox/snapshot.rs"]
mod snapshot;
#[path = "live_instabox/snapshot_tests.rs"]
mod snapshot_tests;
#[path = "live_instabox/support.rs"]
mod support;
#[path = "live_instabox/terminal.rs"]
mod terminal;
#[path = "live_instabox/terminal_budget_tests.rs"]
mod terminal_budget_tests;
#[path = "live_instabox/terminal_tests.rs"]
mod terminal_tests;
#[path = "live_instabox/transport.rs"]
mod transport;
