//! Running-source gates and a shared budget for trusted image maintenance.

use std::time::Duration;

use sandbox_interface::{Error, ProviderRef, Result};
use tokio::time::Instant;

use crate::{
    error::{Error as AdapterError, Result as AdapterResult},
    runtime::{TERMINAL_RESTORE_DRIVE_PATHS, image},
    trusted_runtime::image::{QUIESCE, SCRUB},
};

use super::{Agent37SandboxBackend, access::Access};

const TIMEOUT: Duration = Duration::from_secs(300);

impl Agent37SandboxBackend {
    pub(super) async fn scrub_and_measure(&self, source: &ProviderRef) -> Result<u64> {
        let deadline = Instant::now() + TIMEOUT;
        let conventions = self.config.runtime_conventions();
        let controller = conventions.controller_account();
        let workload = conventions.workload_account();
        let (helper, agent) = conventions.image_process_names();
        let scrub = [
            controller,
            workload,
            helper,
            agent,
            TERMINAL_RESTORE_DRIVE_PATHS.mount,
            TERMINAL_RESTORE_DRIVE_PATHS.directory,
        ];
        let quiesce = [controller, workload];
        for (step, args) in [(SCRUB, scrub.as_slice()), (QUIESCE, quiesce.as_slice())] {
            let access = self
                .maintenance_access(source, deadline, Error::ImageScrubFailed)
                .await?;
            let result = image::scrub(&self.exec, &access.target, step, args, deadline).await;
            self.maintenance_result(result, Error::ImageScrubFailed)?;
        }

        let access = self
            .maintenance_access(source, deadline, Error::ImageScrubFailed)
            .await?;
        let result = image::clean_staging(
            &self.exec,
            &access.target,
            controller,
            &access.workspace,
            deadline,
        )
        .await;
        self.maintenance_result(result, Error::ImageScrubFailed)?;

        let access = self
            .maintenance_access(source, deadline, Error::ImageSizeUnavailable)
            .await?;
        let result = image::measure(&self.exec, &access.target, &access.workspace, deadline).await;
        self.maintenance_result(result, Error::ImageSizeUnavailable)
    }

    async fn maintenance_access(
        &self,
        source: &ProviderRef,
        deadline: Instant,
        failure: Error,
    ) -> Result<Access> {
        match self.image_access(source, deadline).await {
            Ok(Some(access)) => Ok(access),
            Ok(None) | Err(Error::BackendUnavailable { .. }) => Err(failure),
            Err(error) => Err(error),
        }
    }

    fn maintenance_result<T>(&self, result: AdapterResult<T>, failure: Error) -> Result<T> {
        match result {
            Err(
                AdapterError::Unavailable
                | AdapterError::DeadlineExpired
                | AdapterError::ExecAmbiguous
                | AdapterError::InvalidExecReply
                | AdapterError::TruncatedExecReply,
            ) => Err(failure),
            result => self.result(result),
        }
    }
}
