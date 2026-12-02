//! Agent37 instance and template calls, response envelopes, and start refusals.

mod client;
mod power;
pub(crate) mod refusal;
mod signed_url;
mod templates;
mod types;

pub(crate) use client::{ControlApi, ControlClient, DeleteTarget};
pub(crate) use power::{PowerAction, PowerOutcome};
pub(crate) use templates::{Template, TemplateRevision, TemplateScope, TemplateStatus};
pub(crate) use types::{
    CreateInstance, Instance, InstanceSettings, InstanceStatus, LifetimeSettings,
    ManagedTokenOverrides, Metadata,
};
