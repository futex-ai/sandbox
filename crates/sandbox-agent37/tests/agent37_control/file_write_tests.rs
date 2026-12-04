//! Named file writes, private reconciliation, and safe file diagnostics.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{
    BillingRefusalReason, Error, SandboxFiles, SandboxLifetime, SandboxStartRefusal,
    WriteFileRequest,
};
use serde_json::json;
use tokio::{sync::Notify, time::advance};

use super::{
    file_tests::write,
    support::{Action, Fault, Fixture, Reply, create_request, manual_time},
};

#[tokio::test]
async fn file_lost_writer_reply_resends_the_same_name_and_body() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture
        .server
        .runtime_fault(Action::Write, Fault::LostResult);
    fixture
        .backend
        .write_file(write(&reference, b"payload".to_vec()))
        .await
        .unwrap();
    let actions = fixture.server.runtime_actions();
    assert_eq!(
        actions
            .iter()
            .filter(|&&action| action == Action::Write)
            .count(),
        1
    );
    let calls = fixture.server.runtime_calls();
    let requests: Vec<_> = fixture
        .server
        .requests()
        .into_iter()
        .filter(|request| request.path.ends_with("/exec"))
        .zip(calls)
        .filter_map(|(request, action)| (action == Action::Write).then_some(request))
        .collect();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].body["name"], requests[1].body["name"]);
    assert!(requests[0].raw_body == requests[1].raw_body);
    assert!(!actions.contains(&Action::Reconcile));
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_uncertain_write_fences_the_attempt_after_the_resend_window() {
    manual_time(async {
        let fixture = Fixture::start().await;
        let reference = fixture.running().await;
        fixture
            .server
            .runtime_fault(Action::Write, Fault::Repeat(Reply::error(504, "try_again")));
        let write = fixture
            .backend
            .write_file(write(&reference, b"payload".to_vec()));
        let clock = async {
            fixture.server.wait_action(Action::Write, 1).await;
            advance(Duration::from_secs(300)).await;
        };
        let (result, ()) = tokio::join!(write, clock);
        assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
        let calls = fixture.server.runtime_calls();
        assert_eq!(
            calls
                .iter()
                .filter(|&&action| action == Action::Write)
                .count(),
            1
        );
        assert!(calls.ends_with(&[Action::Write, Action::Reconcile, Action::Clean]));
        assert_eq!(fixture.server.file_state(), (0, 1));
    })
    .await;
}

#[tokio::test]
async fn file_write_keeps_billing_refusal_when_the_writer_never_ran() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    for action in [Action::Write, Action::Reconcile] {
        fixture.server.runtime_fault(
            action,
            Fault::Reply(Reply::error(402, "instance_suspended")),
        );
    }
    let result = fixture
        .backend
        .write_file(write(&reference, b"payload".to_vec()))
        .await;
    assert!(
        matches!(
            result,
            Err(Error::SandboxStartRefused {
                refusal: SandboxStartRefusal::Billing {
                    reason: BillingRefusalReason::BillingRequired
                },
                ..
            })
        ),
        "{result:?}"
    );
    assert!(
        fixture
            .server
            .runtime_calls()
            .ends_with(&[Action::Write, Action::Clean])
    );
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_ambiguous_writer_exit_reconciles_the_exact_replacement() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture
        .server
        .runtime_fault(Action::Write, Fault::After(exit_reply(137, "")));
    fixture
        .backend
        .write_file(write(&reference, b"payload".to_vec()))
        .await
        .unwrap();
    assert!(fixture.server.runtime_actions().ends_with(&[
        Action::Write,
        Action::Reconcile,
        Action::Clean
    ]));
    assert_eq!(fixture.server.file_state(), (0, 1));
    fixture
        .server
        .runtime_fault(Action::Write, Fault::FileWrongAction);
    let result = fixture
        .backend
        .write_file(write(&reference, b"second payload".to_vec()))
        .await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    assert_eq!(fixture.server.file_state(), (0, 2));
}

#[tokio::test]
async fn file_unproven_write_returns_unconfirmed_and_keeps_diagnostics_private() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    let mut request = write(&reference, b"private-payload".to_vec());
    request.root = "/private-root".to_owned();
    request.path = "private-path".to_owned();
    let private = [
        "/private-root",
        "private-path",
        "private-payload",
        reference.as_str(),
    ];
    let create = create_request(SandboxLifetime::IdleAutoPause);
    let public = WriteFileRequest {
        lifecycle_operation_id: Some(create.operation_id),
        owner: create.owner,
        sandbox_id: create.sandbox_id,
        root: request.root.clone(),
        path: request.path.clone(),
        bytes: request.bytes.clone(),
    };
    let injected = private.join(" ");
    for action in [Action::Write, Action::Reconcile] {
        fixture
            .server
            .runtime_fault(action, Fault::Reply(exit_reply(0, &injected)));
    }
    let backend_debug = format!("{request:?}");
    let error = fixture.backend.write_file(request).await.unwrap_err();
    assert!(matches!(error, Error::FileWriteUnconfirmed));
    assert_eq!(backend_debug, "BackendWriteFileRequest { input_bytes: 15 }");
    assert!(format!("{public:?}").contains("input_bytes: 15"));
    for diagnostic in [
        backend_debug,
        format!("{public:?}"),
        format!("{error:?}"),
        error.to_string(),
    ] {
        assert!(private.iter().all(|value| !diagnostic.contains(value)));
    }
    assert_eq!(fixture.server.file_state(), (1, 0));
}

#[tokio::test]
async fn file_precommit_failures_clear_staging_and_preserve_typed_rejection() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture
        .server
        .runtime_fault(Action::FileUpload, Fault::Reply(exit_reply(51, "")));
    let result = fixture
        .backend
        .write_file(write(&reference, b"bad upload".to_vec()))
        .await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    assert_eq!(fixture.server.file_state(), (0, 0));
    assert!(!fixture.server.runtime_calls().contains(&Action::Write));

    fixture
        .server
        .runtime_fault(Action::Assemble, Fault::FileCode(51));
    let result = fixture
        .backend
        .write_file(write(&reference, b"bad digest".to_vec()))
        .await;
    assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
    assert_eq!(fixture.server.file_state(), (0, 0));
    assert!(!fixture.server.runtime_calls().contains(&Action::Write));

    fixture
        .server
        .runtime_fault(Action::Write, Fault::FileCode(46));
    let result = fixture
        .backend
        .write_file(write(&reference, Vec::new()))
        .await;
    assert!(matches!(result, Err(Error::FileNotRegular)));
    assert!(!fixture.server.runtime_calls().contains(&Action::Reconcile));
    assert_eq!(fixture.server.file_state(), (0, 0));
}

#[tokio::test]
async fn file_cancelled_writer_is_reconciled_before_attempt_cleanup() {
    let fixture = Fixture::start().await;
    let reference = fixture.running().await;
    fixture.server.runtime_fault(
        Action::Write,
        Fault::Reply(exit_reply(0, "").after(Some(Arc::new(Notify::new())))),
    );
    let result = tokio::select! {
        result = fixture.backend.write_file(write(&reference, b"payload".to_vec())) => Some(result),
        () = fixture.server.wait_action(Action::Write, 1) => None,
    };
    assert!(result.is_none());
    tokio::time::timeout(
        Duration::from_secs(15),
        fixture.server.wait_action(Action::Clean, 1),
    )
    .await
    .unwrap();
    assert!(fixture.server.runtime_calls().ends_with(&[
        Action::Write,
        Action::Reconcile,
        Action::Clean
    ]));
    assert_eq!(fixture.server.file_state(), (0, 1));
}

fn exit_reply(exit_code: i32, stderr: &str) -> Reply {
    Reply::json(
        200,
        json!({"exit_code":exit_code, "stdout":"", "stderr":stderr, "truncated":false}),
    )
}
