//! Trusted file reconciliation results exercised through the TLS fake.

use sandbox_interface::{Error, FILE_TRANSFER_MAX_BYTES, ResourceKind, SandboxFiles};
use sandbox_runtime_assets::trusted_runtime::exit_codes;

use super::{
    file_tests::write,
    support::{fixture::Fixture, settle::cleans},
};

#[tokio::test]
async fn definitive_writer_exits_use_resolved_reconciliation_and_keep_their_typed_error() {
    for code in [
        exit_codes::INVALID_ROOT,
        exit_codes::NOT_REGULAR,
        exit_codes::TOO_LARGE,
        exit_codes::INVALID_PATH,
        exit_codes::WRITE_REVOKED,
        exit_codes::STAGED_PAYLOAD_INVALID,
    ] {
        let fixture = Fixture::start().await;
        fixture.runtime(|state| state.files.write_exit = Some(code));
        let error = fixture
            .backend()
            .write_file(write(b"contents".to_vec()))
            .await
            .unwrap_err();
        assert!(
            matches!(
                (code, error),
                (
                    exit_codes::INVALID_ROOT,
                    Error::InvalidFilePath { field: "root" }
                ) | (
                    exit_codes::INVALID_PATH,
                    Error::InvalidFilePath { field: "path" }
                ) | (exit_codes::NOT_REGULAR, Error::FileNotRegular)
                    | (
                        exit_codes::TOO_LARGE,
                        Error::FileTooLarge {
                            limit: FILE_TRANSFER_MAX_BYTES
                        }
                    )
                    | (
                        exit_codes::WRITE_REVOKED | exit_codes::STAGED_PAYLOAD_INVALID,
                        Error::BackendUnavailable { .. }
                    )
            ),
            "exit code {code}"
        );
        cleans(&fixture, 1).await;
        fixture.runtime(|state| {
            assert_eq!(
                state.actions,
                [
                    "bootstrap",
                    "assemble stdin",
                    "write",
                    "reconcile-resolved",
                    "clean"
                ]
            );
            assert_eq!(state.active_attempts(), 0);
            assert!(state.files.fences.is_empty());
        });
    }
}

#[tokio::test]
async fn unknown_writer_exit_uses_reconcile_and_accepts_only_a_proven_commit_or_revocation() {
    for committed in [true, false] {
        let fixture = Fixture::start().await;
        fixture.runtime(|state| {
            state.files.write_exit = Some(exit_codes::FAILED);
            state.files.write_committed = committed;
        });
        let result = fixture
            .backend()
            .write_file(write(b"contents".to_vec()))
            .await;
        if committed {
            assert!(matches!(result, Ok(())));
        } else {
            assert!(matches!(result, Err(Error::BackendUnavailable { .. })));
        }
        cleans(&fixture, 1).await;
        fixture.runtime(|state| {
            assert_eq!(
                state.actions,
                ["bootstrap", "assemble stdin", "write", "reconcile", "clean"]
            );
            assert_eq!(state.active_attempts(), 0);
            assert_eq!(state.files.fences.len(), 1);
            assert_eq!(state.files.contents.len(), usize::from(committed));
        });
    }
}

#[tokio::test]
async fn failed_reconciliation_preserves_the_fence_and_reports_an_unconfirmed_write() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| {
        state.files.write_exit = Some(exit_codes::FAILED);
        state.files.cleanup_failure = true;
    });
    assert!(matches!(
        fixture
            .backend()
            .write_file(write(b"contents".to_vec()))
            .await,
        Err(Error::FileWriteUnconfirmed)
    ));
    fixture.runtime(|state| {
        assert_eq!(
            state.actions,
            ["bootstrap", "assemble stdin", "write", "reconcile"]
        );
        assert_eq!(state.active_attempts(), 1);
        assert_eq!(state.files.fences.len(), 1);
    });
}

#[tokio::test]
async fn failed_cleanup_does_not_hide_a_definitive_writer_rejection() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| {
        state.files.write_exit = Some(exit_codes::NOT_REGULAR);
        state.files.cleanup_failure = true;
    });
    assert!(matches!(
        fixture
            .backend()
            .write_file(write(b"contents".to_vec()))
            .await,
        Err(Error::FileNotRegular)
    ));
    cleans(&fixture, 1).await;
    fixture.runtime(|state| {
        assert_eq!(
            state.actions,
            [
                "bootstrap",
                "assemble stdin",
                "write",
                "reconcile-resolved",
                "clean"
            ]
        );
        assert_eq!(state.active_attempts(), 0);
        assert_eq!(state.files.fences.len(), 1);
    });
}

#[tokio::test]
async fn provider_refusal_before_writer_start_keeps_its_error_even_when_cleanup_is_refused() {
    for refusal in [
        (400, "bad_request"),
        (401, "revoked_key"),
        (403, "missing_scope"),
        (404, "not_found"),
        (409, "machine_not_running"),
        (429, "quota_exceeded"),
    ] {
        let fixture = Fixture::start().await;
        fixture.runtime(|state| {
            state.files.write_refusal = Some(refusal);
            state.files.cleanup_refusal = Some(refusal);
        });
        let result = fixture
            .backend()
            .write_file(write(b"contents".to_vec()))
            .await;
        assert!(
            matches!(
                (refusal.0, &result),
                (400, Err(Error::Internal(_)))
                    | (
                        404,
                        Err(Error::NotFound {
                            resource: ResourceKind::Sandbox
                        })
                    )
                    | (401 | 403 | 409 | 429, Err(Error::BackendUnavailable { .. }))
            ),
            "{refusal:?}: {result:?}"
        );
        cleans(&fixture, 1).await;
        fixture.runtime(|state| {
            assert_eq!(
                state.actions,
                [
                    "bootstrap",
                    "assemble stdin",
                    "write",
                    "reconcile-resolved",
                    "clean"
                ]
            );
            assert!(state.files.contents.is_empty());
        });
    }
}
