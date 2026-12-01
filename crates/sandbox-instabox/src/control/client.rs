//! InstaBox control decoder over an injected HTTP transport.

use std::sync::Arc;

use async_trait::async_trait;
use serde::de::DeserializeOwned;

use crate::{
    error::Result,
    transport::{
        http::InstaboxHttpTransport,
        request::{InstaboxHttpRequest, InstaboxRoute},
    },
};

use super::{
    acknowledgment, api::InstaboxControlApi, machine::Machine, operation::Operation, payload,
};

/// Typed control client with an injectable HTTPS transport.
pub struct ReqwestInstaboxControlApi {
    transport: Arc<dyn InstaboxHttpTransport>,
}

impl ReqwestInstaboxControlApi {
    /// Constructs the control client over one validated transport.
    #[must_use]
    pub fn with_transport(transport: Arc<dyn InstaboxHttpTransport>) -> Self {
        Self { transport }
    }

    async fn read<T: DeserializeOwned>(&self, route: InstaboxRoute) -> Result<T> {
        let response = self.transport.send(InstaboxHttpRequest::get(route)).await?;
        if response.status != 200 {
            return Err(acknowledgment::read_status(response.status));
        }
        payload::decode(&response.body)
    }
}

#[async_trait]
impl InstaboxControlApi for ReqwestInstaboxControlApi {
    async fn get_machine(&self, id_or_name: &str) -> Result<Machine> {
        self.read(InstaboxRoute::Machine(id_or_name.to_owned()))
            .await
    }

    async fn get_operation(&self, id: &str, wait: u8) -> Result<Operation> {
        self.read(InstaboxRoute::Operation {
            id: id.to_owned(),
            wait,
        })
        .await
    }
}
