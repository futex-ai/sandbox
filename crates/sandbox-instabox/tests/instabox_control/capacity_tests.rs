//! Account eligibility, exact unit prices, and inconsistent offers.

use sandbox_interface::{
    Error, ExactDecimal, ResourceAmount, ResourceUnit, SandboxAccountCapacity, SandboxPrice,
    SandboxPriceUnit, SandboxResources, SandboxSizeOffer,
};
use serde_json::json;

use super::support::{fixture::Fixture, wire::Reply};

#[tokio::test]
async fn account_capacity_keeps_order_exact_prices_units_and_only_selectable_sizes() {
    let fixture = Fixture::empty().await;
    fixture.reply_once(
        "GET",
        "/v1/me",
        Reply::json(
            200,
            json!({
                "userId": 1,
                "login": "fixture-user",
                "allowedSpecs": [
                    {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
                    {"vcpus": 16, "memMiB": 32768, "persistentDiskGiB": 20, "gpus": 1},
                    {"vcpus": 2, "memMiB": 4096, "persistentDiskGiB": 20, "gpus": 0},
                    {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
                    {"vcpus": 24, "memMiB": 32768, "persistentDiskGiB": 20, "gpuType": "gpu"},
                    {"vcpus": 8, "memMiB": 16384, "persistentDiskGiB": 30},
                ],
            }),
        ),
    );
    let result = fixture.backend().account_capacity().await;
    assert!(
        matches!(result, Ok(ref offers) if offers == &[
            offer("4vcpu-8192mib", 4, 8192, 20, 34, 3),
            offer("2vcpu-4096mib", 2, 4096, 20, 17, 3),
            offer("8vcpu-16384mib", 8, 16384, 30, 68, 3),
        ]),
        "{result:?}"
    );
    let requests = fixture.captured();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/v1/me");
}

#[tokio::test]
async fn account_capacity_rejects_conflicting_disk_for_the_same_size() {
    let fixture = Fixture::empty().await;
    fixture.reply_once(
        "GET",
        "/v1/me",
        Reply::json(
            200,
            json!({
                "allowedSpecs": [
                    {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20},
                    {"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 30},
                ]
            }),
        ),
    );
    let result = fixture.backend().account_capacity().await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{result:?}"
    );
}

#[tokio::test]
async fn account_capacity_rejects_missing_amounts_zero_resources_and_overflow() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    for (case, body) in [
        ("missing", json!({"userId": 1, "login": "fixture-user"})),
        (
            "zero disk",
            json!({"allowedSpecs": [{"vcpus": 2, "memMiB": 4096, "persistentDiskGiB": 0}]}),
        ),
        (
            "zero CPU",
            json!({"allowedSpecs": [{"vcpus": 0, "memMiB": 4096, "persistentDiskGiB": 20}]}),
        ),
        (
            "overflow",
            json!({"allowedSpecs": [{"vcpus": 4294967295_u64, "memMiB": 4096, "persistentDiskGiB": 20}]}),
        ),
    ] {
        fixture.reply_once("GET", "/v1/me", Reply::json(200, body));
        let result = backend.account_capacity().await;
        assert!(
            matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{case}: {result:?}"
        );
    }
}

#[tokio::test]
async fn fractional_mib_rate_retains_all_exact_decimal_digits() {
    let fixture = Fixture::empty().await;
    fixture.reply_once(
        "GET",
        "/v1/me",
        Reply::json(
            200,
            json!({
                "allowedSpecs": [{"vcpus": 1, "memMiB": 1, "persistentDiskGiB": 1}]
            }),
        ),
    );
    let result = fixture.backend().account_capacity().await;
    assert!(
        matches!(result, Ok(ref offers) if offers == &[offer("1vcpu-1mib", 1, 1, 1, 4_002_197_265_625, 15)]),
        "{result:?}"
    );
}

#[tokio::test]
async fn a_workspace_key_uses_only_the_billed_workspace_offers() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let mut response = json!({
        "userId": 1,
        "login": "fixture-user",
        "orgId": "org_billed",
        "org": {"id": "org_billed", "name": "Billed", "tier": "pro", "kind": "workspace"},
        "allowedSpecs": [{"vcpus": 8, "memMiB": 16384, "persistentDiskGiB": 30}],
    });
    fixture.reply_once("GET", "/v1/me", Reply::json(200, response.clone()));
    let result = backend.account_capacity().await;
    assert!(
        matches!(result, Ok(ref offers) if offers == &[offer("8vcpu-16384mib", 8, 16384, 30, 68, 3)]),
        "{result:?}"
    );

    response["org"]["id"] = json!("org_other");
    fixture.reply_once("GET", "/v1/me", Reply::json(200, response.clone()));
    let result = backend.account_capacity().await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{result:?}"
    );

    response.as_object_mut().unwrap().remove("org");
    fixture.reply_once("GET", "/v1/me", Reply::json(200, response));
    let result = backend.account_capacity().await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{result:?}"
    );
}

fn offer(
    name: &str,
    vcpus: u32,
    memory: u64,
    disk: u64,
    coefficient: u64,
    scale: u8,
) -> SandboxSizeOffer {
    SandboxSizeOffer {
        provider_size: name.to_owned(),
        resources: SandboxResources {
            vcpus,
            memory: ResourceAmount {
                amount: memory,
                unit: ResourceUnit::Mebibytes,
            },
            disk: ResourceAmount {
                amount: disk,
                unit: ResourceUnit::Gibibytes,
            },
        },
        hourly_price: SandboxPrice {
            amount: ExactDecimal { coefficient, scale },
            currency: "USD".to_owned(),
            unit: SandboxPriceUnit::Hour,
        },
    }
}
