//! Root execs for bounded, collected terminal actions.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use tokio::time::Instant;

use crate::{
    error::{Error, Result},
    transport::exec::{ExecUser, HelperOutput},
};

use super::{Attempt, command};

const WRAPPER: &str = concat!(
    include_str!("helpers/terminal_stage.py"),
    include_str!("../trusted_runtime/helpers/terminal_storage.py"),
    include_str!("helpers/terminal_input_bundle.py"),
    include_str!("helpers/terminal_action.py"),
);
const LOADER: &str = include_str!("../trusted_runtime/helpers/loader.py");
const REPLY_RESERVE: Duration = Duration::from_millis(100);

/// The wrapper reached its cutoff before it could acquire the storage lock.
pub(crate) const TERMINAL_ACTION_BUSY: i32 = 85;
const TERMINAL_ACTION_EXPIRED: i32 = 86;

impl Attempt {
    /// Runs a collected pinned action with a remote budget and time for its reply.
    pub(crate) async fn terminal_action(
        &self,
        action: &str,
        arguments: &[&str],
        cutoff: Instant,
    ) -> Result<HelperOutput> {
        let layout = self.layout()?.parameters();
        let budget_ms = cutoff
            .saturating_duration_since(Instant::now())
            .saturating_sub(REPLY_RESERVE)
            .as_millis();
        if budget_ms == 0 {
            return Err(Error::DeadlineExpired);
        }
        let budget = budget_ms.to_string();
        let lock = match action {
            "read" | "terminal-restore-cleanup" => "none",
            _ => "shared",
        };
        let loader = STANDARD.encode(LOADER);
        let mut args = vec![
            budget.as_str(),
            lock,
            &loader,
            layout.staging_root,
            layout.state_root,
            layout.controller,
            &self.id,
            &self.digest,
            action,
        ];
        args.extend_from_slice(arguments);
        let command = command::python(WRAPPER, &args, false);
        let output = self
            .exec
            .run(&self.target, &command, ExecUser::Root, cutoff)
            .await?;
        if action != "terminal-input"
            && matches!(
                output.exit_code,
                TERMINAL_ACTION_BUSY | TERMINAL_ACTION_EXPIRED
            )
        {
            return Err(Error::Unavailable);
        }
        Ok(output)
    }
}
