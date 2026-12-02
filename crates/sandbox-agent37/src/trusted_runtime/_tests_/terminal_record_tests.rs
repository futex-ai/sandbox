//! Checked terminal identity and transcript naming.

use sandbox_interface::{OperationId, TerminalId, TerminalState};

use super::{
    super::layout::{LayoutParameters, RuntimeLayout},
    decode,
};

#[test]
fn decoded_terminal_identity_names_the_transcript_below_root_state() {
    let layout = RuntimeLayout::new(LayoutParameters {
        controller: "test-user",
        controller_home: "/data/home",
        staging_root: "/data/home/staging",
        state_root: "/data/runtime",
        workspace: "/data/workspace",
        terminal_schema: "test-terminal-identity-v1",
        terminal_process_name: "test-terminal",
        write_temp_prefix: ".test-write-",
    })
    .unwrap();
    let terminal_id: TerminalId = "00000000-0000-0000-0000-000000000001".parse().unwrap();
    let operation_id: OperationId = "00000000-0000-0000-0000-000000000002".parse().unwrap();
    let record = decode(
        &layout,
        r#"{
            "schema":"test-terminal-identity-v1", "pid":42, "start":"12345",
            "boot_id":"00000000-0000-0000-0000-000000000003",
            "terminal_id":"00000000-0000-0000-0000-000000000001",
            "operation_id":"00000000-0000-0000-0000-000000000002",
            "tag":"term-00000000-0000-0000-0000-000000000001", "state":"exited"
        }"#,
        terminal_id,
        Some(operation_id),
        None,
        "term-",
    )
    .unwrap();

    assert_eq!(record.state, TerminalState::Exited);
    assert_eq!(record.identity.terminal_id, terminal_id);
    let selector = &record.identity.selector;
    assert_eq!(selector.pid.get(), 42);
    assert_eq!(selector.start, "12345");
    assert_eq!(
        selector.boot_id.to_string(),
        "00000000-0000-0000-0000-000000000003"
    );
    assert_eq!(
        record.identity.log_name(),
        "00000000-0000-0000-0000-000000000001.log"
    );
    assert_eq!(
        record.identity.log_path(&layout),
        "/data/runtime/terminals/00000000-0000-0000-0000-000000000001.log"
    );
}
