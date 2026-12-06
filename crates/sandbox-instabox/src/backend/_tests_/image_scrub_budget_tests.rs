//! Checks for the absolute deadline shared by scrub and measurement.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use sandbox_interface::{Error, ProviderRef};
use tokio::time::sleep;
use unimock::Unimock;

use crate::{
    InstaboxSandboxBackend,
    error::Result,
    transport::{
        runtime::{InstaboxByteStream, InstaboxRuntimeTransport, RuntimeRequest},
        runtime_files::{ChunkDownload, StagedUpload},
    },
};

use super::{
    image_scrub_support::{
        BUDGET, Call, MACHINE, STEPS, assert_calls, config, control, decode_command, mock_runtime,
    },
    scrub_and_measure,
};

const EARLY_DELAY: Duration = Duration::from_secs(70);

#[tokio::test(start_paused = true)]
async fn image_scrub_subtracts_exec_time_from_each_later_step_and_measurement() {
    let (backend, calls) = delayed_fixture(vec![(STEPS[0].0, EARLY_DELAY)]);
    let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
    assert!(matches!(result, Ok(4_294_967_319)), "{result:?}");

    let calls = calls.lock().unwrap();
    let executions = assert_calls(&calls, STEPS.len());
    let timeouts = executions
        .iter()
        .map(|exec| exec.request.timeout)
        .collect::<Vec<_>>();
    let mut expected = [Duration::from_secs(230); STEPS.len()];
    expected[0] = BUDGET;
    assert_eq!(timeouts, expected);
}

#[tokio::test(start_paused = true)]
async fn image_scrub_stops_dispatch_when_a_later_exec_exceeds_the_remaining_budget() {
    let (backend, calls) = delayed_fixture(vec![
        (STEPS[0].0, EARLY_DELAY),
        (STEPS[3].0, Duration::from_secs(240)),
    ]);
    let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
    assert!(matches!(result, Err(Error::ImageScrubFailed)), "{result:?}");
    assert_calls(&calls.lock().unwrap(), 4);
}

struct DelayedTransport {
    mock: Unimock,
    delays: Vec<(&'static str, Duration)>,
}

#[async_trait]
impl InstaboxRuntimeTransport for DelayedTransport {
    async fn exec(&self, request: RuntimeRequest, limit: usize) -> Result<Vec<u8>> {
        let (entry, _) = decode_command(request.command.cmd());
        let result = self.mock.exec(request, limit).await;
        if let Some((_, delay)) = self.delays.iter().find(|(step, _)| *step == entry) {
            sleep(*delay).await;
        }
        result
    }

    async fn stream(&self, request: RuntimeRequest) -> Result<InstaboxByteStream> {
        self.mock.stream(request).await
    }

    async fn upload(&self, request: StagedUpload) -> Result<()> {
        self.mock.upload(request).await
    }

    async fn download(&self, request: ChunkDownload) -> Result<Vec<u8>> {
        self.mock.download(request).await
    }
}

fn delayed_fixture(
    delays: Vec<(&'static str, Duration)>,
) -> (InstaboxSandboxBackend, Arc<Mutex<Vec<Call>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let control = control(calls.clone(), None);
    let transport = DelayedTransport {
        mock: mock_runtime(calls.clone(), None),
        delays,
    };
    let backend = InstaboxSandboxBackend::with_runtime_transport(
        config(),
        Arc::new(control),
        Arc::new(transport),
    );
    (backend, calls)
}
