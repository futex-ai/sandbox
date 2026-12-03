//! Private attempt bootstrap, source verification, and trusted control actions.

use std::{sync::Arc, time::Duration};

use sandbox_runtime_assets::trusted_runtime::{
    command::{self, CommandError},
    manifest::{Bundle, Manifest},
    staged::digest,
};
use tokio::time::Instant;
use uuid::Uuid;

use crate::{
    error::{Error, Result},
    runtime::{
        api::{BoatRuntimeApi, HelperOutput},
        client::encode,
    },
};

use super::{
    budget::{Budget, StepResult},
    layout::LAYOUT,
};

const TERMINAL_INPUT_RETURN_RESERVE: Duration = Duration::from_secs(1);

/// Immutable attempt identity retained across all cleanup actions.
#[derive(Clone)]
pub(crate) struct Attempt {
    pub(crate) api: Arc<dyn BoatRuntimeApi>,
    pub(crate) sandbox: String,
    pub(crate) id: String,
    pub(crate) digest: String,
    pub(crate) budget: Budget,
}

impl Attempt {
    pub(crate) async fn prepare(
        api: Arc<dyn BoatRuntimeApi>,
        sandbox: String,
        workload: String,
        manifest: Manifest,
        deadline: Instant,
    ) -> StepResult<Self> {
        let budget = Budget::new(deadline);
        let prepared = Self::initialize(api, sandbox, workload, manifest, budget).await;
        match budget.classify(prepared) {
            Ok((attempt, mut preparation)) => {
                preparation.disarm();
                Ok(attempt)
            }
            Err(error) => Err(error),
        }
    }

    async fn initialize(
        api: Arc<dyn BoatRuntimeApi>,
        sandbox: String,
        workload: String,
        manifest: Manifest,
        budget: Budget,
    ) -> Result<(Self, AbandonAttempt)> {
        let id = Uuid::new_v4().simple().to_string();
        let bundle = encode(&Bundle::new(
            &LAYOUT,
            id.clone(),
            workload.clone(),
            manifest,
        ))?;
        let attempt = Self {
            api,
            sandbox,
            id,
            digest: digest(&bundle),
            budget,
        };
        let command = command::bootstrap(&LAYOUT, &workload, &attempt.id);
        let mut preparation = attempt.abandon_on_drop();
        let initialized = attempt
            .api
            .helper(&attempt.sandbox, command, attempt.remaining()?)
            .await?;
        if !initialized.normal || initialized.exit_code != Some(0) || !initialized.stdout.is_empty()
        {
            return Err(Error::InvalidResponse);
        }
        if let Err(error) = attempt
            .api
            .upload(
                &attempt.sandbox,
                attempt.path("bundle.json"),
                bundle,
                attempt.remaining()?,
            )
            .await
        {
            let _ = attempt.bootstrap_cleanup().await;
            preparation.disarm();
            return Err(error);
        }
        Ok((attempt, preparation))
    }

    pub(crate) fn path(&self, name: &str) -> String {
        command::staged_path(&LAYOUT, &self.id, name)
    }

    pub(crate) fn remaining(&self) -> Result<Duration> {
        self.budget.remaining()
    }

    pub(crate) fn command(&self, action: &str) -> String {
        self.loader_command(action, None)
    }

    /// Builds the detached supervisor command with its exact, shell-safe tag.
    pub(crate) fn terminal_command(&self, tag: &str) -> std::result::Result<String, CommandError> {
        command::terminal_launch(&LAYOUT, &self.id, &self.digest, tag)
    }

    fn loader_command(&self, action: &str, argument: Option<&str>) -> String {
        command::loader(&LAYOUT, &self.id, &self.digest, action, argument)
    }

    /// Arranges bounded staging removal if the caller stops before cleanup.
    pub(crate) fn abandon_on_drop(&self) -> AbandonAttempt {
        AbandonAttempt(Some(self.clone()))
    }

    pub(crate) async fn run(&self, action: &str) -> StepResult<HelperOutput> {
        let output = async {
            let timeout = self.remaining()?.min(Duration::from_secs(300));
            // Leave room for whole-second provider timeout rounding and the reply.
            let input_budget = (action == "terminal-input").then(|| {
                timeout
                    .saturating_sub(TERMINAL_INPUT_RETURN_RESERVE)
                    .as_millis()
                    .to_string()
            });
            let command = self.loader_command(action, input_budget.as_deref());
            self.api.helper(&self.sandbox, command, timeout).await
        }
        .await;
        self.budget.classify(output)
    }

    pub(crate) async fn cleanup(&self, action: &str) -> Result<HelperOutput> {
        let command = self.command(action);
        let future = self
            .api
            .helper(&self.sandbox, command, Duration::from_secs(2));
        match tokio::time::timeout(Duration::from_secs(2), future).await {
            Ok(result) => result,
            Err(_) => Err(Error::Unavailable),
        }
    }

    async fn bootstrap_cleanup(&self) -> Result<()> {
        let command = command::abandon(&LAYOUT, &self.id);
        let _ = self
            .api
            .helper(&self.sandbox, command, Duration::from_secs(2))
            .await?;
        Ok(())
    }
}

/// Uses the trusted abandonment command when a staging owner is cancelled.
pub(crate) struct AbandonAttempt(Option<Attempt>);

impl AbandonAttempt {
    /// Releases staging responsibility after cleanup or transfer to the supervisor.
    pub(crate) fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for AbandonAttempt {
    fn drop(&mut self) {
        if let Some(attempt) = self.0.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let _cleanup = runtime.spawn(async move {
                let _ =
                    tokio::time::timeout(Duration::from_secs(2), attempt.bootstrap_cleanup()).await;
            });
        }
    }
}
