//! Rejects conflicting lifetime evidence and permits Boat's stream TTL update.

use sandbox_boat::control::{api::BoatControlApi, types::BoatUpdateSandboxRequest};
use sandbox_interface::{Error, SandboxLifecycle, SandboxLifetime, SandboxState};
use serde_json::{Value, json};

use super::support::{fixture::Fixture, requests};

#[tokio::test]
async fn idle_recovery_checks_lifetime_snapshots_and_the_possible_ttl_range() {
    let fixture = Fixture::start().await;
    let mut request = requests::create();
    request.lifetime = SandboxLifetime::IdleAutoPause;
    let created = fixture
        .backend
        .create_sandbox(request.clone())
        .await
        .unwrap();
    let id = created.provider_ref.as_str();
    let recovered = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap();
    assert_eq!(recovered, Some(created.clone()));

    fixture
        .control(Default::default())
        .update_sandbox(id, BoatUpdateSandboxRequest { ttl_seconds: 3_600 })
        .await
        .unwrap();
    let recovered = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap();
    assert_eq!(recovered, Some(created.clone()));

    let original = fixture.state.lock().unwrap().sandboxes[id].clone();
    for (field, wrong) in [
        ("/labels/sandbox.lifetime", json!("one_shot")),
        ("/labels/sandbox.lifetime", json!("unknown")),
        ("/labels/sandbox.ttl", json!("900")),
        ("/snapshots", json!(false)),
        ("/snapshots", Value::Null),
        ("/ttlSeconds", json!(899)),
        ("/ttlSeconds", json!(3_601)),
        ("/ttlSeconds", Value::Null),
    ] {
        let mut row = original.clone();
        if field == "/labels/sandbox.ttl" {
            row["labels"]["sandbox.ttl"] = wrong.clone();
        } else {
            *row.pointer_mut(field).unwrap() = wrong.clone();
        }
        fixture
            .state
            .lock()
            .unwrap()
            .sandboxes
            .insert(id.to_owned(), row);
        assert!(
            matches!(
                fixture
                    .backend
                    .recover_sandbox_create(request.clone())
                    .await,
                Err(Error::Internal(_))
            ),
            "{field} = {wrong}"
        );
    }
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|request| request.method == "POST")
            .count(),
        1
    );
}

#[tokio::test]
async fn one_shot_recovery_tolerates_missing_snapshots_but_rejects_enabled_snapshots() {
    let fixture = Fixture::start().await;
    let request = requests::create();
    let created = fixture
        .backend
        .create_sandbox(request.clone())
        .await
        .unwrap();
    let id = created.provider_ref.as_str();
    let recovered = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap();
    assert_eq!(recovered, Some(created.clone()));
    fixture
        .state
        .lock()
        .unwrap()
        .sandboxes
        .get_mut(id)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("snapshots");
    let recovered = fixture
        .backend
        .recover_sandbox_create(request.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.provider_ref, created.provider_ref);
    assert_eq!(recovered.state, SandboxState::Ready);
    fixture.state.lock().unwrap().sandboxes.get_mut(id).unwrap()["snapshots"] = json!(true);
    assert!(matches!(
        fixture.backend.recover_sandbox_create(request).await,
        Err(Error::Internal(_))
    ));
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|request| request.method == "POST")
            .count(),
        1
    );
}
