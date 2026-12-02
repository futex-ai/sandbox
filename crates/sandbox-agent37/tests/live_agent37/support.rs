//! Environment configuration and cleanup shared by the ignored live tests.

use std::{collections::BTreeMap, env, fmt::Display, io, panic, sync::Mutex, time::Duration};

use futures_util::FutureExt;
use sandbox_agent37::{
    Agent37AdapterConfig, Agent37AdapterError, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37RuntimeConventions, Agent37SandboxBackend, Agent37Shape,
};
use tokio::time::timeout;
use uuid::Uuid;

use super::{control::LiveControl, sandboxes::SandboxResources, templates::SnapshotCleanup};

/// Logical profile for the deployment's general-purpose workspace template.
pub(super) const PROFILE: &str = "live";
/// Logical profile for the deployment's screen workspace template.
pub(super) const SCREEN_PROFILE: &str = "screens";
/// Billed disk mount and working directory for the conformance probes.
pub(super) const WORKSPACE: &str = "/workspace";

const SCENARIO_BUDGET: Duration = Duration::from_secs(15 * 60);

/// Test failures hold the failing stage and safe diagnostic text.
pub(super) type LiveResult<T> = Result<T, io::Error>;

/// Adds a stage to a redacted error.
pub(super) trait LiveStage<T> {
    /// Names the failed operation.
    fn stage(self, stage: &'static str) -> LiveResult<T>;
}

impl<T, E: Display> LiveStage<T> for Result<T, E> {
    fn stage(self, stage: &'static str) -> LiveResult<T> {
        self.map_err(|error| io::Error::other(format!("{stage}: {error}")))
    }
}

/// The extra template required by the screen scenario.
pub(super) enum LiveProfile {
    /// Use the general template only.
    General,
    /// Add the screen template to the configuration.
    Screen,
}

/// Clients, configuration, and resource tracking for one test.
pub(super) struct LiveCase {
    /// Production adapter used for the capabilities under test.
    pub(super) backend: Agent37SandboxBackend,
    /// Raw control-plane observations and fallback template cleanup.
    pub(super) control: LiveControl,
    /// Unique deployment that replaces the shared probes' default deployment.
    pub(super) deployment: String,
    /// Profile used for tests other than screens.
    pub(super) instance_type: Agent37InstanceType,
    /// Region used for all profiles.
    pub(super) region: Agent37Region,
    /// Configured routing and resource namespaces.
    pub(super) conventions: Agent37RuntimeConventions,
    /// Resources recorded before each instance create.
    pub(super) sandboxes: Mutex<SandboxResources>,
    /// Whether this test can have created a saved snapshot.
    pub(super) snapshot: SnapshotCleanup,
}

impl LiveCase {
    fn new(profile: LiveProfile) -> LiveResult<Self> {
        let screen_template = match profile {
            LiveProfile::General => None,
            LiveProfile::Screen => Some(required("AGENT37_SCREEN_TEMPLATE")?),
        };
        let template = required("AGENT37_TEMPLATE")?;
        let key = required("AGENT37_API_KEY")?;
        let instance_type = match optional("AGENT37_TYPE")?.as_deref() {
            None => None,
            Some("default") => Some(Agent37InstanceType::Default),
            Some("vm") => Some(Agent37InstanceType::Vm),
            Some("performance") => Some(Agent37InstanceType::Performance),
            Some(_) => {
                return Err(io::Error::other(
                    "AGENT37_TYPE must be default, vm, or performance",
                ));
            }
        };
        let region = match optional("AGENT37_REGION")?.as_deref() {
            None | Some("us") => Agent37Region::Us,
            Some("eu") => Agent37Region::Eu,
            Some("ap-south") => Agent37Region::ApSouth,
            Some(_) => {
                return Err(io::Error::other(
                    "AGENT37_REGION must be us, eu, or ap-south",
                ));
            }
        };
        let mut profiles = BTreeMap::from([(
            PROFILE.to_owned(),
            live_profile(template, instance_type.unwrap_or_default(), region)
                .stage("configure AGENT37_TEMPLATE and its type and region")?,
        )]);
        if let Some(template) = screen_template {
            profiles.insert(
                SCREEN_PROFILE.to_owned(),
                live_profile(
                    template,
                    instance_type.unwrap_or(Agent37InstanceType::Vm),
                    region,
                )
                .stage("configure AGENT37_SCREEN_TEMPLATE and its type and region")?,
            );
        }

        let run_id = Uuid::new_v4().simple().to_string();
        let deployment = format!("agent37-live-{run_id}");
        let conventions = Agent37RuntimeConventions::default()
            .with_metadata_key_prefix(format!("live_{run_id}"))
            .and_then(|value| value.with_snapshot_name_prefix(format!("live-{}-", &run_id[..24])))
            .and_then(|value| value.with_idle_timeout_seconds(300))
            .and_then(|value| value.with_ingress_link_lifetime_seconds(120))
            .stage("configure live runtime conventions")?;
        let config = Agent37AdapterConfig::new(&deployment, &key, profiles)
            .and_then(|config| config.with_create_timeout_seconds(300))
            .stage("configure live Agent37 key and profiles")?
            .with_runtime_conventions(conventions.clone());
        let control = LiveControl::new(config.control_origin().clone(), &key)?;
        let backend =
            Agent37SandboxBackend::new(config).stage("build production Agent37 clients")?;
        Ok(Self {
            backend,
            control,
            deployment,
            instance_type: instance_type.unwrap_or_default(),
            region,
            conventions,
            sandboxes: Mutex::default(),
            snapshot: SnapshotCleanup::Unused,
        })
    }
}

fn live_profile(
    template: String,
    instance_type: Agent37InstanceType,
    region: Agent37Region,
) -> Result<Agent37Profile, Agent37AdapterError> {
    Agent37Profile::new(template, instance_type, region, Agent37Shape::TwoByFour, 2)?
        .with_mount_path(WORKSPACE)
}

fn required(name: &'static str) -> LiveResult<String> {
    optional(name)?.ok_or_else(|| io::Error::other(format!("{name} is required")))
}

fn optional(name: &'static str) -> LiveResult<Option<String>> {
    match env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(Some(value)),
        Ok(_) => Err(io::Error::other(format!("{name} must not be empty"))),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => {
            Err(io::Error::other(format!("{name} must be valid UTF-8")))
        }
    }
}

/// Cleans up separately from the scenario deadline, including after a panic.
pub(super) async fn run_live(
    profile: LiveProfile,
    scenario: impl AsyncFnOnce(&mut LiveCase) -> LiveResult<()>,
) {
    let mut case = LiveCase::new(profile).expect("configure live Agent37 test");
    eprintln!("Agent37 live deployment {}", case.deployment);
    let outcome = panic::AssertUnwindSafe(timeout(SCENARIO_BUDGET, scenario(&mut case)))
        .catch_unwind()
        .await;
    let sandboxes = case.cleanup_sandboxes().await;
    let snapshots = case.cleanup_snapshots().await;
    for error in [&sandboxes, &snapshots]
        .into_iter()
        .filter_map(|result| result.as_ref().err())
    {
        eprintln!("Agent37 live cleanup: {error}");
    }
    match outcome {
        Ok(result) => result
            .stage("live Agent37 scenario deadline")
            .and_then(|result| result)
            .expect("live Agent37 scenario"),
        Err(payload) => panic::resume_unwind(payload),
    }
    sandboxes.and(snapshots).expect("live Agent37 cleanup");
}
