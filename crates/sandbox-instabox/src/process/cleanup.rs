//! Bounded cleanup runs without waiting for the consumer queue.

use sandbox_interface::ProcessStreamOutcome;

use crate::runtime::exec::ExecResult;

use super::reader::{Reader, Terminal};

impl Reader {
    pub(super) async fn run(mut self) -> Terminal {
        let completion = self.read().await;
        self.release = None;
        if self.launch.armed() {
            self.launch.cleanup().await;
        } else {
            self.cleanup_released(completion.outcome).await;
        }
        Terminal {
            completion,
            prefix: self.prefix.take(),
        }
    }

    async fn cleanup_released(&mut self, outcome: ProcessStreamOutcome) {
        let observed = *self.observed.borrow();
        if self.consumer.is_closed() && observed.pid.is_none() {
            return;
        }
        let action = if observed.ended { "ack" } else { "terminate" };
        let resolved = self.acknowledged
            || self
                .attempt
                .cleanup(action)
                .await
                .as_ref()
                .is_ok_and(ExecResult::succeeded);
        if resolved || outcome == ProcessStreamOutcome::Completed {
            let _ = self.attempt.cleanup("clean").await;
        }
    }
}
