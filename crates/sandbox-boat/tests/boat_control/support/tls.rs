//! Local verified TLS listener using an additional test trust root.

use std::{fs, path::Path, sync::Arc};

use tokio::net::TcpListener;
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        crypto::aws_lc_rs,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    },
};

pub(super) async fn listener() -> (TcpListener, TlsAcceptor, Vec<u8>) {
    let identity = identity();
    bind(
        identity.cert.der().clone(),
        identity.signing_key.serialize_der(),
        identity.cert.pem().into_bytes(),
    )
    .await
}

pub(super) fn write_identity(directory: &Path) {
    let identity = identity();
    fs::write(directory.join("certificate.pem"), identity.cert.pem()).unwrap();
    fs::write(directory.join("certificate.der"), identity.cert.der()).unwrap();
    fs::write(
        directory.join("key.der"),
        identity.signing_key.serialize_der(),
    )
    .unwrap();
}

pub(super) async fn listener_from(directory: &Path) -> (TcpListener, TlsAcceptor, Vec<u8>) {
    bind(
        fs::read(directory.join("certificate.der")).unwrap().into(),
        fs::read(directory.join("key.der")).unwrap(),
        fs::read(directory.join("certificate.pem")).unwrap(),
    )
    .await
}

fn identity() -> rcgen::CertifiedKey<rcgen::KeyPair> {
    rcgen::generate_simple_self_signed(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
        .unwrap()
}

async fn bind(
    cert: CertificateDer<'static>,
    key: Vec<u8>,
    pem: Vec<u8>,
) -> (TcpListener, TlsAcceptor, Vec<u8>) {
    let server = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], PrivatePkcs8KeyDer::from(key).into())
        .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    (listener, TlsAcceptor::from(Arc::new(server)), pem)
}
