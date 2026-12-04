//! Ordered cleanup, exact results, and virtual-time budget checks.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sandbox_interface::{Error, ProviderRef};
use serde_json::json;
use tokio::time::{Instant, advance};

use crate::{InstaboxAdapterError, InstaboxSandboxBackend};

use super::{
    Arguments,
    image_scrub_support::{
        BUDGET, Call, MACHINE, SECRET, STEPS, assert_calls, config, control, encode, fixture, reply,
    },
    run_helper, scrub_and_measure,
};

#[tokio::test(start_paused = true)]
async fn image_scrub_uses_gate_controller_and_configured_arguments_in_order() {
    let (backend, calls) = fixture(None, None);
    let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
    assert!(matches!(result, Ok(4_294_967_319)), "{result:?}");
    let calls = calls.lock().unwrap();
    let executions = assert_calls(&calls, 7);
    let expected: [&[&str]; 7] = [
        &[
            "fixture-controller",
            "sandbox-workload",
            "image-helper_v2",
            "image.agent-v2",
            "/drives/me",
            "/tmp/sandbox-drive",
        ],
        &["fixture-controller", "sandbox-workload"],
        &["/data/.sandbox-instabox", "ports"],
        &[
            "fixture-controller",
            "sandbox-workload",
            "/run/instabox-port/agent.json",
        ],
        &["/data/swapfile", "/proc/swaps", "/usr/sbin/swapoff"],
        &[
            "fixture-controller",
            "/data/home/.sandbox-instabox",
            "/data/.sandbox-instabox",
        ],
        &["/", "/data"],
    ];
    for (exec, expected) in executions.iter().zip(expected) {
        assert_eq!(exec.arguments, expected, "{}", exec.entry);
        assert_eq!(exec.request.timeout, BUDGET);
    }
}

#[tokio::test(start_paused = true)]
async fn image_scrub_failures_stop_at_the_failed_step_and_hide_output() {
    for (attempt, &(entry, ack)) in STEPS[..6].iter().enumerate() {
        let defects = [
            ("exitCode", json!(49)),
            ("signal", json!(SECRET)),
            ("timedOut", json!(true)),
            ("stderr", json!(SECRET)),
            ("truncated", json!(true)),
            ("stdout", json!(format!("{ack}\n{SECRET}"))),
        ];
        let failures = defects
            .into_iter()
            .map(|(defect, value)| {
                let mut invalid = reply(ack);
                invalid[defect] = value;
                (defect, Ok(encode(invalid)))
            })
            .chain([
                ("transport", Err(InstaboxAdapterError::DeliveryAmbiguous)),
                ("decode", Ok(SECRET.as_bytes().to_vec())),
            ]);
        for (defect, failure) in failures {
            let (backend, calls) = fixture(Some((entry, failure)), None);
            let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
            assert!(
                matches!(result, Err(Error::ImageScrubFailed)),
                "{entry} {defect}: {result:?}"
            );
            assert_calls(&calls.lock().unwrap(), attempt + 1);
            assert_redacted(&result.unwrap_err());
        }
    }

    let (backend, calls) = fixture(None, Some(1));
    let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
    assert_stopped_at_gate(&calls.lock().unwrap(), 1);
    assert!(matches!(result, Err(Error::ImageScrubFailed)), "{result:?}");
}

#[tokio::test(start_paused = true)]
async fn image_measurement_refuses_malformed_sizes_and_unsuccessful_execs() {
    let (entry, size) = STEPS[6];
    let mut nonzero_exit = reply(size);
    nonzero_exit["exitCode"] = json!(1);
    let mut abnormal_exit = reply(size);
    abnormal_exit["signal"] = json!("SIGKILL");
    let stdout = [
        "",
        "__SANDBOX_IMAGE_SIZE__=0",
        "__SANDBOX_IMAGE_SIZE__=+123",
        "__SANDBOX_IMAGE_SIZE__=123\n",
        "__SANDBOX_IMAGE_SIZE__=18446744073709551616",
        "__SANDBOX_IMAGE_SIZE__=123 private-provider-output",
    ];
    let failures = stdout
        .into_iter()
        .map(|out| (out, Ok(encode(reply(out)))))
        .chain([
            ("nonzero exit", Ok(encode(nonzero_exit))),
            ("abnormal exit", Ok(encode(abnormal_exit))),
            ("transport", Err(InstaboxAdapterError::InvalidResponse)),
        ]);
    for (defect, failure) in failures {
        let (backend, calls) = fixture(Some((entry, failure)), None);
        let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
        assert!(
            matches!(result, Err(Error::ImageSizeUnavailable)),
            "{defect}: {result:?}"
        );
        assert_calls(&calls.lock().unwrap(), 7);
        assert_redacted(&result.unwrap_err());
    }

    let (backend, calls) = fixture(None, Some(6));
    let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
    assert_stopped_at_gate(&calls.lock().unwrap(), 6);
    assert!(
        matches!(result, Err(Error::ImageSizeUnavailable)),
        "{result:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn image_helpers_send_the_remaining_budget_and_refuse_an_expired_dispatch() {
    let (backend, calls) = fixture(None, None);
    let source = ProviderRef::new(MACHINE);
    let deadline = Instant::now() + BUDGET;
    let step = || {
        run_helper(
            &backend,
            &source,
            deadline,
            STEPS[0].0,
            Arguments::Exact(&[]),
            Error::ImageScrubFailed,
        )
    };
    advance(Duration::from_secs(5)).await;
    let first = step().await;
    assert!(
        matches!(first, Ok(ref output) if output.normal_stdout() == Some(STEPS[0].1)),
        "{first:?}"
    );
    advance(Duration::from_secs(295)).await;
    let expired = step().await;
    assert!(
        matches!(expired, Err(Error::ImageScrubFailed)),
        "{expired:?}"
    );
    let calls = calls.lock().unwrap();
    let executions = assert_calls(&calls, 1);
    assert_eq!(executions[0].request.timeout, Duration::from_secs(295));
}

#[tokio::test(start_paused = true)]
async fn image_scrub_reports_its_typed_failure_without_a_runtime_transport() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let backend =
        InstaboxSandboxBackend::with_clients(config(), Arc::new(control(calls.clone(), None)));
    let result = scrub_and_measure(&backend, &ProviderRef::new(MACHINE)).await;
    assert!(matches!(result, Err(Error::ImageScrubFailed)), "{result:?}");
    assert!(matches!(calls.lock().unwrap().as_slice(), [Call::Read(id)] if id == MACHINE));
}

fn assert_stopped_at_gate(calls: &[Call], completed: usize) {
    let (last, previous) = calls.split_last().unwrap();
    assert_calls(previous, completed);
    assert!(matches!(last, Call::Read(id) if id == MACHINE));
}

fn assert_redacted(error: &Error) {
    for text in [
        error.to_string(),
        format!("{error:?}"),
        format!("{error:#?}"),
    ] {
        assert!(!text.contains(SECRET));
        assert!(!text.contains(MACHINE));
    }
}
