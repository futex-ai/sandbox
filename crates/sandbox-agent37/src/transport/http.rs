//! Origin-pinned HTTP requests and bounded response reads.

use std::time::Duration;

use reqwest::{
    Certificate, Client, RequestBuilder, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue, RETRY_AFTER},
};
use url::Url;

use crate::{
    config::Agent37AdapterConfig,
    error::{Error, Result},
};

use super::route::{Plane, Route};

pub(crate) struct HttpsClient {
    origin: Url,
    plane: Plane,
    authorization: HeaderValue,
    client: Client,
    create_timeout_seconds: u32,
}

pub(crate) struct Response {
    pub(crate) status: StatusCode,
    pub(crate) body: Vec<u8>,
    pub(crate) retry_after: Option<HeaderValue>,
}

impl HttpsClient {
    pub(crate) fn new(
        config: &Agent37AdapterConfig,
        plane: Plane,
        extra_root_pem: Option<&[u8]>,
    ) -> Result<Self> {
        let (origin, credential) = match plane {
            Plane::Control => (
                config.control_origin(),
                format!("Bearer {}", config.api_key()),
            ),
            Plane::Exec => (config.exec_origin(), config.api_key().to_owned()),
        };
        let mut authorization = match HeaderValue::from_str(&credential) {
            Ok(value) => value,
            Err(_) => return Err(Error::InvalidApiKey),
        };
        authorization.set_sensitive(true);
        let mut builder = Client::builder()
            .tls_backend_rustls()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(10));
        if let Some(pem) = extra_root_pem {
            let roots = match Certificate::from_pem_bundle(pem) {
                Ok(roots) if !roots.is_empty() => roots,
                _ => return Err(Error::InvalidTrustRoot),
            };
            for root in roots {
                builder = builder.add_root_certificate(root);
            }
        }
        let client = match builder.build() {
            Ok(client) => client,
            Err(_) => return Err(Error::ClientConstruction),
        };
        Ok(Self {
            origin: origin.clone(),
            plane,
            authorization,
            client,
            create_timeout_seconds: config.create_timeout_seconds(),
        })
    }

    fn request(&self, route: Route<'_>, body: Option<Vec<u8>>) -> Result<RequestBuilder> {
        let (plane, method, path) = route.target();
        let mut url = self.origin.clone();
        url.set_path(&path);
        if plane != self.plane || url.scheme() != "https" || url.origin() != self.origin.origin() {
            return Err(Error::InvalidRequest);
        }
        let header = match plane {
            Plane::Control => AUTHORIZATION,
            Plane::Exec => HeaderName::from_static("x-agent37-key"),
        };
        let mut request = self
            .client
            .request(method, url)
            .timeout(route.timeout(self.create_timeout_seconds))
            .header(header, self.authorization.clone());
        if let Some(body) = body {
            request = request.header(CONTENT_TYPE, "application/json").body(body);
        }
        Ok(request)
    }

    pub(crate) async fn send(&self, route: Route<'_>, body: Option<Vec<u8>>) -> Result<Response> {
        let request = self.request(route, body)?;
        let mut response = match request.send().await {
            Ok(response) => response,
            Err(_) => return Err(Error::Unavailable),
        };
        let status = response.status();
        let retry_after = response.headers().get(RETRY_AFTER).cloned();
        let limit = route.response_limit();
        if response
            .content_length()
            .is_some_and(|length| length > limit as u64)
        {
            return Err(Error::Unavailable);
        }
        let mut body = Vec::new();
        loop {
            let chunk = match response.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(_) => return Err(Error::Unavailable),
            };
            if chunk.len() > limit.saturating_sub(body.len()) {
                return Err(Error::Unavailable);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Response {
            status,
            body,
            retry_after,
        })
    }
}

#[cfg(test)]
#[path = "../_tests_/http_tests.rs"]
mod http_tests;
