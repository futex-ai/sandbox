//! Output deadlines and polling on a paused clock with mocked runtime calls.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use futures_util::poll;
use sandbox_interface::{BackendOutputRequest, Error, ProviderRef, Result, SandboxTerminals};
use sandbox_runtime_assets::trusted_runtime::staged::digest;
use serde_json::json;
use tokio::time::{self, Instant};
use unimock::{MockFn, Unimock, matching};

use crate::{
    BoatAdapterConfig, BoatProfile, BoatSandboxBackend,
    backend::access_gate::ReservePolicy,
    control::api::BoatControlApiMock,
    runtime::{
        api::{BoatRuntimeApiMock, HelperOutput},
        configured::{
            BoatTrustedRuntime,
            terminals::{BoatTerminalRuntime, TerminalAccess},
        },
        control_support::mock_origin,
    },
    trusted_runtime::layout::TERMINAL_STORAGE,
};

const SANDBOX: &str = "bx_abcdefgh";
const ID: &str = "00000000-0000-0000-0000-000000000001";
const BOOT: &str = "00000000-0000-0000-0000-000000000002";
const OUTPUT: &[u8] = b"ready output";

#[tokio::test(start_paused = true)]
async fn terminal_output_runs_helpers_just_before_the_reserve_cutoff() {
    let (backend, calls) = fixture(Duration::from_millis(1_899));
    let output = backend
        .read_terminal(request(Duration::ZERO))
        .await
        .unwrap();
    assert_eq!(output.bytes, b"");
    assert_eq!(
        *calls.lock().unwrap(),
        Calls {
            accesses: 1,
            helpers: 6,
            uploads: 2,
            reads: 1,
            downloads: 0,
        }
    );
}

#[tokio::test(start_paused = true)]
async fn terminal_output_refuses_helpers_inside_the_return_reserve() {
    let (backend, calls) = fixture(Duration::from_millis(1_950));
    let result = backend.read_terminal(request(Duration::ZERO)).await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { .. })),
        "output read must reject dispatch after access spends the execution budget"
    );
    assert_eq!(
        *calls.lock().unwrap(),
        Calls {
            accesses: 1,
            ..Calls::default()
        }
    );
}

#[tokio::test(start_paused = true)]
async fn terminal_output_polls_again_when_the_transcript_grows() {
    let (backend, calls) = fixture(Duration::ZERO);
    let read = backend.read_terminal(request(Duration::from_secs(2)));
    tokio::pin!(read);
    assert!(poll!(read.as_mut()).is_pending());
    assert_eq!(calls.lock().unwrap().reads, 1);
    time::advance(Duration::from_millis(249)).await;
    assert!(poll!(read.as_mut()).is_pending());
    assert_eq!(calls.lock().unwrap().reads, 1);
    time::advance(Duration::from_millis(1)).await;

    let output = poll!(read.as_mut());
    let std::task::Poll::Ready(Ok(output)) = output else {
        panic!("terminal read did not return when the transcript grew");
    };
    assert_eq!(output.bytes, OUTPUT);
    assert_eq!(
        *calls.lock().unwrap(),
        Calls {
            accesses: 1,
            helpers: 12,
            uploads: 4,
            reads: 2,
            downloads: 1,
        }
    );
}

#[derive(Debug, Default, Eq, PartialEq)]
struct Calls {
    accesses: usize,
    helpers: usize,
    uploads: usize,
    reads: usize,
    downloads: usize,
}

struct TimedAccess {
    runtime: Arc<BoatTrustedRuntime>,
    calls: Arc<Mutex<Calls>>,
    delay: Duration,
}

#[async_trait]
impl BoatTerminalRuntime for TimedAccess {
    async fn terminal_access(
        &self,
        sandbox: &ProviderRef,
        deadline: Instant,
        reservation: ReservePolicy,
    ) -> Result<TerminalAccess> {
        self.calls.lock().unwrap().accesses += 1;
        if !self.delay.is_zero() {
            time::advance(self.delay).await;
        }
        self.runtime
            .terminal_access(sandbox, deadline, reservation)
            .await
    }
}

fn fixture(delay: Duration) -> (BoatSandboxBackend, Arc<Mutex<Calls>>) {
    let calls = Arc::new(Mutex::new(Calls::default()));
    let helpers = calls.clone();
    let uploads = calls.clone();
    let downloads = calls.clone();
    let api = Unimock::new((
        BoatRuntimeApiMock::helper
            .each_call(matching!(_, _, _))
            .answers_arc(Arc::new(move |_, _, command, _| {
                Ok(helper(&mut helpers.lock().unwrap(), &command))
            })),
        BoatRuntimeApiMock::upload
            .each_call(matching!(_, _, _, _))
            .answers_arc(Arc::new(move |_, _, _, _, _| {
                uploads.lock().unwrap().uploads += 1;
                Ok(())
            })),
        BoatRuntimeApiMock::download
            .each_call(matching!(_, _, _))
            .answers_arc(Arc::new(move |_, _, _, _| {
                downloads.lock().unwrap().downloads += 1;
                Ok(OUTPUT.to_vec())
            })),
    ))
    .no_verify_in_drop();
    let config = BoatAdapterConfig::new(
        "boat",
        mock_origin(),
        "placeholder",
        [(
            "general".to_owned(),
            BoatProfile {
                provider_size: "default".to_owned(),
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]
        .into(),
    )
    .unwrap();
    let ready = serde_json::from_value(json!({"id":SANDBOX,"state":"ready"})).unwrap();
    let control = Arc::new(Unimock::new(
        BoatControlApiMock::get_sandbox
            .some_call(matching!((id) if *id == SANDBOX))
            .returns(Ok(ready)),
    ));
    let runtime = Arc::new(BoatTrustedRuntime::new(
        config.clone(),
        control.clone(),
        Arc::new(api),
    ));
    let mut backend = BoatSandboxBackend::with_trusted_runtime(config, control, runtime.clone());
    backend.terminal_runtime = Some(Arc::new(TimedAccess {
        runtime,
        calls: calls.clone(),
        delay,
    }));
    (backend, calls)
}

fn helper(calls: &mut Calls, command: &str) -> HelperOutput {
    calls.helpers += 1;
    let mut arguments = command.rsplit(' ');
    let stdout = match arguments.next().unwrap() {
        "terminal-identity" => json!({
            "schema":"sandbox-boat-terminal-identity-v1", "terminal_id":ID,
            "operation_id":BOOT, "boot_id":BOOT, "pid":42, "start":"12345",
            "tag":format!("sandbox-terminal-{ID}"), "state":"ready"
        })
        .to_string(),
        "read" => {
            calls.reads += 1;
            let attempt = arguments.nth(1).unwrap();
            let bytes: &[u8] = if calls.reads == 1 { b"" } else { OUTPUT };
            let sizes = if bytes.is_empty() {
                vec![]
            } else {
                vec![bytes.len()]
            };
            json!({"version":1, "attempt":attempt, "total_size":bytes.len(),
                   "sizes":sizes, "digest":digest(bytes)})
            .to_string()
        }
        "clean" => String::new(),
        attempt if attempt.len() == 32 => String::new(),
        _ => panic!("unexpected terminal helper action"),
    };
    HelperOutput {
        exit_code: Some(0),
        stdout,
        normal: true,
    }
}

fn request(wait: Duration) -> BackendOutputRequest {
    BackendOutputRequest {
        sandbox_provider_ref: ProviderRef::new(SANDBOX),
        terminal_provider_ref: ProviderRef::new(format!("boat-pty-v1:{ID}:42:12345:{BOOT}")),
        provider_log_path: format!("{TERMINAL_STORAGE}/{ID}.log"),
        offset: 0,
        max_bytes: 8192,
        provider_log_limit: 8192,
        wait,
    }
}
