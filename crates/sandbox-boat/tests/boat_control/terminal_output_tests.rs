//! Transcript ranges, bounded polling, and pre-access rejection.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{Error, SandboxTerminals};
use serde_json::json;
use tokio::{sync::Notify, time};

use super::{
    access_gate_tests::sandbox_path,
    support::{
        state::{CAPTURE_SOURCE, Override},
        terminal_fixture::{create_request, output_request, terminal_test},
        wire::{Reply, Segment},
    },
};

terminal_test!(
    terminal_output_preserves_offsets_size_and_overflow,
    fixture,
    {
        let mut create = create_request();
        create.provider_log_limit = 8;
        let terminal = fixture.backend.create_terminal(create).await.unwrap();
        fixture
            .state
            .lock()
            .unwrap()
            .runtime
            .files
            .insert(terminal.provider_log_path.clone(), b"01234567".to_vec());
        let mut read = output_request(&terminal);
        read.provider_log_limit = 8;
        read.offset = 3;
        read.max_bytes = 2;
        let output = fixture.backend.read_terminal(read.clone()).await.unwrap();
        assert_eq!(output.bytes, b"34");
        assert_eq!(output.next_offset, 5);
        assert_eq!(output.total_size, 8);
        assert!(output.overflowed);
        read.offset = 10;
        let output = fixture.backend.read_terminal(read.clone()).await.unwrap();
        assert!(output.bytes.is_empty());
        assert_eq!(output.next_offset, 10);
        assert_eq!(output.total_size, 8);
        assert!(output.overflowed);
        fixture.state.lock().unwrap().runtime.read_tamper = true;
        read.offset = 0;
        assert!(matches!(
            fixture.backend.read_terminal(read).await,
            Err(Error::BackendUnavailable { .. })
        ));
        assert!(fixture.state.lock().unwrap().runtime.staging.is_empty());
    }
);

terminal_test!(terminal_output_waits_for_transcript_growth, fixture, {
    let terminal = fixture
        .backend
        .create_terminal(create_request())
        .await
        .unwrap();
    let event = fixture
        .state
        .lock()
        .unwrap()
        .runtime
        .terminals
        .read_started
        .clone();
    let mut request = output_request(&terminal);
    request.wait = Duration::from_secs(2);
    let original = fixture.captured().len();
    let result = fixture.backend.read_terminal(request);
    tokio::pin!(result);
    tokio::select! {
        event = time::timeout(Duration::from_secs(5), event.notified()) => event.unwrap(),
        _ = &mut result => panic!("terminal output completed before the initial file read"),
    }
    fixture
        .state
        .lock()
        .unwrap()
        .runtime
        .files
        .insert(terminal.provider_log_path, b"ready output".to_vec());
    let output = time::timeout(Duration::from_secs(5), result)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(output.bytes, b"ready output");
    let captured = fixture.captured();
    let calls = &captured[original..];
    assert_eq!(
        calls
            .iter()
            .filter(|r| r.method == "GET" && r.path == sandbox_path())
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|r| r.body["command"]
                .as_str()
                .is_some_and(|cmd| cmd.ends_with(" read")))
            .count(),
        2
    );
});

terminal_test!(
    terminal_output_keeps_the_termination_and_return_reserves_after_access,
    fixture,
    {
        let terminal = fixture
            .backend
            .create_terminal(create_request())
            .await
            .unwrap();
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let mut reply = Reply::json(
            200,
            json!({"ok":true,"type":"sandbox.info","sandbox":
        fixture.state.lock().unwrap().sandboxes[CAPTURE_SOURCE]}),
        );
        reply.segments = vec![
            Segment {
                bytes: Vec::new(),
                wait: None,
                sent: Some(started.clone()),
            },
            Segment {
                bytes: Vec::new(),
                wait: Some(release.clone()),
                sent: None,
            },
        ];
        fixture.state.lock().unwrap().overrides.push_back(Override {
            method: "GET".to_owned(),
            path: sandbox_path(),
            reply,
        });
        let before = fixture.captured().len();
        let operation = fixture.backend.read_terminal(output_request(&terminal));
        tokio::pin!(operation);
        tokio::select! {
            item = time::timeout(Duration::from_secs(5), started.notified()) => item.unwrap(),
            _ = &mut operation => panic!("terminal read finished before access was released"),
        }
        time::pause();
        time::advance(Duration::from_millis(1_950)).await;
        time::resume();
        release.notify_one();
        let error = time::timeout(Duration::from_secs(5), operation)
            .await
            .unwrap()
            .unwrap_err();
        assert!(matches!(error, Error::BackendUnavailable { .. }));
        assert_eq!(fixture.captured().len(), before + 1);
    }
);
