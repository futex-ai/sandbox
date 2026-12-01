//! Image helper order, exact acknowledgments, and typed failures without sensitive output.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::{Error, ProviderRef, Result};
use tokio::time::{Instant, advance};
use unimock::{MockFn, Unimock, matching};

use crate::{
    BoatAdapterConfig, BoatRuntimeConventions, BoatSandboxBackend,
    config::BoatProfile,
    runtime::{api::HelperOutput, configured::BoatRuntimeMock},
};

use super::{root_command, run_helper, scrub_and_measure};

const SANDBOX: &str = "private-image-source";
const WORKLOAD: &str = "image-workload";
const BUDGET: Duration = Duration::from_secs(300);
const SECRET: &str = "private-token-in-provider-output";
const STEPS: [(&str, &str); 5] = [
    ("image_scrub_entry", "__SANDBOX_IMAGE_SCRUBBED__"),
    ("image_quiesce_entry", "__SANDBOX_IMAGE_QUIESCED__"),
    ("image_token_entry", "__SANDBOX_IMAGE_TOKEN_REMOVED__"),
    ("image_staging_entry", "__SANDBOX_IMAGE_STAGING_CLEANED__"),
    ("image_measure", "__SANDBOX_IMAGE_SIZE__=4294967297"),
];

#[tokio::test(start_paused = true)]
async fn scrub_runs_in_order_with_configured_names_and_returns_measured_size() {
    let (backend, calls) = mock(acks(STEPS.len()));
    let result = run(&backend).await.unwrap();
    assert_eq!(result, 4_294_967_297);
    let calls = calls.lock().unwrap();
    assert_order(&calls, 5);
    assert!(
        calls.iter().all(|call| call.source == calls[0].source),
        "every step must receive the same image helper source"
    );
    assert_eq!(
        calls[0].arguments,
        [
            "user",
            WORKLOAD,
            "image-helper_v2",
            "image.agent-v2",
            "/drives/me",
            "/tmp/sandbox-drive",
        ]
    );
    assert_eq!(calls[1].arguments, ["user", WORKLOAD]);
    assert_eq!(calls[2].arguments, ["user"]);
    assert_eq!(
        calls[3].arguments,
        ["user", "/home/user/.sandbox-boat", "/var/lib/sandbox-boat"]
    );
    assert!(calls[4].arguments.is_empty());
}

#[tokio::test(start_paused = true)]
async fn each_scrub_failure_stops_later_helpers_and_hides_output() {
    for (index, (name, acknowledgment)) in STEPS[..4].iter().enumerate() {
        for failure in [
            Ok(output(true, Some(49), SECRET)),
            Ok(output(false, Some(0), acknowledgment)),
            Ok(output(
                true,
                Some(0),
                &format!("{acknowledgment}\n{SECRET}"),
            )),
            Err(unavailable()),
        ] {
            let mut replies = acks(index);
            replies.push(failure);
            let (backend, calls) = mock(replies);
            let error = run(&backend).await.unwrap_err();
            assert!(
                matches!(error, Error::ImageScrubFailed),
                "{name}: {error:?}"
            );
            assert_order(&calls.lock().unwrap(), index + 1);
            assert_redacted(&error);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn measurement_rejects_partial_or_malformed_output_and_abnormal_exits() {
    for failure in [
        Ok(output(true, Some(1), STEPS[4].1)),
        Ok(output(false, Some(0), STEPS[4].1)),
        Ok(output(false, None, STEPS[4].1)),
        Ok(output(true, Some(0), "")),
        Ok(output(true, Some(0), "__SANDBOX_IMAGE_SIZE__=0")),
        Ok(output(true, Some(0), "__SANDBOX_IMAGE_SIZE__=+123")),
        Ok(output(true, Some(0), "__SANDBOX_IMAGE_SIZE__=123\n")),
        Ok(output(
            true,
            Some(0),
            "__SANDBOX_IMAGE_SIZE__=18446744073709551616",
        )),
        Ok(output(true, Some(0), &format!("{SECRET}\n{}", STEPS[4].1))),
        Err(unavailable()),
    ] {
        let mut replies = acks(4);
        replies.push(failure);
        let (backend, calls) = mock(replies);
        let error = run(&backend).await.unwrap_err();
        assert!(matches!(error, Error::ImageSizeUnavailable), "{error:?}");
        assert_order(&calls.lock().unwrap(), 5);
        assert_redacted(&error);
    }
}

#[tokio::test(start_paused = true)]
async fn helpers_use_the_remaining_budget_and_refuse_dispatch_after_expiry() {
    let (backend, calls) = mock(acks(1));
    let source = ProviderRef::new(SANDBOX);
    let deadline = Instant::now() + BUDGET;
    let command = || root_command(STEPS[0].0, &[]);

    advance(Duration::from_secs(5)).await;
    let first = run_helper(
        &backend,
        &source,
        deadline,
        command(),
        Error::ImageScrubFailed,
    )
    .await
    .unwrap();
    assert_eq!(first, STEPS[0].1);
    advance(Duration::from_secs(295)).await;
    let result = run_helper(
        &backend,
        &source,
        deadline,
        command(),
        Error::ImageScrubFailed,
    )
    .await;
    assert!(matches!(result, Err(Error::ImageScrubFailed)));
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].timeout, Duration::from_secs(295));
}

async fn run(backend: &BoatSandboxBackend) -> Result<u64> {
    scrub_and_measure(backend, &ProviderRef::new(SANDBOX)).await
}

fn conventions() -> BoatRuntimeConventions {
    BoatRuntimeConventions::default()
        .with_image_process_names("image-helper_v2", "image.agent-v2")
        .unwrap()
}

struct Call {
    sandbox: String,
    timeout: Duration,
    isolated: bool,
    redacted: bool,
    source: String,
    entry: String,
    arguments: Vec<String>,
}

fn mock(replies: Vec<Result<HelperOutput>>) -> (BoatSandboxBackend, Arc<Mutex<Vec<Call>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let captured = calls.clone();
    let queue = Mutex::new(VecDeque::from(replies));
    let runtime = Unimock::new(
        BoatRuntimeMock::trusted_helper
            .each_call(matching!(_, _, _))
            .answers_arc(Arc::new(move |_, sandbox, command, timeout| {
                let redacted = format!("{command:?}") == "TrustedHelperCommand([redacted])";
                let command = command.into_inner();
                let isolated = command
                    .starts_with("/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c '");
                let mut fields = command.split("' ").last().unwrap().split_ascii_whitespace();
                let source = fields.next().unwrap_or_default().to_owned();
                let entry = fields.next().unwrap_or_default().to_owned();
                let arguments = fields
                    .map(|arg| String::from_utf8(STANDARD.decode(arg).unwrap()).unwrap())
                    .collect();
                captured.lock().unwrap().push(Call {
                    sandbox: sandbox.as_str().to_owned(),
                    timeout,
                    isolated,
                    redacted,
                    source,
                    entry,
                    arguments,
                });
                queue
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or_else(|| Err(unavailable()))
            })),
    );
    let config = BoatAdapterConfig::new(
        "boat",
        "https://boat.invalid",
        "image-test-key",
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
    .unwrap()
    .with_workload_user(WORKLOAD)
    .unwrap()
    .with_runtime_conventions(conventions());
    (
        BoatSandboxBackend::with_clients(config, Arc::new(Unimock::new(())), Arc::new(runtime)),
        calls,
    )
}

fn unavailable() -> Error {
    Error::BackendUnavailable {
        backend_id: "boat".to_owned(),
    }
}

fn acks(count: usize) -> Vec<Result<HelperOutput>> {
    STEPS[..count]
        .iter()
        .map(|(_, acknowledgment)| Ok(output(true, Some(0), acknowledgment)))
        .collect()
}

fn output(normal: bool, exit_code: Option<i32>, stdout: &str) -> HelperOutput {
    HelperOutput {
        exit_code,
        stdout: stdout.to_owned(),
        normal,
    }
}

fn assert_order(calls: &[Call], count: usize) {
    assert_eq!(
        calls
            .iter()
            .map(|call| call.entry.as_str())
            .collect::<Vec<_>>(),
        STEPS[..count].iter().map(|step| step.0).collect::<Vec<_>>(),
    );
    for call in calls {
        assert_eq!(call.sandbox, SANDBOX);
        assert_eq!(call.timeout, BUDGET);
        assert!(call.isolated);
        assert!(call.redacted);
    }
}

fn assert_redacted(error: &Error) {
    for diagnostic in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
    ] {
        for secret in [SECRET, SANDBOX, WORKLOAD] {
            assert!(!diagnostic.contains(secret), "diagnostic exposed {secret}");
        }
    }
}
