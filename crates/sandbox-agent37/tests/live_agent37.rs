//! Feature-gated entry point for ignored live Agent37 tests.

#![cfg(feature = "live-agent37")]

#[path = "live_agent37/conformance_tests.rs"]
mod conformance_tests;
#[path = "live_agent37/control.rs"]
mod control;
#[path = "live_agent37/ingress_tests.rs"]
mod ingress_tests;
#[path = "live_agent37/lifecycle_tests.rs"]
mod lifecycle_tests;
#[path = "live_agent37/runtime_tests.rs"]
mod runtime_tests;
#[path = "live_agent37/sandboxes.rs"]
mod sandboxes;
#[path = "live_agent37/screen_tests.rs"]
mod screen_tests;
#[path = "live_agent37/snapshot_tests.rs"]
mod snapshot_tests;
#[path = "live_agent37/support.rs"]
mod support;
#[path = "live_agent37/templates.rs"]
mod templates;
#[path = "live_agent37/terminal_tests.rs"]
mod terminal_tests;
