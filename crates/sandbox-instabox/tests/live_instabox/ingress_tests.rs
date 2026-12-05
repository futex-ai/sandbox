//! Private ingress reachability, cookie reuse, and shared conformance.

use std::{io, time::Duration};

use reqwest::{
    Client, Response, StatusCode,
    header::{COOKIE, HeaderValue},
    redirect::Policy,
};
use sandbox_interface::{
    BackendPortIngressRequest, PortIngress, PortIngressCredential, PortIngressCredentialKind,
    SandboxLifetime, SandboxPortIngress, exercise_port_ingress,
};
use tokio::time::{sleep, timeout};
use url::Url;

use super::{
    ingress_workload::{BODY, start_workload},
    support::{LiveCase, LiveResult, LiveStage, PROFILE, agent_owner, run_live},
};

const COOKIE_NAME: &str = "__Host-instabox_port_auth";

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_private_ingress_requires_cookie_and_reaches_workload() {
    run_live("InstaBox private port ingress", run).await;
}

#[tokio::test]
#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]
async fn live_instabox_port_ingress_probe_resolves_private_port() {
    run_live("InstaBox port ingress conformance", async |case| {
        exercise_port_ingress(case, &case.backend, PROFILE, SandboxLifetime::IdleAutoPause)
            .await
            .stage("shared port ingress probe")
    })
    .await;
}

async fn run(case: &mut LiveCase) -> LiveResult<()> {
    let request = case.sandbox_request(agent_owner(), SandboxLifetime::IdleAutoPause, None, None);
    let sandbox = case.create_ready(request).await?.provider_ref;
    let (_server, port) = start_workload(&case.backend, &sandbox).await?;
    let request = BackendPortIngressRequest {
        sandbox_provider_ref: sandbox,
        port,
    };
    let ingress = case
        .backend
        .port_ingress(request.clone())
        .await
        .stage("resolve private port ingress")?;
    let url = Url::parse(ingress.upstream_url()).stage("parse private ingress endpoint")?;
    assert!(
        url.scheme() == "https"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "private ingress must return an HTTPS upstream without query, fragment, or user data"
    );
    let credential = cookie_credential(&ingress)?;
    let repeated = case
        .backend
        .port_ingress(request)
        .await
        .stage("resolve the same private port again")?;
    assert!(
        repeated.upstream_url() == ingress.upstream_url(),
        "resolving the same port changed its upstream"
    );
    assert!(
        cookie_credential(&repeated)?.value() == credential.value(),
        "resolving the same port changed its credential"
    );

    let mut cookie =
        HeaderValue::from_str(&format!("{}={}", credential.name(), credential.value()))
            .stage("encode private ingress cookie")?;
    cookie.set_sensitive(true);
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(10))
        .retry(reqwest::retry::never())
        .build()
        .map_err(reqwest::Error::without_url)
        .stage("build ingress HTTPS client")?;

    let response = request_with_cookie(&client, &url, cookie).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response
        .bytes()
        .await
        .map_err(reqwest::Error::without_url)
        .stage("read authenticated ingress response")?;
    assert!(
        body.as_ref() == BODY,
        "authenticated ingress returned a different workload response"
    );

    let status = client
        .get(url)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .stage("GET without ingress cookie")?
        .status();
    eprintln!("GET without ingress cookie: HTTP {}", status.as_u16());
    assert!(
        status.is_client_error(),
        "unauthenticated ingress must return a 4xx status"
    );
    Ok(())
}

fn cookie_credential(ingress: &PortIngress) -> LiveResult<&PortIngressCredential> {
    ingress
        .credential()
        .filter(|credential| {
            credential.kind() == PortIngressCredentialKind::Cookie
                && credential.name() == COOKIE_NAME
        })
        .ok_or_else(|| {
            io::Error::other(
                "private ingress must return the __Host-instabox_port_auth cookie credential",
            )
        })
}

async fn request_with_cookie(
    client: &Client,
    url: &Url,
    cookie: HeaderValue,
) -> LiveResult<Response> {
    timeout(Duration::from_secs(30), async {
        loop {
            let response = client
                .get(url.clone())
                .header(COOKIE, cookie.clone())
                .send()
                .await
                .map_err(reqwest::Error::without_url)
                .stage("GET with ingress cookie")?;
            let status = response.status();
            eprintln!("GET with ingress cookie: HTTP {}", status.as_u16());
            match status {
                StatusCode::BAD_GATEWAY
                | StatusCode::SERVICE_UNAVAILABLE
                | StatusCode::GATEWAY_TIMEOUT => {
                    sleep(Duration::from_secs(1)).await;
                }
                _ => return Ok(response),
            }
        }
    })
    .await
    .stage("wait for ingress proxy to reach the workload")?
}
