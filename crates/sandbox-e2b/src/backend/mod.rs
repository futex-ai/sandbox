//! Provider-neutral E2B backend composition and dispatch.

mod capabilities;
pub(crate) mod configured;
mod files;
mod image_cache_cleanup;
mod image_command_diagnostic;
mod image_realization;
mod mapping;
mod port_ingress;
mod process_run;
mod process_stream;
mod read_only_exec;
mod sandbox_metadata;
mod sandboxes;
mod screen_resize;
mod screen_stack;
mod snapshots;
mod terminal_identity;
mod terminal_operations;
mod terminal_output;
mod terminal_record;
mod terminal_storage;
mod terminals;

#[cfg(test)]
#[path = "_tests_/backend_tests.rs"]
mod backend_tests;

#[cfg(test)]
#[path = "_tests_/sandbox_create_tests.rs"]
mod sandbox_create_tests;

#[cfg(test)]
#[path = "_tests_/sandbox_capacity_tests.rs"]
mod sandbox_capacity_tests;

#[cfg(test)]
#[path = "_tests_/sandbox_network_policy_tests.rs"]
mod sandbox_network_policy_tests;

#[cfg(test)]
#[path = "_tests_/sandbox_network_address_tests.rs"]
mod sandbox_network_address_tests;

#[cfg(test)]
#[path = "_tests_/sandbox_lifetime_access_tests.rs"]
mod sandbox_lifetime_access_tests;

#[cfg(test)]
#[path = "_tests_/backend_conformance/mod.rs"]
mod backend_conformance_tests;

#[cfg(test)]
#[path = "_tests_/backend_conformance_process.rs"]
mod backend_conformance_process;
#[cfg(test)]
#[path = "_tests_/backend_conformance_support.rs"]
mod backend_conformance_support;

#[cfg(test)]
#[path = "_tests_/port_ingress_tests.rs"]
mod port_ingress_tests;

#[cfg(test)]
#[path = "_tests_/process_run_tests.rs"]
mod process_run_tests;

#[cfg(test)]
#[path = "_tests_/process_environment_redaction_tests.rs"]
mod process_environment_redaction_tests;
#[cfg(test)]
#[path = "_tests_/process_stream_tests.rs"]
mod process_stream_tests;

#[cfg(test)]
#[path = "_tests_/process_stream_context_tests.rs"]
mod process_stream_context_tests;

#[cfg(test)]
#[path = "_tests_/read_only_exec_tests.rs"]
mod read_only_exec_tests;
#[cfg(test)]
#[path = "_tests_/screen_stack/mod.rs"]
mod screen_stack_tests;

#[cfg(test)]
#[path = "_tests_/image_realization_tests.rs"]
mod image_realization_tests;

#[cfg(test)]
#[path = "_tests_/image_phase_contract_tests.rs"]
mod image_phase_contract_tests;

#[cfg(test)]
#[path = "_tests_/image_command_diagnostic_tests.rs"]
mod image_command_diagnostic_tests;

#[cfg(test)]
#[path = "_tests_/image_cache_cleanup_tests.rs"]
mod image_cache_cleanup_tests;

#[cfg(test)]
#[path = "_tests_/managed_sandbox_tests.rs"]
mod managed_sandbox_tests;

#[cfg(test)]
#[path = "_tests_/snapshot_completion_tests.rs"]
mod snapshot_completion_tests;

#[cfg(test)]
#[path = "_tests_/snapshot_delete_tests.rs"]
mod snapshot_delete_tests;

#[cfg(test)]
#[path = "_tests_/terminal_recovery_tests.rs"]
mod terminal_recovery_tests;

#[cfg(test)]
#[path = "_tests_/terminal_exit_recovery_tests.rs"]
mod terminal_exit_recovery_tests;

#[cfg(test)]
#[path = "_tests_/terminal_exit_operations_tests.rs"]
mod terminal_exit_operations_tests;

#[cfg(test)]
#[path = "_tests_/terminal_limit_tests.rs"]
mod terminal_limit_tests;

#[cfg(test)]
#[path = "_tests_/terminal_identity_tests.rs"]
mod terminal_identity_tests;

#[cfg(test)]
#[path = "_tests_/terminal_wait_tests.rs"]
mod terminal_wait_tests;

#[cfg(test)]
#[path = "_tests_/terminal_deadline_tests.rs"]
mod terminal_deadline_tests;

#[cfg(test)]
#[path = "_tests_/terminal_storage_race_tests.rs"]
mod terminal_storage_race_tests;
