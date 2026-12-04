//! Wire data retained for lifecycle identity and inspection.

use std::{collections::BTreeMap, fmt};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, IgnoredAny, MapAccess, Visitor},
};
use serde_json::Value;

use crate::{
    catalogue::Resources,
    profile::{Agent37InstanceType, Agent37Region},
    transport::InstanceId,
};

#[derive(Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct Metadata(
    #[serde(deserialize_with = "unique_metadata")] pub(crate) BTreeMap<String, Value>,
);

impl Metadata {
    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }
}

fn unique_metadata<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Value>, D::Error> {
    struct UniqueEntries;

    impl<'de> Visitor<'de> for UniqueEntries {
        type Value = BTreeMap<String, Value>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an object with unique metadata keys")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
            let mut metadata = BTreeMap::new();
            while let Some((key, value)) = entries.next_entry()? {
                if metadata.insert(key, value).is_some() {
                    return Err(de::Error::custom("repeated metadata key"));
                }
            }
            Ok(metadata)
        }
    }

    deserializer.deserialize_map(UniqueEntries)
}

#[derive(Serialize)]
pub(crate) struct CreateInstance {
    #[serde(flatten)]
    pub(crate) settings: InstanceSettings,
    pub(crate) metadata: Metadata,
    pub(crate) env: ManagedTokenOverrides,
}

#[derive(Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct InstanceSettings {
    pub(crate) template: String,
    pub(crate) resources: Resources,
    #[serde(rename = "type")]
    pub(crate) instance_type: Agent37InstanceType,
    pub(crate) region: Agent37Region,
    pub(crate) mount_path: String,
    #[serde(flatten)]
    pub(crate) lifetime: LifetimeSettings,
}

#[derive(Serialize)]
pub(crate) struct ManagedTokenOverrides {
    #[serde(rename = "AGENT37_MANAGED_TOKEN")]
    pub(crate) managed: &'static str,
    #[serde(rename = "AGENT37_STARTER_TOKEN")]
    pub(crate) starter: &'static str,
    #[serde(rename = "OPENCLAW_STARTER_TOKEN")]
    pub(crate) legacy: &'static str,
}

#[derive(Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LifetimeSettings {
    pub(crate) auto_sleep: bool,
    pub(crate) idle_timeout_seconds: u32,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub(crate) auto_delete_seconds: Option<u32>,
}

#[derive(Deserialize)]
pub(crate) struct Instance {
    pub(crate) id: InstanceId,
    pub(crate) status: InstanceStatus,
    #[serde(flatten)]
    pub(crate) settings: InstanceSettings,
    pub(crate) metadata: Option<Metadata>,
    pub(crate) network: Value,
    pub(crate) public_ports: Vec<IgnoredAny>,
    pub(crate) created: u64,
}

impl Instance {
    pub(crate) fn has_open_network(&self) -> bool {
        self.network.as_str() == Some("allow-all")
    }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InstanceStatus {
    Provisioning,
    Running,
    Stopping,
    Stopped,
    Starting,
    Restarting,
    Updating,
    Sleeping,
    Waking,
    Failed,
    Deleting,
    Deleted,
}

#[derive(Deserialize)]
pub(super) struct InstanceList {
    pub(super) data: Vec<Instance>,
}
