//! Transcript ranges, overflow reporting, and staged export integrity.

use sandbox_interface::{Error, SandboxTerminals};

use super::support::terminal_fixture::{create_request, output_request, terminal_test};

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
