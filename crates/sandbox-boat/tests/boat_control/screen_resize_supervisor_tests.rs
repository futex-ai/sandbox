//! The Boat resize process carries the shipped supervisor in its argv.

use super::{
    screen_resize_tests::resize,
    screen_stack_tests::{ACK, screen_fixture, set_process_output, viewport, with_stdout},
};

const SUPERVISOR: &str = include_str!(
    "../../../sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py"
);

#[tokio::test]
async fn screen_resize_sends_the_shipped_supervisor_as_argv_three() {
    let fixture = screen_fixture().await;
    set_process_output(&fixture, 1, with_stdout(ACK));

    assert_eq!(resize(&fixture, None).await.unwrap(), viewport());

    let state = fixture.state.lock().unwrap();
    assert_eq!(state.runtime.manifests.len(), 1);
    assert_eq!(
        state.runtime.manifests[0]["args"][3].as_str(),
        Some(SUPERVISOR),
        "resize argv[3] must contain the shipped supervisor"
    );
}
