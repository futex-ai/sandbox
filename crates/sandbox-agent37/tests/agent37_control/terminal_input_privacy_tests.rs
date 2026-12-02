//! Terminal input remains private in decoded exec commands and bundle uploads.

use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use sandbox_interface::SandboxTerminals;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::support::terminal_fixture::{self as terminal, input_request, python_commands};

#[tokio::test]
async fn terminal_input_hides_bytes_and_unkeyed_digests_in_all_execs() {
    let fixture = terminal::start().await;
    let (_, terminal) = terminal::create(&fixture).await;
    let private = b"private-terminal-input-verify-02\x00\xff";
    let before = fixture.server.requests().len();
    fixture
        .backend
        .write_terminal(input_request(&terminal, private))
        .await
        .unwrap();

    let mut decoded = Vec::new();
    let mut uploads = BTreeMap::<String, Vec<u8>>::new();
    for request in &fixture.server.requests()[before..] {
        let Some(command) = request.body["command"].as_str() else {
            continue;
        };
        decoded.push(command.as_bytes().to_vec());
        for (source, args) in python_commands(command) {
            if source.contains("def upload(") && args.len() == 5 {
                let bundle = uploads.entry(args[0].clone()).or_default();
                assert_eq!(args[1].parse::<usize>().unwrap(), bundle.len());
                bundle.extend(STANDARD.decode(&args[4]).unwrap());
            }
            decoded.push(source.into_bytes());
            for arg in args {
                if let Ok(bytes) = STANDARD.decode(&arg) {
                    decoded.push(bytes);
                }
                decoded.push(arg.into_bytes());
            }
        }
    }

    let unkeyed = digest(private);
    let encoded = STANDARD.encode(private);
    let mut input_bundles = 0;
    for bytes in uploads.into_values() {
        let bundle = String::from_utf8(bytes).unwrap();
        let value: Value = serde_json::from_str(&bundle).unwrap();
        let manifest = &value["manifest"];
        if manifest["operation"] == "terminal_input" {
            let payload = payload_fields(&manifest["expected_size"], &manifest["expected_digest"]);
            assert!(bundle.contains(&payload));
            let real = payload_fields(&Value::from(private.len()), &Value::from(unkeyed.as_str()));
            let real_digest = digest(bundle.replacen(&payload, &real, 1).as_bytes());
            assert_private(
                &decoded,
                real_digest.as_bytes(),
                "input-dependent bundle digest",
            );
            input_bundles += 1;
        }
        decoded.push(bundle.into_bytes());
    }
    assert_eq!(input_bundles, 1);
    assert_private(&decoded, private, "plain input");
    assert_private(&decoded, encoded.as_bytes(), "base64 input");
    assert_private(&decoded, unkeyed.as_bytes(), "unkeyed input digest");
    fixture
        .server
        .terminals(|state| assert_eq!(state.inputs, [private]));
}

fn payload_fields(size: &Value, digest: &Value) -> String {
    format!(r#""expected_size":{size},"expected_digest":{digest}"#)
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn assert_private(commands: &[Vec<u8>], needle: &[u8], name: &str) {
    assert!(
        !commands
            .iter()
            .any(|bytes| bytes.windows(needle.len()).any(|part| part == needle)),
        "exec command exposed {name}"
    );
}
