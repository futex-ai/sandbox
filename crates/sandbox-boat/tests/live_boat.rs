//! Opt-in live coverage for the public Boat adapter capabilities.

#![cfg(feature = "live-boat")]

#[path = "live_boat/image_tests.rs"]
mod image_tests;
#[path = "live_boat/ingress_tests.rs"]
mod ingress_tests;
#[path = "live_boat/resumable_tests.rs"]
mod resumable_tests;
#[path = "live_boat/sandboxes.rs"]
mod sandboxes;
#[path = "live_boat/screen_environment_tests.rs"]
mod screen_environment_tests;
#[path = "live_boat/screen_tests.rs"]
mod screen_tests;
#[path = "live_boat/snapshot.rs"]
mod snapshot;
#[path = "live_boat/support.rs"]
mod support;
#[path = "live_boat/terminal_tests.rs"]
mod terminal_tests;
#[path = "live_boat/transport.rs"]
mod transport;
