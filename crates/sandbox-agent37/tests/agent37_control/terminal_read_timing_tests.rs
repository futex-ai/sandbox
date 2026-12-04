//! Zero-wait transcript reads over delayed local exec replies.

use std::time::Duration;

use sandbox_interface::{SandboxTerminals, TerminalState};
use tokio::time::advance;

use super::support::{
    manual_time,
    terminal_fixture::{self as terminal, output_request, update},
};

#[tokio::test]
async fn terminal_zero_wait_read_returns_bytes_with_four_hundred_millisecond_exec_replies() {
    let fixture = terminal::start().await;
    let (create, terminal) = terminal::create(&fixture).await;
    update(&fixture.server, create.terminal_id, |terminal| {
        terminal.transcript = Some(b"retained".to_vec());
    });
    let before = fixture.server.runtime_calls().len();
    let mut responses = fixture.server.gate_exec_replies();

    manual_time(async {
        let read = fixture.backend.read_terminal(output_request(&terminal));
        tokio::pin!(read);
        let mut delayed = 0;
        let output = loop {
            tokio::select! {
                result = &mut read => break result,
                Some(gate) = responses.recv() => {
                    advance(Duration::from_millis(400)).await;
                    gate.notify_one();
                    delayed += 1;
                }
            }
        };
        let output = output.expect("zero-wait read must allow the staged execs to complete");
        assert_eq!(output.bytes, b"retained");
        assert_eq!(output.state, TerminalState::Ready);
        assert_eq!(output.next_offset, 8);
        assert_eq!(output.total_size, 8);
        assert_eq!(delayed, fixture.server.runtime_calls().len() - before);
        assert!(delayed >= 11);
        assert_eq!(fixture.server.pending_attempts(), 0);
    })
    .await;
}
