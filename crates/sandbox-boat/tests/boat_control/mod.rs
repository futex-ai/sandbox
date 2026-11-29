//! Production HTTPS control tests against an account-scoped local Boat fixture.

mod access_gate_budget_tests;
mod access_gate_reservation_tests;
mod access_gate_tests;
mod acknowledgment_tests;
mod capacity_tests;
mod complete_conformance_tests;
mod conformance_tests;
mod create_rejection_tests;
mod deletion_request_tests;
mod idle_create_tests;
mod idle_recovery_tests;
mod image_phase_failure_tests;
mod image_prepare_tests;
mod image_scrub_tests;
mod image_source_tests;
mod ingress_response_tests;
mod ingress_tests;
mod lifecycle_tests;
mod recovery_tests;
mod refusal_tests;
mod resumable_pause_tests;
mod resumable_probe_tests;
mod resumable_refusal_tests;
mod resumable_resume_tests;
mod resumable_stop_identity_tests;
mod resumable_stop_poll_tests;
mod sandbox_state_tests;
mod scaffolding_fault_tests;
mod scaffolding_tests;
mod screen_resize_supervisor_tests;
mod screen_resize_tests;
mod screen_stack_tests;
mod shared_snapshot_tests;
mod snapshot_tests;
mod support;
mod terminal_input_tests;
mod terminal_lifecycle_tests;
mod terminal_output_tests;
mod terminal_state_tests;
mod transport_tests;

mod runtime_fault_tests;
mod runtime_file_tests;
mod runtime_tests;

mod runtime_transport_tests;
