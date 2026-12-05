//! Provider observations for a 60-second one-shot sandbox.

use std::time::Duration;

use sandbox_interface::SandboxLifetime;
use serde_json::{Value, json};

/// Lifetime recorded by the fixtures in `sandbox.ttl`.
pub(crate) const ONE_SHOT_LIFETIME: SandboxLifetime = SandboxLifetime::OneShot {
    max_lifetime: Duration::from_secs(60),
};

/// Sets the latest deadline allowed for a 60-second fixture.
pub(crate) fn report_lifetime(row: &mut Value) {
    row["deleteAt"] = json!("2026-12-01T12:02:00Z");
    row["autoSuspendAfterSeconds"] = Value::Null;
    row["maxRunMinutes"] = json!(-1);
}

/// Replaces or removes one item of lifetime evidence at a time.
pub(crate) fn conflicting_evidence(valid: &Value) -> impl Iterator<Item = (&'static str, Value)> {
    [
        ("missing deadline", "deleteAt", None),
        ("null deadline", "deleteAt", Some(Value::Null)),
        (
            "late deadline",
            "deleteAt",
            Some(json!("2026-12-01T12:02:01Z")),
        ),
        ("missing creation time", "createdAt", None),
        (
            "invalid creation time",
            "createdAt",
            Some(json!("invalid timestamp")),
        ),
        (
            "idle timeout set to zero",
            "autoSuspendAfterSeconds",
            Some(json!(0)),
        ),
        ("missing idle field", "autoSuspendAfterSeconds", None),
        ("finite runtime", "maxRunMinutes", Some(json!(120))),
        ("missing runtime limit", "maxRunMinutes", None),
    ]
    .into_iter()
    .map(|(case, field, replacement)| {
        let mut row = valid.clone();
        match replacement {
            Some(value) => row[field] = value,
            None => {
                row.as_object_mut().unwrap().remove(field);
            }
        }
        (case, row)
    })
}
