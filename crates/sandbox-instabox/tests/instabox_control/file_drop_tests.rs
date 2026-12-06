//! File cleanup after the caller drops a request with a held provider reply.

use std::time::Duration;

use sandbox_interface::SandboxFiles;
use sandbox_runtime_assets::trusted_runtime::{exit_codes, staged::CHUNK_BYTES};
use tokio::{sync::Notify, time::timeout};

use super::{
    file_tests::{read, write},
    support::{fixture::Fixture, state::MACHINE_ID, wire::ReplyHold},
};

async fn signaled(signal: &Notify) {
    timeout(Duration::from_secs(5), signal.notified())
        .await
        .unwrap();
}

#[tokio::test]
async fn dropping_a_read_waits_for_the_download_then_cleans_without_downloading_more() {
    let fixture = Fixture::start().await;
    let hold = ReplyHold::default();
    let cleaned = fixture.runtime(|state| {
        state.files.contents.insert(
            (
                MACHINE_ID.to_owned(),
                "/workspace".to_owned(),
                "file".to_owned(),
            ),
            vec![7; CHUNK_BYTES + 1],
        );
        state.files.download_hold = Some(hold.clone());
        state.cleaned.clone()
    });
    let backend = fixture.backend();
    let caller = tokio::spawn(async move { backend.read_file(read(CHUNK_BYTES + 1, 0)).await });
    signaled(&hold.received).await;
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    assert_eq!(
        fixture.runtime(|state| state.actions.clone()),
        ["bootstrap", "read"]
    );
    hold.resume.notify_one();
    signaled(&cleaned).await;
    fixture.runtime(|state| {
        assert_eq!(state.actions, ["bootstrap", "read", "clean"]);
        assert_eq!(state.active_attempts(), 0);
    });
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|request| request.path.contains("/files/content?"))
            .count(),
        1
    );
}

#[tokio::test]
async fn dropping_a_write_waits_for_the_upload_then_cleans_without_uploading_more() {
    let fixture = Fixture::start().await;
    let hold = ReplyHold::default();
    let cleaned = fixture.runtime(|state| {
        state.files.upload_hold = Some(hold.clone());
        state.cleaned.clone()
    });
    let backend = fixture.backend();
    let caller =
        tokio::spawn(async move { backend.write_file(write(vec![7; CHUNK_BYTES + 1])).await });
    signaled(&hold.received).await;
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    assert_eq!(
        fixture.runtime(|state| state.actions.clone()),
        ["bootstrap"]
    );
    hold.resume.notify_one();
    signaled(&cleaned).await;
    fixture.runtime(|state| {
        assert_eq!(state.actions, ["bootstrap", "reconcile-resolved", "clean"]);
        assert_eq!(state.active_attempts(), 0);
        assert!(state.files.fences.is_empty());
        assert!(state.files.contents.is_empty());
    });
    assert_eq!(
        fixture
            .captured()
            .iter()
            .filter(|request| request.method == "PUT")
            .count(),
        1
    );
}

#[tokio::test]
async fn dropping_a_write_waits_for_the_writer_then_resolves_its_outcome() {
    for ambiguous in [false, true] {
        let fixture = Fixture::start().await;
        let hold = ReplyHold::default();
        let cleaned = fixture.runtime(|state| {
            state.files.write_hold = Some(hold.clone());
            if ambiguous {
                state.files.write_exit = Some(exit_codes::FAILED);
                state.files.write_committed = true;
            }
            state.cleaned.clone()
        });
        let backend = fixture.backend();
        let caller =
            tokio::spawn(async move { backend.write_file(write(b"contents".to_vec())).await });
        signaled(&hold.received).await;
        caller.abort();
        assert!(caller.await.unwrap_err().is_cancelled());
        let mut expected = vec!["bootstrap", "assemble stdin", "write"];
        assert_eq!(fixture.runtime(|state| state.actions.clone()), expected);
        hold.resume.notify_one();
        signaled(&cleaned).await;
        if ambiguous {
            expected.push("reconcile");
        }
        expected.push("clean");
        fixture.runtime(|state| {
            assert_eq!(state.actions, expected);
            assert_eq!(state.active_attempts(), 0);
            assert_eq!(state.files.fences.len(), usize::from(ambiguous));
            assert_eq!(state.files.contents.values().next().unwrap(), b"contents");
        });
    }
}
