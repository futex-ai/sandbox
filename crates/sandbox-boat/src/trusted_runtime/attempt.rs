//! Private attempt bootstrap, source verification, and trusted control actions.

use std::{sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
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
    manifest::{Bundle, Manifest},
    staged::digest,
};

const HOME: &str = "/home/user";
const STATE: &str = "/var/lib/sandbox-boat";
const BOOTSTRAP: &str = include_str!("helpers/bootstrap.py");
const LOADER: &str = include_str!("helpers/loader.py");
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
        let bundle = encode(&Bundle::new(id.clone(), workload.clone(), manifest))?;
        let attempt = Self {
            api,
            sandbox,
            id,
            digest: digest(&bundle),
            budget,
        };
        let command = python(
            BOOTSTRAP,
            &[HOME, STATE, "/workspace", "user", &workload, &attempt.id],
        );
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
        format!("{HOME}/.sandbox-boat/{}/{name}", self.id)
    }

    pub(crate) fn remaining(&self) -> Result<Duration> {
        self.budget.remaining()
    }

    pub(crate) fn command(&self, action: &str) -> String {
        python(
            LOADER,
            &[HOME, STATE, "user", &self.id, &self.digest, action],
        )
    }

    /// Builds the detached supervisor command with its exact, shell-safe tag.
    pub(crate) fn terminal_command(&self, tag: &str) -> Result<String> {
        if tag.is_empty()
            || !tag
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return Err(Error::InvalidRequest);
        }
        Ok(python(
            LOADER,
            &[
                HOME,
                STATE,
                "user",
                &self.id,
                &self.digest,
                "terminal-supervise",
                tag,
            ],
        ))
    }

    /// Arranges bounded staging removal if the caller stops before cleanup.
    pub(crate) fn abandon_on_drop(&self) -> AbandonAttempt {
        AbandonAttempt(Some(self.clone()))
    }

    pub(crate) async fn run(&self, action: &str) -> StepResult<HelperOutput> {
        let output = async {
            let timeout = self.remaining()?.min(Duration::from_secs(300));
            let mut command = self.command(action);
            if action == "terminal-input" {
                // Leave room for whole-second provider timeout rounding and the reply.
                let budget_ms = timeout
                    .saturating_sub(TERMINAL_INPUT_RETURN_RESERVE)
                    .as_millis();
                command.push(' ');
                command.push_str(&budget_ms.to_string());
            }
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
        let code = include_str!("helpers/abandon.py");
        let command = python(code, &[&self.id]);
        let _ = self
            .api
            .helper(&self.sandbox, command, Duration::from_secs(2))
            .await?;
        Ok(())
    }
}

fn python(source: &str, args: &[&str]) -> String {
    let encoded = STANDARD.encode(source);
    let mut command = format!(
        "/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c 'import base64;exec(base64.b64decode(\"{encoded}\"))'"
    );
    for arg in args {
        command.push(' ');
        command.push_str(arg);
    }
    command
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
