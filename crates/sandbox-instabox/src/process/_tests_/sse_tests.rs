//! The SSE decoder bounds partial input before a provider sends EOF.

use super::Decoder;

#[test]
fn an_oversized_unterminated_sse_line_fails_as_soon_as_it_crosses_the_limit() {
    let mut decoder = Decoder::default();
    let bytes = vec![b'x'; 1024 * 1024];
    assert!(matches!(decoder.next(&mut bytes.as_slice()), Ok(None)));
    let mut next = &b"x"[..];
    assert!(decoder.next(&mut next).is_err());
}
