//! Classification of definitive create spec refusals against the billed plan.

use sandbox_interface::{PlanSizeRefusalReason, SandboxStartRefusal};

use crate::{
    control::{
        account::AccountPlan,
        creation::{CreateMachineRequest, MachineSource},
        machine::MachineSpec,
        snapshots::Snapshot,
    },
    error::Error,
    size::InstaboxSize,
};

use super::configured::InstaboxSandboxBackend;

const PLAN_REQUIRED: SandboxStartRefusal = SandboxStartRefusal::PlanSize {
    reason: PlanSizeRefusalReason::PlanRequired,
};

/// Reads the plan and source once after a definitive create spec refusal.
pub(super) async fn classify(
    backend: &InstaboxSandboxBackend,
    request: &CreateMachineRequest,
    status: u16,
) -> SandboxStartRefusal {
    let plan = backend.control.account_plan().await;
    let snapshot = match &request.source {
        MachineSource::Template(_) => Ok(None),
        MachineSource::Snapshot(id) => {
            backend.control.get_snapshot(id).await.and_then(|snapshot| {
                if snapshot.id == *id {
                    Ok(Some(snapshot))
                } else {
                    Err(Error::InvalidResponse)
                }
            })
        }
    };
    if let (Ok(plan), Ok(snapshot)) = (plan, snapshot)
        && let Some(refusal) = from_facts(request, &plan, snapshot.as_ref())
    {
        return refusal;
    }
    from_status(request, status)
}

fn from_facts(
    request: &CreateMachineRequest,
    plan: &AccountPlan,
    snapshot: Option<&Snapshot>,
) -> Option<SandboxStartRefusal> {
    if let Some(size) = request.size {
        if snapshot.is_some_and(|snapshot| {
            snapshot.size_locked == Some(true)
                && snapshot
                    .default_spec
                    .as_ref()
                    .is_some_and(|spec| !matches_size(size, spec))
        }) {
            return Some(PLAN_REQUIRED);
        }
        if plan
            .allowed_specs
            .as_ref()
            .is_some_and(|specs| !specs.iter().any(|spec| matches_size(size, &spec.resources)))
        {
            return Some(PLAN_REQUIRED);
        }
    }

    let disallowed_lifetime = if request.delete_after_seconds.is_some() {
        plan.always_on_allowed == Some(false)
    } else {
        plan.idle_choices_seconds
            .as_deref()
            .and_then(|choices| choices.first().zip(choices.last()))
            .is_some_and(|(&first, &last)| {
                first <= last && !(first..=last).contains(&request.auto_suspend_after_seconds)
            })
    };
    disallowed_lifetime.then_some(SandboxStartRefusal::TrialAutoStopRequired)
}

fn matches_size(size: InstaboxSize, spec: &MachineSpec) -> bool {
    size.vcpus() == spec.vcpus && size.mem_mib() == spec.mem_mib
}

fn from_status(request: &CreateMachineRequest, status: u16) -> SandboxStartRefusal {
    if status == 403
        && request.delete_after_seconds.is_some()
        && matches!(&request.source, MachineSource::Template(_))
        && request
            .size
            .is_some_and(|size| size.vcpus() == 4 && size.mem_mib() == 8192)
    {
        SandboxStartRefusal::TrialAutoStopRequired
    } else {
        PLAN_REQUIRED
    }
}
