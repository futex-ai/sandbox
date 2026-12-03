//! Recover-only reconciliation checks complete provider identity.

use sandbox_interface::{
    BackendCreateSandboxRequest, BackendSandbox, Error, ProviderRef, SandboxLifecycle, SandboxState,
};
use serde_json::json;

use super::support::{
    fixture::Fixture,
    requests::{CREATE_NAME_PATH, CREATED_ID, OTHER_ID, RECOVERY_LIST_PATH, create_request},
    snapshots::snapshot,
    state::{MACHINE_ID, SNAPSHOT_ID},
    wire::{Body, Reply},
};

#[tokio::test]
async fn duplicate_name_and_lost_create_response_recover_one_machine_without_replay() {
    for duplicate in [true, false] {
        let fixture = if duplicate {
            with_machine().await
        } else {
            Fixture::empty().await
        };
        let backend = fixture.backend();
        let before = fixture.captured().len();
        if !duplicate {
            fixture.replace_create_reply(Reply {
                status: 202,
                headers: Vec::new(),
                body: Body::Incomplete {
                    declared_length: 22,
                    prefix: b"{".to_vec(),
                    stalled: None,
                },
            });
        }
        let request = create_request();
        let created = backend.create_sandbox(request.clone()).await;
        assert!(
            matches!(created, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
            "{created:?}"
        );
        let recovered = backend.recover_sandbox_create(request).await;
        assert!(
            matches!(recovered, Ok(Some(ref sandbox)) if sandbox == &ready()),
            "{recovered:?}"
        );
        let captured = fixture.captured();
        let calls = captured[before..]
            .iter()
            .map(|row| (row.method.as_str(), row.path.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            calls,
            [
                ("POST", "/v1/machines"),
                ("GET", RECOVERY_LIST_PATH),
                ("GET", CREATE_NAME_PATH)
            ]
        );
        assert_eq!(fixture.machine_count(), 1);
    }
}

#[tokio::test]
async fn recovery_adopts_name_read_when_inventory_has_no_candidate() {
    let fixture = Fixture::empty().await;
    let backend = fixture.backend();
    let request = create_request();
    let create = backend.create_sandbox(request.clone()).await;
    assert!(
        matches!(create, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID),
        "{create:?}"
    );
    fixture.reply_once(
        "GET",
        RECOVERY_LIST_PATH,
        Reply::json(200, json!({"machines": [], "nextCursor": null})),
    );
    let result = backend.recover_sandbox_create(request).await;
    assert!(
        matches!(result, Ok(Some(ref sandbox)) if sandbox == &ready()),
        "{result:?}"
    );
    assert_eq!(fixture.captured()[2].path, CREATE_NAME_PATH);
}

#[tokio::test]
async fn recovery_refuses_two_distinct_machine_identities() {
    let fixture = with_machine().await;
    let mut duplicate = fixture.machine(CREATED_ID);
    duplicate["id"] = json!(OTHER_ID);
    fixture.put_machine(duplicate);
    let result = fixture
        .backend()
        .recover_sandbox_create(create_request())
        .await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_refuses_conflicting_metadata_name_or_vault() {
    let fixture = with_machine().await;
    let original = fixture.machine(CREATED_ID);
    for (case, field, replacement) in [
        ("name", "/name", json!("different-name")),
        ("vault", "/vault", json!(true)),
        (
            "label",
            "/metadata/sandbox.workspace",
            json!("different-owner"),
        ),
    ] {
        let mut conflict = original.clone();
        *conflict.pointer_mut(field).unwrap() = replacement;
        fixture.put_machine(conflict);
        let result = fixture
            .backend()
            .recover_sandbox_create(create_request())
            .await;
        assert!(
            matches!(result, Err(Error::Internal(_))),
            "{case}: {result:?}"
        );
    }
}

#[tokio::test]
async fn recovery_refuses_conflicting_reads_of_the_same_machine() {
    let fixture = with_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict["metadata"]["sandbox.profile"] = json!("other-profile");
    fixture.reply_once(
        "GET",
        RECOVERY_LIST_PATH,
        Reply::json(
            200,
            json!({
                "machines": [conflict], "nextCursor": null,
            }),
        ),
    );
    let result = fixture
        .backend()
        .recover_sandbox_create(create_request())
        .await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_refuses_a_different_reported_snapshot_source() {
    let (fixture, request) = with_restored_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict["snapshot"]["id"] = json!("sn_aaaaaaaaaaaaaaaaaaaaaaaaac");
    fixture.reply_once(
        "GET",
        RECOVERY_LIST_PATH,
        Reply::json(200, json!({"machines": [conflict], "nextCursor": null})),
    );
    let result = fixture.backend().recover_sandbox_create(request).await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_refuses_a_restore_with_no_reported_snapshot_source() {
    let (fixture, request) = with_restored_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict.as_object_mut().unwrap().remove("snapshot");
    fixture.put_machine(conflict);
    let result = fixture.backend().recover_sandbox_create(request).await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_refuses_a_template_machine_with_a_reported_snapshot_source() {
    let fixture = with_machine().await;
    let mut conflict = fixture.machine(CREATED_ID);
    conflict["snapshot"] = json!({"id": SNAPSHOT_ID});
    fixture.put_machine(conflict);
    let result = fixture
        .backend()
        .recover_sandbox_create(create_request())
        .await;
    assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
}

#[tokio::test]
async fn recovery_can_retry_when_the_reported_snapshot_id_is_malformed() {
    let (fixture, request) = with_restored_machine().await;
    let mut malformed = fixture.machine(CREATED_ID);
    malformed["snapshot"]["id"] = json!("sn_too-short");
    fixture.put_machine(malformed);
    let result = fixture.backend().recover_sandbox_create(request).await;
    assert!(
        matches!(result, Err(Error::BackendUnavailable { ref backend_id }) if backend_id == "fixture-backend"),
        "{result:?}"
    );
}

#[tokio::test]
async fn recovery_refuses_a_machine_with_a_different_reported_size() {
    let fixture = with_machine().await;
    let original = fixture.machine(CREATED_ID);
    let backend = fixture.backend();
    for (field, value) in [("vcpus", 8), ("memMiB", 16384)] {
        let mut conflict = original.clone();
        conflict["spec"][field] = json!(value);
        fixture.put_machine(conflict);
        let result = backend.recover_sandbox_create(create_request()).await;
        assert!(
            matches!(result, Err(Error::Internal(_))),
            "{field}: {result:?}"
        );
    }
}

#[tokio::test]
async fn recovery_rejects_a_correlated_machine_with_a_network_policy() {
    let fixture = with_machine().await;
    let mut restricted = fixture.machine(CREATED_ID);
    restricted["networkPolicy"] = json!({"outbound": "restricted"});
    fixture.put_machine(restricted);
    let result = fixture
        .backend()
        .recover_sandbox_create(create_request())
        .await;
    assert!(
        matches!(result, Err(Error::SandboxNetworkPolicyMismatch)),
        "{result:?}"
    );
}

async fn with_machine() -> Fixture {
    let fixture = Fixture::empty().await;
    let result = fixture.backend().create_sandbox(create_request()).await;
    assert!(
        matches!(result, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID),
        "{result:?}"
    );
    fixture
}

async fn with_restored_machine() -> (Fixture, BackendCreateSandboxRequest) {
    let fixture = Fixture::empty().await;
    fixture.put_snapshot(snapshot(SNAPSHOT_ID, "saved-template", MACHINE_ID, "ready"));
    let mut request = create_request();
    request.snapshot_provider_ref = Some(ProviderRef::new(SNAPSHOT_ID));
    let result = fixture.backend().create_sandbox(request.clone()).await;
    assert!(
        matches!(result, Ok(ref sandbox) if sandbox.provider_ref.as_str() == CREATED_ID),
        "{result:?}"
    );
    (fixture, request)
}

fn ready() -> BackendSandbox {
    BackendSandbox {
        provider_ref: ProviderRef::new(CREATED_ID),
        state: SandboxState::Ready,
    }
}
