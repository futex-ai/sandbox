//! Account and snapshot evidence for definitive create spec refusals.

use std::{sync::Arc, time::Duration};

use sandbox_instabox::{InstaboxAdapterConfig, InstaboxRuntimeConventions, InstaboxSandboxBackend};
use sandbox_interface::{
    BackendCreateSandboxRequest, Error, PlanSizeRefusalReason, ProviderRef, SandboxLifecycle,
    SandboxLifetime, SandboxSizeSelection, SandboxStartRefusal,
};
use serde_json::{Value, json};

use super::support::{
    fixture::{Fixture, profile},
    requests::create_request,
    snapshots::snapshot,
    state::{MACHINE_ID, SNAPSHOT_ID, provider_error},
    wire::Reply,
};

const PLAN: SandboxStartRefusal = SandboxStartRefusal::PlanSize {
    reason: PlanSizeRefusalReason::PlanRequired,
};
const TRIAL: SandboxStartRefusal = SandboxStartRefusal::TrialAutoStopRequired;
const ONE_SHOT: SandboxLifetime = SandboxLifetime::OneShot {
    max_lifetime: Duration::from_secs(600),
};
const SNAPSHOT_PATH: &str = "/v1/snapshots/sn_abcdefghijklmnopqrstuvwxyz";

#[tokio::test]
async fn create_spec_refusals_use_plan_facts_in_order() {
    assert_refusals([
        Case {
            name: "locked snapshot size wins over a denied one-shot lifetime",
            status: 403,
            request: request(ONE_SHOT, Some("4vcpu-8192mib"), true),
            account: account((4, 8192), false, &[1800]),
            snapshot: Some(saved_snapshot(SNAPSHOT_ID, true, (8, 16384))),
            idle_timeout: 1800,
            expected: PLAN,
        },
        Case {
            name: "the profile size must match both account size amounts",
            status: 403,
            request: request(ONE_SHOT, None, false),
            account: account((4, 4096), false, &[1800]),
            snapshot: None,
            idle_timeout: 1800,
            expected: PLAN,
        },
        Case {
            name: "a selected and allowed size leaves the one-shot refusal",
            status: 400,
            request: request(ONE_SHOT, Some("2vcpu-4096mib"), false),
            account: account((2, 4096), false, &[1800]),
            snapshot: None,
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "always-on denial with no allowedSpecs still gives the one-shot refusal",
            status: 403,
            request: request(ONE_SHOT, Some("2vcpu-4096mib"), false),
            account: Reply::json(200, json!({"alwaysOnAllowed": false})),
            snapshot: None,
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "an unlocked snapshot allows a different selected size",
            status: 400,
            request: request(ONE_SHOT, Some("4vcpu-8192mib"), true),
            account: account((4, 8192), false, &[1800]),
            snapshot: Some(saved_snapshot(SNAPSHOT_ID, false, (8, 16384))),
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "a snapshot without a sent size keeps the lifetime refusal",
            status: 400,
            request: request(ONE_SHOT, None, true),
            account: account((2, 4096), false, &[1800]),
            snapshot: Some(saved_snapshot(SNAPSHOT_ID, true, (8, 16384))),
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "the sent idle timeout is outside a single allowed choice",
            status: 400,
            request: create_request(),
            account: account((4, 8192), true, &[1800]),
            snapshot: None,
            idle_timeout: 900,
            expected: TRIAL,
        },
    ])
    .await;
}

#[tokio::test]
async fn create_spec_refusals_fall_back_to_status_when_facts_do_not_settle_them() {
    let mut other_workspace = account_body((2, 4096), true, &[1800]);
    other_workspace["orgId"] = json!("org_billed");
    other_workspace["org"] = json!({"id": "org_other"});
    assert_refusals([
        Case {
            name: "400 with a failed account read",
            status: 400,
            request: request(ONE_SHOT, None, false),
            account: unavailable(),
            snapshot: None,
            idle_timeout: 1800,
            expected: PLAN,
        },
        Case {
            name: "403 for a one-shot default template with a failed account read",
            status: 403,
            request: request(ONE_SHOT, None, false),
            account: unavailable(),
            snapshot: None,
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "403 for a one-shot sized snapshot with a failed snapshot read",
            status: 403,
            request: request(ONE_SHOT, Some("4vcpu-8192mib"), true),
            account: account((4, 8192), false, &[1800]),
            snapshot: Some(unavailable()),
            idle_timeout: 1800,
            expected: PLAN,
        },
        Case {
            name: "403 still reads the snapshot after the account read fails",
            status: 403,
            request: request(ONE_SHOT, None, true),
            account: unavailable(),
            snapshot: Some(saved_snapshot(SNAPSHOT_ID, true, (4, 8192))),
            idle_timeout: 1800,
            expected: PLAN,
        },
        Case {
            name: "403 for a one-shot template with a different sent size",
            status: 403,
            request: request(ONE_SHOT, Some("2vcpu-4096mib"), false),
            account: unavailable(),
            snapshot: None,
            idle_timeout: 1800,
            expected: PLAN,
        },
        Case {
            name: "403 falls back when the plan permits the size and always-on",
            status: 403,
            request: request(ONE_SHOT, None, false),
            account: account((4, 8192), true, &[1800]),
            snapshot: None,
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "idle timeout between the first and last allowed choices",
            status: 403,
            request: create_request(),
            account: account((4, 8192), false, &[300, 1800]),
            snapshot: None,
            idle_timeout: 900,
            expected: PLAN,
        },
        Case {
            name: "facts for the wrong billed workspace",
            status: 403,
            request: request(ONE_SHOT, None, false),
            account: Reply::json(200, other_workspace),
            snapshot: None,
            idle_timeout: 1800,
            expected: TRIAL,
        },
        Case {
            name: "snapshot reply names a different identity",
            status: 403,
            request: request(ONE_SHOT, Some("4vcpu-8192mib"), true),
            account: account((4, 8192), false, &[1800]),
            snapshot: Some(saved_snapshot(
                "sn_aaaaaaaaaaaaaaaaaaaaaaaaab",
                true,
                (4, 8192),
            )),
            idle_timeout: 1800,
            expected: PLAN,
        },
    ])
    .await;
}

struct Case {
    name: &'static str,
    status: u16,
    request: BackendCreateSandboxRequest,
    account: Reply,
    snapshot: Option<Reply>,
    idle_timeout: u32,
    expected: SandboxStartRefusal,
}

async fn assert_refusals(cases: impl IntoIterator<Item = Case>) {
    let mut mismatches = Vec::new();
    for case in cases {
        let fixture = Fixture::empty().await;
        let mut expected_calls = vec![("POST", "/v1/machines"), ("GET", "/v1/me")];
        fixture.reply_once("GET", "/v1/me", case.account);
        if let Some(snapshot) = case.snapshot {
            fixture.reply_once("GET", SNAPSHOT_PATH, snapshot);
            expected_calls.push(("GET", SNAPSHOT_PATH));
        }
        fixture.reply_once(
            "POST",
            "/v1/machines",
            provider_error(case.status, "spec_not_allowed", false, None, None),
        );
        let conventions = InstaboxRuntimeConventions::new("fixture-template")
            .unwrap()
            .with_idle_timeout_seconds(case.idle_timeout)
            .unwrap();
        let config = InstaboxAdapterConfig::new(
            "fixture-backend",
            "fixture-key",
            [("general".to_owned(), profile())].into(),
            conventions,
        )
        .unwrap()
        .with_api_origin(&fixture.origin)
        .unwrap();
        let backend = InstaboxSandboxBackend::with_clients(
            config,
            Arc::new(fixture.control(Default::default())),
        );
        let result = backend.create_sandbox(case.request).await;
        let captured = fixture.captured();
        let calls = captured
            .iter()
            .map(|call| (call.method.as_str(), call.path.as_str()))
            .collect::<Vec<_>>();
        if !matches!(&result, Err(Error::SandboxStartRefused { backend_id, refusal })
            if backend_id == "fixture-backend" && refusal == &case.expected)
            || calls != expected_calls
        {
            mismatches.push(format!(
                "{}: expected {:?} with {expected_calls:?}, got {result:?} with {calls:?}",
                case.name, case.expected
            ));
        }
        assert_eq!(fixture.machine_count(), 0, "{}", case.name);
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

fn request(
    lifetime: SandboxLifetime,
    size: Option<&str>,
    use_snapshot: bool,
) -> BackendCreateSandboxRequest {
    let mut request = create_request();
    request.lifetime = lifetime;
    request.size = size.map(|value| SandboxSizeSelection::ProviderSize(value.to_owned()));
    request.snapshot_provider_ref = use_snapshot.then(|| ProviderRef::new(SNAPSHOT_ID));
    request
}

fn account(size: (u32, u32), always_on: bool, idle_choices: &[u32]) -> Reply {
    Reply::json(200, account_body(size, always_on, idle_choices))
}

fn account_body(size: (u32, u32), always_on: bool, idle_choices: &[u32]) -> Value {
    json!({
        "userId": 1, "login": "fixture-user", "allowedSpecs": [machine_spec(size)],
        "alwaysOnAllowed": always_on, "idleChoicesSeconds": idle_choices,
    })
}

fn saved_snapshot(id: &str, size_locked: bool, size: (u32, u32)) -> Reply {
    let mut row = snapshot(id, "saved-template", MACHINE_ID, "ready");
    row["sizeLocked"] = json!(size_locked);
    row["defaultSpec"] = machine_spec(size);
    Reply::json(200, row)
}

fn machine_spec((vcpus, mem_mib): (u32, u32)) -> Value {
    json!({"vcpus": vcpus, "memMiB": mem_mib, "persistentDiskGiB": 20})
}

fn unavailable() -> Reply {
    provider_error(503, "host_unavailable", true, None, None)
}
