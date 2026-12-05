//! Rejects malformed detached attachment frames before advancing offsets.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;

use super::{AttachError, CHUNK_BYTES, Decoder, Frame, LOG_LIMIT};

const ATTEMPT: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn frame_identity_version_offset_base64_and_byte_count_must_match() {
    let mut decoder = Decoder::new(ATTEMPT, 4);
    let mut frame = json!({"version":1,"attempt":ATTEMPT,"kind":"data","offset":4,"data":"AA=="});
    for (field, invalid) in [
        ("version", json!(2)),
        ("attempt", json!("another-attempt")),
        ("offset", json!(5)),
        ("data", json!("%%%")),
        ("data", json!("")),
        ("data", json!(STANDARD.encode(vec![b'x'; CHUNK_BYTES + 1]))),
    ] {
        let valid = std::mem::replace(&mut frame[field], invalid);
        assert!(matches!(
            decoder.frame(&serde_json::to_vec(&frame).unwrap()),
            Err(AttachError::InvalidFrame)
        ));
        assert_eq!(decoder.offset(), 4);
        frame[field] = valid;
    }
    assert!(matches!(
        decoder.frame(&serde_json::to_vec(&frame).unwrap()),
        Ok(Frame::Data(data)) if data == [0]
    ));
    assert_eq!(decoder.offset(), 5);
}

#[test]
fn a_terminal_frame_ends_the_connection_and_the_log_size_bounds_offsets() {
    let terminal = json!({"version":1,"attempt":ATTEMPT,"kind":"reconnect","offset":LOG_LIMIT});
    let mut decoder = Decoder::new(ATTEMPT, LOG_LIMIT);
    let at_limit =
        json!({"version":1,"attempt":ATTEMPT,"kind":"data","offset":LOG_LIMIT,"data":"eA=="});
    assert!(matches!(
        decoder.frame(&serde_json::to_vec(&at_limit).unwrap()),
        Err(AttachError::InvalidFrame)
    ));
    let terminal = serde_json::to_vec(&terminal).unwrap();
    assert!(matches!(decoder.frame(&terminal), Ok(Frame::Reconnect)));
    assert!(matches!(
        decoder.frame(&terminal),
        Err(AttachError::InvalidFrame)
    ));
}
