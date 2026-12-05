//! Sandbox clock and staged process source for a self-supervised resize.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::Instant;
use uuid::Uuid;

use crate::{
    backend::Agent37SandboxBackend,
    error::{Error, Result},
    trusted_runtime::manifest::Bundle,
};

impl Agent37SandboxBackend {
    /// Process source that checks the sandbox resize cutoff before launch.
    #[doc(hidden)]
    pub const RESIZE_PROCESS_SOURCE: &str = concat!(
        include_str!("../trusted_runtime/helpers/process.py"),
        "\n",
        include_str!("helpers/resize_process.py"),
    );
}

#[derive(Deserialize, Serialize)]
pub(super) struct SandboxClock {
    boot_id: Uuid,
    boot_nanoseconds: u64,
}

impl SandboxClock {
    /// Uses the receipt time to allow for time already spent in transit.
    pub(super) fn cutoff(mut self, release_by: Instant) -> Result<Self> {
        let remaining = release_by.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::DeadlineExpired);
        }
        self.boot_nanoseconds = u64::try_from(remaining.as_nanos())
            .ok()
            .and_then(|remaining| self.boot_nanoseconds.checked_add(remaining))
            .ok_or(Error::RuntimeSelfCheck)?;
        Ok(self)
    }
}

pub(super) fn encode_bundle(bundle: &Bundle<'_>, cutoff: SandboxClock) -> Result<Vec<u8>> {
    let Ok(Value::Object(mut bundle)) = serde_json::to_value(bundle) else {
        return Err(Error::InvalidRequest);
    };
    let Some(Value::Object(sources)) = bundle.get_mut("sources") else {
        return Err(Error::InvalidRequest);
    };
    sources.insert(
        "process".to_owned(),
        Value::String(STANDARD.encode(Agent37SandboxBackend::RESIZE_PROCESS_SOURCE)),
    );
    bundle.insert("resize_cutoff".to_owned(), json!(cutoff));
    match serde_json::to_vec(&bundle) {
        Ok(bytes) => Ok(bytes),
        Err(_) => Err(Error::InvalidRequest),
    }
}
