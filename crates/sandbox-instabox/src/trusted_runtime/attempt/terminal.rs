//! Trusted terminal commands and attempt ownership.

use std::time::Duration;

use sandbox_interface::FILE_TRANSFER_MAX_BYTES;
use tokio::time::{Instant, timeout_at};

use super::{
    AbandonAttempt, Attempt, Error, ExecCommand, ExecResult, HELPER_REPLY_LIMIT, HELPER_TIMEOUT,
    RuntimeRequest, StagedFile, StepError, StepResult, checked_layout, command,
};

// The input clock starts after exec startup. Allow 3 s of exec overhead + 1 s margin.
const INPUT_RETURN_RESERVE: Duration = Duration::from_secs(4);
// The loader caps the helper's input clock at TERMINAL_INPUT_MAX_BUDGET_MS, or 27 s.
const MAX_INPUT_BUDGET: Duration = Duration::from_secs(27);

/// A detached launch result with positive exec evidence.
pub(crate) enum LaunchResult {
    /// The launcher completed normally.
    Forked,
    /// The launcher exited with a nonzero status before forking.
    NotStarted,
}

impl Attempt {
    /// Arranges bounded staging removal when a caller drops the attempt.
    pub(crate) fn abandon_on_drop(&self) -> AbandonAttempt {
        AbandonAttempt(Some(self.clone()))
    }

    /// Prepares the isolated launcher before staging ownership can transfer.
    pub(crate) fn prepare_terminal_launch(&self, tag: &str) -> StepResult<RuntimeRequest> {
        let layout = self.classify(checked_layout(&self.controller))?;
        let Ok(command) = command::terminal_launch_detached(&layout, &self.id, &self.digest, tag)
        else {
            return Err(StepError::Failed(Error::InvalidRequest));
        };
        let command = self.classify(ExecCommand::new(command, None))?;
        let timeout = self.budget.remaining()?.min(HELPER_TIMEOUT);
        Ok(self.request(command, timeout))
    }

    /// Distinguishes a normal nonzero launcher exit from interrupted delivery.
    pub(crate) async fn run_terminal_launch(
        &self,
        request: RuntimeRequest,
    ) -> StepResult<LaunchResult> {
        let bytes = match self.transport.exec(request, HELPER_REPLY_LIMIT).await {
            Ok(bytes) => bytes,
            Err(error) => return self.classify(Err(error)),
        };
        let output = match ExecResult::decode(&bytes) {
            Ok(output) => output,
            Err(error) => return self.classify(Err(error)),
        };
        if output.succeeded() {
            return self.classify(Ok(LaunchResult::Forked));
        }
        // The launcher redirects its streams to /dev/null, so reply output comes from the login
        // profile. A confirmed nonzero exit proves the launch ended before setsid forked.
        if output.confirmed_exit_code().is_some_and(|code| code != 0) {
            return Ok(LaunchResult::NotStarted);
        }
        Err(StepError::Failed(Error::InvalidResponse))
    }

    /// Prepares a transcript read with the remaining portion of an output wait.
    pub(crate) fn prepare_terminal_read(
        &self,
        offset: u64,
        max_bytes: usize,
        wait_end: Instant,
    ) -> StepResult<RuntimeRequest> {
        let wait_ms = wait_end
            .saturating_duration_since(Instant::now())
            .as_millis();
        let offset = offset.min(FILE_TRANSFER_MAX_BYTES as u64);
        let argument = format!("{offset}:{max_bytes}:{wait_ms}");
        self.prepare_helper(
            |layout| {
                command::loader(
                    layout,
                    &self.id,
                    &self.digest,
                    "terminal-identity",
                    Some(&argument),
                )
            },
            None,
        )
    }

    /// Builds the exact input action and its pre-dispatch delivery deadline.
    pub(crate) fn prepare_terminal_input(
        &self,
        stdin: Option<String>,
    ) -> StepResult<RuntimeRequest> {
        let timeout = self.budget.remaining()?.min(HELPER_TIMEOUT);
        let budget_ms = timeout
            .saturating_sub(INPUT_RETURN_RESERVE)
            .min(MAX_INPUT_BUDGET)
            .as_millis();
        if budget_ms == 0 {
            return Err(StepError::Expired);
        }
        let argument = if stdin.is_some() {
            format!("stdin:{budget_ms}")
        } else {
            budget_ms.to_string()
        };
        let layout = self.classify(checked_layout(&self.controller))?;
        let command = command::loader(
            &layout,
            &self.id,
            &self.digest,
            "terminal-input",
            Some(&argument),
        );
        let command = self.classify(ExecCommand::new(command, stdin))?;
        Ok(self.request(command, timeout))
    }

    /// Sends the entire verified input as one native staging upload.
    pub(crate) async fn upload_terminal_input(&self, bytes: Vec<u8>) -> StepResult<()> {
        let target = StagedFile::terminal_input(&self.machine, &self.id);
        self.upload(target, bytes).await
    }
}

impl AbandonAttempt {
    /// Passes staging ownership to the supervisor.
    pub(crate) fn disarm(&mut self) {
        self.0 = None;
    }

    /// Removes staging with a completion deadline after a helper returned.
    pub(crate) async fn clean(&mut self, completion: Instant) {
        if let Some(attempt) = self.0.as_ref()
            && Instant::now() < completion
        {
            let result = timeout_at(completion, attempt.cleanup("clean")).await;
            if matches!(result, Ok(Ok(output)) if output.succeeded()) {
                self.disarm();
            }
        }
    }
}
