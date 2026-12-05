//! File results that return while the trailing staging clean is stalled.

use std::{
    future::{Future, ready},
    pin::pin,
    time::Duration,
};

use sandbox_interface::SandboxFiles;
use tokio::time::timeout;

use super::{
    file_tests::{read, write},
    support::{fixture::Fixture, state::MACHINE_ID, wire::ReplyHold},
};

/// Holds the next clean reply and returns the call result once that clean is held.
async fn with_held_clean<T>(fixture: &Fixture, call: impl Future<Output = T>) -> T {
    let hold = ReplyHold::default();
    fixture.runtime(|state| state.cleanup_hold = Some(hold.clone()));
    let mut call = pin!(call);
    let settled = async {
        tokio::select! {
            result = call.as_mut() => {
                hold.received.notified().await;
                result
            }
            () = hold.received.notified() => tokio::select! {
                biased;
                result = call.as_mut() => result,
                () = ready(()) => panic!("the file call waited for its held trailing clean"),
            },
        }
    };
    timeout(Duration::from_secs(10), settled)
        .await
        .expect("the trailing clean did not reach the fake")
}

#[tokio::test]
async fn a_read_returns_its_bytes_while_the_trailing_clean_is_stalled() {
    let fixture = Fixture::start().await;
    fixture.runtime(|state| {
        state.files.contents.insert(
            (
                MACHINE_ID.to_owned(),
                "/workspace".to_owned(),
                "file".to_owned(),
            ),
            b"payload".to_vec(),
        );
    });
    let backend = fixture.backend();
    let content = with_held_clean(&fixture, backend.read_file(read(7, 0)))
        .await
        .unwrap();
    assert_eq!(content.bytes, b"payload");
    assert_eq!(content.total_size, 7);
    fixture.runtime(|state| {
        assert_eq!(state.actions, ["bootstrap", "read", "clean"]);
        assert_eq!(state.active_attempts(), 1);
    });
}

#[tokio::test]
async fn a_successful_write_returns_while_the_trailing_clean_is_stalled() {
    let fixture = Fixture::start().await;
    let backend = fixture.backend();
    let result = with_held_clean(&fixture, backend.write_file(write(b"contents".to_vec()))).await;
    assert!(matches!(result, Ok(())), "{result:?}");
    fixture.runtime(|state| {
        assert_eq!(
            state.actions,
            ["bootstrap", "assemble stdin", "write", "clean"]
        );
        assert_eq!(state.active_attempts(), 1);
        assert_eq!(state.files.contents.values().next().unwrap(), b"contents");
    });
}
