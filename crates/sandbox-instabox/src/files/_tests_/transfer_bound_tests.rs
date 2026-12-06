//! A maximum-size replacement uses 64 protected chunks and one attempt.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use sandbox_interface::{
    BackendWriteFileRequest, FILE_TRANSFER_MAX_BYTES, ProviderRef, SandboxFiles,
};
use serde_json::json;
use unimock::{MockFn, Unimock, matching};

use crate::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize, control::api::InstaboxControlApiMock,
    transport::runtime::InstaboxRuntimeTransportMock,
};

const MACHINE: &str = "m_abcdefghijklmnopqrstuvwxyz";

#[tokio::test(start_paused = true)]
async fn full_size_replacement_uploads_sixty_four_chunks() {
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let received = chunks.clone();
    let runtime = Unimock::new((
        InstaboxRuntimeTransportMock::exec
            .each_call(matching!(_, _))
            .answers(&|_, _, _| {
                Ok(
                    br#"{"stdout":"","stderr":"","exitCode":0,"timedOut":false,"truncated":false}"#
                        .to_vec(),
                )
            }),
        InstaboxRuntimeTransportMock::upload
            .each_call(matching!(_))
            .answers_arc(Arc::new(move |_, request| {
                received.lock().unwrap().push(request.bytes.len());
                Ok(())
            })),
    ));
    let control = Unimock::new(
        InstaboxControlApiMock::get_machine
            .some_call(matching!(_))
            .returns(Ok(serde_json::from_value(json!({
                "id":MACHINE,"name":"file-bound","state":"running","metadata":{},
                "runtime":{"ready":true},"guestUser":"user","vault":false,
                "spec":{"vcpus":4,"memMiB":8192,"persistentDiskGiB":20}
            }))
            .unwrap())),
    );
    let config = InstaboxAdapterConfig::new(
        "fixture",
        "placeholder-key",
        BTreeMap::from([(
            "general".to_owned(),
            InstaboxProfile {
                size: InstaboxSize::new(4, 8192).unwrap(),
                allow_public_egress: true,
                denied_destinations: Vec::new(),
            },
        )]),
        InstaboxRuntimeConventions::new("fixture-template").unwrap(),
    )
    .unwrap();
    let backend = InstaboxSandboxBackend::with_runtime_transport(
        config,
        Arc::new(control),
        Arc::new(runtime),
    );
    let write = BackendWriteFileRequest {
        sandbox_provider_ref: ProviderRef::new(MACHINE),
        root: "/workspace".to_owned(),
        path: "file".to_owned(),
        bytes: vec![0; FILE_TRANSFER_MAX_BYTES],
    };
    backend.write_file(write).await.unwrap();
    assert_eq!(*chunks.lock().unwrap(), [4 * 1024 * 1024; 64]);
}
