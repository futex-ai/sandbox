//! File results that wait for the trailing staging clean inside the file budget.

use std::{
    fmt::Debug,
    future::{Future, ready},
    pin::pin,
    time::Duration,
};

use sandbox_interface::SandboxFiles;
use tokio::time::{Instant, advance, sleep_until};

use super::{
    file_tests::{read, write},
    runtime_timing_tests::ManualClock,
    support::{fixture::Fixture, state::MACHINE_ID, terminal_fixture::command, wire::ReplyHold},
};

/// The published bound of a read and of a write that its writer confirms.
const FILE_BUDGET: Duration = Duration::from_secs(300);

/// Releases the held work reply 1 ms before its exec budget ends, stalls the
/// trailing clean, and returns the call result.
///
/// The call must stay pending while its clean is held, and it must return
/// before the file budget ends.
async fn at_work_deadline<T: Debug>(
    fixture: &Fixture,
    work: &ReplyHold,
    action: &str,
    call: impl Future<Output = T>,
) -> T {
    let clean = ReplyHold::default();
    fixture.runtime(|state| state.cleanup_hold = Some(clean.clone()));
    let clock = ManualClock::pause();
    let start = Instant::now();
    let mut call = pin!(call);
    tokio::select! {
        () = work.received.notified() => (),
        result = call.as_mut() => panic!("the call returned before its held work: {result:?}"),
    }
    advance(exec_budget(fixture, action) - Duration::from_millis(1)).await;
    work.resume.notify_one();
    tokio::select! {
        () = clean.received.notified() => (),
        result = call.as_mut() => panic!("the call returned before its clean: {result:?}"),
    }
    tokio::select! {
        biased;
        result = call.as_mut() => panic!("the call returned during its clean: {result:?}"),
        () = ready(()) => (),
    }
    clock.allow_auto_advance();
    let result = tokio::select! {
        biased;
        result = call.as_mut() => result,
        () = sleep_until(start + FILE_BUDGET) => panic!("the call ran past the file budget"),
    };
    drop(clock);
    clean.resume.notify_one();
    result
}

/// Returns the exec timeout that the adapter sent with the named trusted action.
fn exec_budget(fixture: &Fixture, action: &str) -> Duration {
    let suffix = format!(" {action}");
    let captured = fixture.captured();
    let request = captured
        .iter()
        .find(|row| command(row).ends_with(&suffix))
        .unwrap();
    Duration::from_secs(request.body["timeoutSeconds"].as_u64().unwrap())
}

#[tokio::test]
async fn a_read_at_its_work_deadline_waits_for_a_stalled_clean_within_the_budget() {
    let fixture = Fixture::start().await;
    let download = ReplyHold::default();
    fixture.runtime(|state| {
        state.files.contents.insert(
            (
                MACHINE_ID.to_owned(),
                "/workspace".to_owned(),
                "file".to_owned(),
            ),
            b"payload".to_vec(),
        );
        state.files.download_hold = Some(download.clone());
    });
    let backend = fixture.backend();
    let content = at_work_deadline(&fixture, &download, "read", backend.read_file(read(7, 0)))
        .await
        .unwrap();
    assert_eq!(content.bytes, b"payload");
    assert_eq!(content.total_size, 7);
    assert_eq!(
        fixture.runtime(|state| state.actions.clone()),
        ["bootstrap", "read", "clean"]
    );
}

#[tokio::test]
async fn a_write_confirmed_at_its_work_deadline_waits_for_a_stalled_clean_within_the_budget() {
    let fixture = Fixture::start().await;
    let writer = ReplyHold::default();
    fixture.runtime(|state| state.files.write_hold = Some(writer.clone()));
    let backend = fixture.backend();
    let call = backend.write_file(write(b"contents".to_vec()));
    let result = at_work_deadline(&fixture, &writer, "write", call).await;
    assert!(matches!(result, Ok(())), "{result:?}");
    fixture.runtime(|state| {
        assert_eq!(
            state.actions,
            ["bootstrap", "assemble stdin", "write", "clean"]
        );
        assert_eq!(state.files.contents.values().next().unwrap(), b"contents");
    });
}
