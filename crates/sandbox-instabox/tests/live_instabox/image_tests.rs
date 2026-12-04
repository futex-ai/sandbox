//! Preparation and restore of a platform-owned machine with a private port.

use std::io;

use sandbox_instabox::control::ports::PortAccess;
use sandbox_interface::{
    BackendPortIngressRequest, BackendPrepareImageRequest, BackendReadFileRequest, PortIngress,
    PortIngressCredential, ProviderRef, RealizeImageFileInput, ResourceOwner, SandboxFiles,
    SandboxImagePreparation, SandboxLifetime, SandboxPortIngress,
};
use uuid::Uuid;

use super::support::{LiveCase, LiveResult, LiveStage, WORKSPACE, run_live};

const INPUT: &str = "instabox-live-input.txt";
const PREPARED: &str = "instabox-live-prepared.txt";
const CONTENT: &[u8] = b"instabox-live-image";
const PORT: u16 = 49152;

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_prepared_image_restores_file() {
    run_live("InstaBox image preparation and restore", run).await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let owner = ResourceOwner::platform(Uuid::new_v4());
    let request = case.sandbox_request(owner, SandboxLifetime::IdleAutoPause, None, None);
    let sandbox_id = request.sandbox_id;
    let source = case.create_ready(request).await?.provider_ref;
    let ingress_request = BackendPortIngressRequest {
        sandbox_provider_ref: source.clone(),
        port: PORT,
    };
    let ingress = case
        .backend
        .port_ingress(ingress_request.clone())
        .await
        .stage("publish private port before image preparation")?;
    let original_credential = credential_value(&ingress)?;
    let repeated = case
        .backend
        .port_ingress(ingress_request.clone())
        .await
        .stage("resolve the same private port before image preparation")?;
    assert!(
        repeated.upstream_url() == ingress.upstream_url(),
        "resolving the same port changed its upstream before preparation"
    );
    assert!(
        credential_value(&repeated)? == original_credential,
        "resolving the same port changed its credential before preparation"
    );
    let original_publication_id = private_publication_id(case, &source).await?;

    let prepared = case
        .backend
        .prepare_image(BackendPrepareImageRequest {
            sandbox_id,
            source_provider_ref: source.clone(),
            owner,
            input_files: vec![RealizeImageFileInput {
                root: WORKSPACE.to_owned(),
                path: INPUT.to_owned(),
                bytes: CONTENT.to_vec(),
            }],
            setup_script: format!("cp {WORKSPACE}/{INPUT} {WORKSPACE}/{PREPARED}"),
            verify_commands: vec![format!("cmp -s {WORKSPACE}/{INPUT} {WORKSPACE}/{PREPARED}")],
        })
        .await
        .stage("prepare image")?;
    assert!(
        prepared.source_provider_ref == source,
        "image preparation changed the source identity"
    );
    assert!(
        prepared.size_bytes > 0,
        "image preparation measured zero bytes"
    );
    eprintln!("InstaBox image measured {} bytes", prepared.size_bytes);

    let snapshot = case.capture_snapshot(source.clone()).await?;
    let current_publication_id = private_publication_id(case, &source).await?;
    assert!(
        current_publication_id == original_publication_id,
        "the private port publication changed before the credential check"
    );
    let after_capture = case
        .backend
        .port_ingress(ingress_request)
        .await
        .stage("resolve the same private port after snapshot capture")?;
    assert!(
        credential_value(&after_capture)? != original_credential,
        "the private port reused its credential after the image scrub"
    );
    let restored = case.restore_snapshot(owner, &source, snapshot).await?;
    let file = case
        .backend
        .read_file(BackendReadFileRequest {
            sandbox_provider_ref: restored,
            root: WORKSPACE.to_owned(),
            path: PREPARED.to_owned(),
            offset: 0,
            max_bytes: 128,
        })
        .await
        .stage("read prepared file after restore")?;
    assert_eq!(file.total_size, CONTENT.len() as u64);
    assert!(
        file.bytes == CONTENT,
        "image restore did not preserve the prepared file bytes"
    );
    Ok(())
}

/// Reads the identity of the only private publication for the test port.
async fn private_publication_id(case: &LiveCase, source: &ProviderRef) -> LiveResult<String> {
    let inventory = case
        .control
        .list_ports(source.as_str())
        .await
        .stage("read private port inventory")?;
    let mut publications = inventory
        .ports
        .into_iter()
        .filter(|entry| entry.port == PORT && entry.access == PortAccess::Private);
    let publication = publications
        .next()
        .ok_or_else(|| io::Error::other("private port publication is missing"))?;
    if publications.next().is_some() {
        return Err(io::Error::other("private port has multiple publications"));
    }
    Ok(publication.id)
}

fn credential_value(ingress: &PortIngress) -> LiveResult<&str> {
    ingress
        .credential()
        .map(PortIngressCredential::value)
        .ok_or_else(|| io::Error::other("private ingress did not return a credential"))
}
