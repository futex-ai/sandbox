//! Accepted control route identifier forms.

pub(crate) fn valid_machine_id(value: &str) -> bool {
    value.strip_prefix("m_").is_some_and(valid_base32_id)
}

pub(super) fn valid_machine_name(value: &str) -> bool {
    (1..=63).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub(crate) fn valid_snapshot_id(value: &str) -> bool {
    value
        .strip_prefix("sn_")
        .or_else(|| value.strip_prefix("im_"))
        .is_some_and(valid_base32_id)
}

pub(crate) fn valid_snapshot_name(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && !value.starts_with("sn_")
        && !value.starts_with("im_")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub(crate) fn valid_operation_id(value: &str) -> bool {
    value.len() <= 255
        && value.strip_prefix("op_").is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
                })
        })
}

fn valid_base32_id(value: &str) -> bool {
    value.len() == 26
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || (b'2'..=b'7').contains(&byte))
}
