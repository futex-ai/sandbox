//! Requests and manual time for the local HTTPS runtime tests.

use std::{collections::BTreeMap, future::Future, sync::mpsc, time::Duration};

use sandbox_interface::{
    BackendRunProcessRequest, BackendStreamProcessRequest, ProviderRef, SandboxLifecycle,
    SandboxLifetime,
};

use super::{Fixture, create_request};

impl Fixture {
    pub(crate) async fn running(&self) -> ProviderRef {
        self.backend
            .create_sandbox(create_request(SandboxLifetime::IdleAutoPause))
            .await
            .unwrap()
            .provider_ref
    }
}

pub(crate) fn stream_request(reference: &ProviderRef) -> BackendStreamProcessRequest {
    BackendStreamProcessRequest {
        sandbox_provider_ref: reference.clone(),
        command: "/bin/true".to_owned(),
        args: Vec::new(),
        cwd: None,
        envs: BTreeMap::new(),
        stdout_limit: 4096,
        stderr_limit: 4096,
        deadline: Duration::from_secs(60),
        idle_timeout: Duration::from_secs(10),
    }
}

pub(crate) fn run_request(reference: &ProviderRef) -> BackendRunProcessRequest {
    let request = stream_request(reference);
    BackendRunProcessRequest {
        sandbox_provider_ref: request.sandbox_provider_ref,
        command: request.command,
        args: request.args,
        cwd: request.cwd,
        envs: request.envs,
        stdout_limit: request.stdout_limit,
        stderr_limit: request.stderr_limit,
        deadline: request.deadline,
    }
}

pub(crate) async fn manual_time<T>(test: impl Future<Output = T>) -> T {
    tokio::time::pause();
    let result = manual_time_from_start(test).await;
    tokio::time::resume();
    result
}

/// Runs a test with explicit clock advances in an already paused runtime.
pub(crate) async fn manual_time_from_start<T>(test: impl Future<Output = T>) -> T {
    // Loopback TLS still uses real I/O. Only explicit advance calls move timers.
    let scheduler = tokio::spawn(async {
        loop {
            tokio::task::yield_now().await;
        }
    });
    let (done, finished) = mpsc::channel();
    let (timeout, expired) = tokio::sync::oneshot::channel();
    let guard = std::thread::spawn(move || {
        if matches!(
            finished.recv_timeout(Duration::from_secs(10)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            let _ = timeout.send(());
        }
    });
    let result = tokio::select! {
        result = test => Some(result),
        _ = expired => None,
    };
    let _ = done.send(());
    guard.join().unwrap();
    scheduler.abort();
    result.expect("expected runtime activity did not occur under the manual clock")
}
