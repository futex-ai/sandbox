//! Terminal request bounds, sandbox state fences, and execution reserve.

use std::{sync::Arc, time::Duration};

use sandbox_interface::{
    Error, FILE_TRANSFER_MAX_BYTES, ProviderRef, SandboxLifecycle, SandboxLifetime, SandboxState,
    SandboxTerminals, TerminalState,
};
use tokio::{sync::Notify, time::advance};

use super::support::{
    Action, CREATED, Fault, Reply, create_request, instance_for, manual_time,
    terminal_fixture::{
        self as terminal, BOOT, PID, START, expected_terminal, input_request, output_request,
        result, sandbox,
    },
};

#[tokio::test]
async fn terminal_bounds_and_canonical_paths_are_checked_before_provider_access() {
    let fixture = terminal::start().await;
    let mut create = terminal::create_request();
    create.provider_log_limit = FILE_TRANSFER_MAX_BYTES + 1;
    let expected = expected_terminal(create.terminal_id);
    for error in [
        fixture
            .backend
            .create_terminal(create.clone())
            .await
            .unwrap_err(),
        fixture
            .backend
            .recover_terminal_create(create.clone())
            .await
            .unwrap_err(),
        fixture
            .backend
            .read_terminal(sandbox_interface::BackendOutputRequest {
                provider_log_limit: create.provider_log_limit,
                ..output_request(&expected)
            })
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(
            error,
            Error::InvalidLength {
                field: "provider_log_limit",
                minimum: 0,
                maximum: FILE_TRANSFER_MAX_BYTES,
            }
        ));
    }

    let mut read = output_request(&expected);
    read.wait = Duration::from_secs(31);
    assert!(matches!(
        fixture.backend.read_terminal(read.clone()).await,
        Err(Error::InvalidSeconds {
            field: "wait",
            minimum: 0,
            maximum: 30,
        })
    ));
    read.wait = Duration::ZERO;
    read.max_bytes = FILE_TRANSFER_MAX_BYTES + 1;
    assert!(matches!(
        fixture.backend.read_terminal(read.clone()).await,
        Err(Error::FileTooLarge {
            limit: FILE_TRANSFER_MAX_BYTES,
        })
    ));
    read.max_bytes = 4096;
    read.provider_log_path = "/private/other-terminal.log".to_owned();
    let error = fixture
        .backend
        .read_terminal(read.clone())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        Error::InvalidFilePath {
            field: "provider_log_path"
        }
    ));
    assert!(!format!("{read:?} {error:?} {error}").contains("/private/other-terminal.log"));
    let id = create.terminal_id;
    for malformed in [
        format!("agent37-pty-v1:{id}:{PID}:{START}:{BOOT}:extra"),
        format!(
            "agent37-pty-v1:{}:{PID}:{START}:{BOOT}",
            id.as_uuid().simple()
        ),
        format!("agent37-pty-v1:{id}:0:{START}:{BOOT}"),
        format!("agent37-pty-v1:{id}:0{PID}:{START}:{BOOT}"),
        format!("agent37-pty-v1:{id}:{PID}:+{START}:{BOOT}"),
        format!("agent37-pty-v1:{id}:{PID}:{START}:bad-boot"),
    ] {
        let error = fixture
            .backend
            .inspect_terminal(sandbox(), ProviderRef::new(malformed.clone()))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(_)));
        assert!(!format!("{error} {error:?}").contains(&malformed));
    }
    let mut input = input_request(&expected, &[]);
    input.terminal_provider_ref = ProviderRef::new("malformed");
    input.input.resize(4_194_304, 0);
    let at_limit = fixture.backend.write_terminal(input.clone()).await;
    assert!(matches!(at_limit, Err(Error::Internal(_))), "{at_limit:?}");
    assert!(fixture.server.requests().is_empty());

    input.input.resize(4_194_305, 0);
    assert!(matches!(
        fixture.backend.write_terminal(input).await,
        Err(Error::InputTooLarge { limit: 4_194_304 })
    ));
    assert!(fixture.server.requests().is_empty());
}

#[tokio::test]
async fn terminal_access_preserves_a_one_shot_deadline_that_passes_during_the_call() {
    let fixture = terminal::start().await;
    let sandbox = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        }))
        .await
        .unwrap()
        .provider_ref;
    let reference = expected_terminal(terminal::create_request().terminal_id).provider_ref;
    let gate = Arc::new(Notify::new());
    fixture.server.runtime_fault(
        Action::Controller,
        Fault::Reply(result(0, r#"{"home":"/home/node"}"#, "").after(Some(gate.clone()))),
    );
    let expire = async {
        fixture.server.wait_action(Action::Controller, 1).await;
        fixture.set_time(CREATED + 60);
        gate.notify_one();
    };
    let (outcome, ()) = tokio::join!(fixture.backend.inspect_terminal(sandbox, reference), expire);
    assert!(
        matches!(
            outcome,
            Err(Error::SandboxStateConflict {
                state: SandboxState::Destroying
            })
        ),
        "{outcome:?}"
    );
    assert_eq!(fixture.server.runtime_calls(), [Action::Controller]);
    assert_eq!(fixture.server.pending_attempts(), 0);
}

#[tokio::test]
async fn terminal_access_refuses_expired_stopped_and_failed_sandboxes_before_exec() {
    let fixture = terminal::start().await;
    let expired = fixture
        .backend
        .create_sandbox(create_request(SandboxLifetime::OneShot {
            max_lifetime: Duration::from_secs(60),
        }))
        .await
        .unwrap()
        .provider_ref;
    fixture.set_time(CREATED + 60);
    let mut create = terminal::create_request();
    create.sandbox_provider_ref = expired;
    assert!(matches!(
        fixture.backend.create_terminal(create).await,
        Err(Error::SandboxStateConflict {
            state: SandboxState::Destroying
        }),
    ));

    let idle = fixture.running().await;
    let reference = expected_terminal(terminal::create_request().terminal_id).provider_ref;
    for (status, state) in [
        ("stopped", SandboxState::Paused),
        ("failed", SandboxState::Failed),
    ] {
        fixture.server.status(idle.as_str(), status);
        let error = fixture
            .backend
            .inspect_terminal(idle.clone(), reference.clone())
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::SandboxStateConflict { state: observed } if observed == state)
        );
    }
    assert!(fixture.server.runtime_calls().is_empty());
}

#[tokio::test]
async fn terminal_access_allows_exec_to_wake_a_sleeping_idle_sandbox() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    fixture.server.status(sandbox().as_str(), "sleeping");
    let before = fixture.server.requests().len();
    assert_eq!(
        fixture
            .backend
            .inspect_terminal(sandbox(), terminal.provider_ref.clone())
            .await
            .unwrap()
            .state,
        TerminalState::Ready
    );

    let calls = fixture.server.requests();
    assert_eq!(calls[before].method, "GET");
    assert!(calls[before + 1].path.ends_with("/exec"));
    assert!(
        calls[before + 1..]
            .iter()
            .all(|call| call.path.ends_with("/exec"))
    );
    assert_eq!(
        fixture
            .backend
            .inspect_sandbox(sandbox())
            .await
            .unwrap()
            .state,
        SandboxState::Ready
    );
}

#[tokio::test]
async fn terminal_read_refuses_to_start_exec_inside_the_return_reserve() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    manual_time(async {
        let before = fixture.server.requests();
        let calls = fixture.server.runtime_calls();
        let gate = Arc::new(Notify::new());
        fixture.server.reply(
            Reply::json(200, instance_for(sandbox().as_str(), &before[0].body))
                .after(Some(gate.clone())),
        );
        let clock = async {
            fixture.server.wait_requests(before.len() + 1).await;
            advance(Duration::from_millis(11_901)).await;
            gate.notify_one();
        };
        let (read, ()) = tokio::join!(
            fixture.backend.read_terminal(output_request(&terminal)),
            clock
        );
        assert!(matches!(read, Err(Error::BackendUnavailable { .. })));
        assert_eq!(fixture.server.runtime_calls(), calls);
        assert_eq!(fixture.server.pending_attempts(), 0);
    })
    .await;
}
