//! A successful trusted exec requires empty output and a normal exit.

use serde_json::{Value, json};

use super::ExecResult;

#[test]
fn attach_exit_rejects_signal_timeout_invalid_utf8_output_truncation_and_oom() {
    let mut reply = json!({
        "exitCode":0,"stdout":"","stderr":"","timedOut":false,"truncated":false,
        "signal":null,"invalidUtf8":false,"oomKilled":false
    });
    let decode = |value: &Value| ExecResult::decode(&serde_json::to_vec(value).unwrap()).unwrap();
    assert!(decode(&reply).succeeded());
    for (field, invalid) in [
        ("signal", json!("SIGTERM")),
        ("timedOut", json!(true)),
        ("invalidUtf8", json!(true)),
        ("oomKilled", json!(true)),
        ("truncated", json!(true)),
        ("stdout", json!("private output")),
        ("stderr", json!("private error")),
    ] {
        let valid = std::mem::replace(&mut reply[field], invalid);
        assert!(!decode(&reply).succeeded());
        reply[field] = valid;
    }
}

#[test]
fn exec_reply_debug_hides_output_and_signal_text() {
    let reply = json!({
        "exitCode":143,"stdout":"private out","stderr":"private error","timedOut":false,
        "truncated":false,"signal":"private signal"
    });
    let output = ExecResult::decode(&serde_json::to_vec(&reply).unwrap()).unwrap();
    for text in [format!("{output:?}"), format!("{output:#?}")] {
        assert!(!text.contains("private"));
        assert!(text.contains("stdout_bytes"));
        assert!(text.contains("stderr_bytes"));
        assert!(text.contains("exit_code"));
    }
}
