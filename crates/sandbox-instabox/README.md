# sandbox-instabox

Status: These parts are not built yet:
[the workload boundary, the desktop disable, and processes](../../plans/instabox-adapter.md#milestone-8-runtime-base-and-processes), [files](../../plans/instabox-adapter.md#milestone-9-files),
[terminals](../../plans/instabox-adapter.md#milestone-10-terminals), [image preparation](../../plans/instabox-adapter.md#milestone-11-image-preparation),
[port ingress](../../plans/instabox-adapter.md#milestone-12-port-ingress), [screens and the complete harness](../../plans/instabox-adapter.md#milestone-13-screens),
and [the live tests](../../plans/instabox-adapter.md#milestone-14-live-tests-and-docs).

`sandbox-instabox` is the InstaBox adapter for the `sandbox-interface`
capabilities: lifecycle, resumable lifecycle, saved snapshots, image
preparation, processes, files, terminals, port ingress, screens, and account
capacity. [InstaBox](https://instabox.sh) calls a sandbox a machine. Use this
crate in the composition root that selects InstaBox. Application services
should receive only the interface trait objects that they need.

`sandbox-e2b` and `sandbox-boat` are separate providers and are not
dependencies of this crate. This crate owns the InstaBox transport and wiring.
The trusted helpers that run inside a sandbox come from
`sandbox-runtime-assets`, which `sandbox-boat` uses too.

## Responsibilities

- Create one-shot and `IdleAutoPause` machines with durable operation identity.
- Recover uncertain creates through reads, never through a second create.
- Inspect, list, and delete managed machines.
- Suspend and resume `IdleAutoPause` machines.
- Save snapshots and create machines from them.
- Prepare image sources: stage files, run setup and verification, scrub, and
  measure.
- Report the sizes of the account with vCPU, memory, disk, and hourly price.
- Run exact argv as a restricted workload account under a trusted supervisor.
- Read and replace confined regular files through trusted helpers.
- Run terminals whose shells run as the workload.
- Publish private ports with a cookie credential.
- Run template screen helpers and confirm exact resizes.

## What This Crate Does

`InstaboxSandboxBackend` implements `SandboxLifecycle`,
`SandboxResumableLifecycle`, `SandboxSnapshots`, and `SandboxAccountCapacity`.
Composition roots share one backend with `Arc` and give each service only the
capability objects that it needs. The
[InstaBox adapter contract](../../docs/instabox-adapter.md) and the
[InstaBox runtime contract](../../docs/instabox-runtime.md) state every
requirement that the code must meet. The crate does not offer an egress
allowlist, size selection by resource amounts, a pause that is sure to keep
memory, or port ingress on a one-shot sandbox. The
[remaining gaps](../../docs/instabox-adapter.md#remaining-gaps) give the
InstaBox reason for each.

### Behaviour At The Boundary

- Each create sends one `POST /v1/machines` with an `Idempotency-Key` from the
  durable create operation. An uncertain create recovers only through reads by
  label and by machine name.
- A create that fails local validation returns `Error::SandboxCreateNotSent`
  with the typed cause in `source`. That create sends no request. A refusal
  that the [refusal table](../../docs/instabox-adapter.md#account-capacity-and-refusals)
  maps returns `Error::SandboxStartRefused`. Every other failure after
  dispatch returns `Error::BackendUnavailable`. That create is
  delivery-ambiguous and needs `recover_sandbox_create` with the original
  request.
- One-shot sandboxes accept 60 to 86,400 seconds and need a paid plan. A
  one-shot machine without its lifetime evidence is `Failed` with its machine
  ID in inspection and managed inventory, and recovery fails closed. This also
  holds for a machine whose `sandbox.lifetime` label says one-shot but whose
  `sandbox.ttl` label is missing or invalid, and managed inventory reports its
  lifetime as unknown.
  [Lifetimes](../../docs/instabox-adapter.md#lifetimes) gives that evidence and
  the result of a Free account's refusal. `IdleAutoPause` machines use the
  configured idle timeout.
- A profile names an `InstaboxSize` of vCPUs and MiB of memory.
  [Size Selection](../../docs/instabox-adapter.md#size-selection) gives the
  provider size name and the result of each size selection.
- The adapter supports `Open` egress only. It rejects `Allowlist` before
  provider access. Configuration rejects a profile that does not allow public
  egress or that has deny rules.
- Pause is an InstaBox suspend, and resume is an InstaBox resume. A resume can
  boot the machine fresh with its files. Pause waits up to 120 seconds for the
  suspend. Resume waits up to 180 seconds for a ready machine.
- A refused resume returns `Error::SandboxStartRefused`, also when its
  accepted operation fails with a refusal code. A resume operation that fails
  with `restore_failed` returns `SandboxStateConflict` with the `Failed`
  state. [Suspend And Resume](../../docs/instabox-runtime.md#suspend-and-resume)
  gives the rules.
- On a one-shot sandbox, pause returns `BackendUnavailable` before any
  mutation. Resume on a one-shot sandbox only reads the machine. Inspection
  reports a one-shot machine as `Paused` when InstaBox suspended it for low
  host memory or for idleness, the suspend triggers `memory_pressure` and
  `idle`, because the next use wakes it. See
  [Suspend And Resume](../../docs/instabox-runtime.md#suspend-and-resume).
- A saved snapshot takes the correlation name as its InstaBox name and an
  operation marker as its `description`. Recovery reads the full snapshot
  list and adopts one snapshot with that name, source, and marker. A capture
  reply without that exact marker is delivery-ambiguous. Inventory and
  inspection return `SnapshotReconciliationRequired` for a same-name snapshot
  without a marker of the form `sandbox-operation:<operation ID>`. A
  `429 quota_exceeded` capture reply returns
  `BackendSnapshotCreateOutcome::Refused`, so the caller ends the request
  without recovery.
- Destroy sends `X-Confirm-Delete` with the exact machine ID. It waits up to
  120 seconds for the delete operation to succeed or for a `404`.
- Caller work runs as a restricted non-root workload account under trusted
  helpers, because the InstaBox login user has passwordless sudo. The
  [workload boundary](../../docs/instabox-runtime.md#workload-boundary) gives
  the rules.
- A runtime call disables the built-in desktop first. It fails while the
  desktop runs or a VNC server listens on loopback. Never start the built-in
  desktop on a sandbox of this adapter.
- Port ingress returns a `__Host-instabox_port_auth` cookie credential for a
  private port. It refuses one-shot sandboxes.
- Account capacity reads `allowedSpecs` from `GET /v1/me`. It leaves out sizes
  with GPUs. It prices each size from the published vCPU and memory unit
  prices.

### Construction

A composition root builds one backend from an adapter configuration.
`InstaboxAdapterConfig::new(backend_id, api_key, profiles, conventions)`
validates the backend ID, the API key, and 1 to 32 profiles. It also takes the
validated conventions value. The origin defaults to `https://api.instabox.sh`.
`with_api_origin` selects another validated HTTPS origin, such as a local fake
server in tests. An invalid value returns `InstaboxAdapterError::InvalidRequest`.

- `InstaboxSandboxBackend::new(config)` builds the production HTTPS control
  client.
- `InstaboxSandboxBackend::with_clients(config, control)` takes an injected
  `Arc<dyn InstaboxControlApi>`.
- `ReqwestInstaboxControlApi::with_transport(transport)` decodes the control
  API over an injected `Arc<dyn InstaboxHttpTransport>`.
- `ReqwestInstaboxHttpTransport::with_settings(config, settings, extra_root_pem)`
  takes explicit budgets and an optional additional PEM root. Certificate and
  host verification stay on with that root.

Construction sends no provider request. The HTTPS client sends the key in the
`X-API-Key` header. It follows no redirect. Each control response has a 1 MiB
limit, except the snapshot list. The snapshot list reply has its own limit,
`InstaboxHttpSettings::max_snapshot_list_response_bytes`. It accepts 1 byte to
8 MiB (8,388,608 bytes), and its default is 8 MiB. That default holds about
22,000 list rows of 382 bytes, the size of a row with only the required
InstaBox snapshot fields. Longer names, descriptions, and optional fields lower
that count. A larger list gives retryable `BackendUnavailable`. Each control
request has a 60-second limit. Managed inventory, with its machine list and
its suspend-trigger reads, completes within one 60-second budget, and the end
of the budget gives retryable `BackendUnavailable`. `Debug` output of the
configuration hides the API key, the backend ID, and the profile names.

### API Key

The adapter takes one API key and keeps it outside the sandbox.
[Authentication And Transport](../../docs/instabox-adapter.md#authentication-and-transport)
gives the scopes that the key must hold for each capability.

### Deployment Conventions

`InstaboxRuntimeConventions` holds the validated deployment values.
`InstaboxRuntimeConventions::new(template_id)` requires the template and sets
neutral defaults for the other values. Each fallible setter returns
`InstaboxAdapterError::InvalidRequest` for an invalid value. So an invalid
value fails before the adapter sends a request.

| Value | Setter | Default | Accepted values |
| --- | --- | --- | --- |
| Template | `new` | None. The template is required. | 1 to 128 bytes of ASCII letters, digits, `-`, `_`, and `.` that start with a letter or digit. |
| Template version | `with_template_version` | None | The same rule as the template. A create sends `<template>@<version>` as `templateId`. |
| Routing domain of private ports | `with_routing_domain` | `instabox.tech` | A DNS name of at most 253 bytes. Each label has 1 to 63 ASCII letters, digits, or hyphens and starts and ends with a letter or digit. An IP address fails. The setter stores the name in lowercase. |
| Idle timeout of `IdleAutoPause` machines | `with_idle_timeout_seconds` | 1,800 seconds | 300 to 1,800 seconds in whole minutes. A Free account accepts only 1,800 seconds. |
| Terminal tag prefix | `with_terminal_tag_prefix` | `sandbox-terminal-` | At most 255 bytes of ASCII letters, digits, `-`, `_`, and `.` that end with `-`. |
| Screen-helper path | `with_screen_helper_path` | `/usr/local/bin/sandbox-screen` | An absolute path of at most 255 bytes with no empty, `.`, or `..` part and no whitespace or control character. |
| Image helper and agent process names | `with_image_process_names` | `sandbox-helper` and `sandbox-agent` | Each name has 1 to 15 bytes of ASCII letters, digits, `-`, `_`, and `.`, and is not `.` or `..`. |

`Debug` output of the value hides the template and its version. It redacts the
screen-helper path.

## Quick Start

```rust,no_run
use std::{collections::BTreeMap, sync::Arc};
use sandbox_instabox::{
    InstaboxAdapterConfig, InstaboxProfile, InstaboxRuntimeConventions, InstaboxSandboxBackend,
    InstaboxSize,
};
use sandbox_interface::{
    SandboxAccountCapacity, SandboxLifecycle, SandboxResumableLifecycle, SandboxSnapshots,
};

# fn example(key: String) -> Result<(), Box<dyn std::error::Error>> {
let conventions = InstaboxRuntimeConventions::new("base-template")?
    .with_idle_timeout_seconds(1_800)?;
let profiles = BTreeMap::from([("general".to_owned(), InstaboxProfile {
    size: InstaboxSize::new(4, 8192)?,
    allow_public_egress: true,
    denied_destinations: Vec::new(),
})]);
let config = InstaboxAdapterConfig::new("instabox", key, profiles, conventions)?
    .with_api_origin("https://api.instabox.sh")?;
let backend = Arc::new(InstaboxSandboxBackend::new(config)?);
let lifecycle: Arc<dyn SandboxLifecycle> = backend.clone();
let resumable: Arc<dyn SandboxResumableLifecycle> = backend.clone();
let snapshots: Arc<dyn SandboxSnapshots> = backend.clone();
let capacity: Arc<dyn SandboxAccountCapacity> = backend;
# Ok(())
# }
```

Replace `base-template` with a template that the account can use. The key
must hold the scopes that
[Authentication And Transport](../../docs/instabox-adapter.md#authentication-and-transport)
names for the capabilities that the composition root uses. Keep the key
outside the workload.

## Development

```bash
cargo build -p sandbox-instabox
cargo test -p sandbox-instabox
cargo clippy -p sandbox-instabox --all-targets -- -D warnings
cargo xtask smoke-test
```

The integration tests use the production HTTPS client and a local TLS fake
server. On that server, they run the shared lifecycle, one-shot, resumable,
and snapshot probes. Default tests need no provider key and contact no
InstaBox, Boat, or E2B service. `cargo xtask smoke-test` constructs the
backend with placeholder credentials and sends no provider request.

The `live-instabox` feature compiles the live tests. Each live test is also
ignored, reads `INSTABOX_API_KEY`, and can cost money. Every live test cleans
up what it creates. A live snapshot can take minutes to become ready.

### Key Code

- `src/backend/configured.rs` defines `InstaboxSandboxBackend` and its constructors.
- `src/config.rs` validates `InstaboxAdapterConfig` and `InstaboxProfile`.
- `src/runtime_conventions.rs` validates `InstaboxRuntimeConventions`.
- `src/size.rs` defines `InstaboxSize` and its provider size name.
- `src/error.rs` defines the adapter error that the crate exports as `InstaboxAdapterError`.
- `src/backend/lifecycle.rs` implements create, recover-only reconciliation, inspection, managed inventory, and destroy.
- `src/backend/validation.rs` validates each create request and selects its size before dispatch.
- `src/backend/spec_refusal.rs` classifies a create refused with `spec_not_allowed` from the account plan and the snapshot, with the status rule as the fallback.
- `src/backend/resumable.rs` implements pause and resume.
- `src/backend/observation.rs` reads the newest suspend trigger of a suspended one-shot machine and maps the machine's state from it.
- `src/backend/snapshots.rs` implements snapshot inventory, capture, recovery, inspection, and deletion.
- `src/backend/capacity.rs` reports the account sizes with exact hourly prices.
- `src/control/api.rs` defines the typed, injectable control boundary, `InstaboxControlApi`.
- `src/control/client.rs` implements that boundary over the HTTP transport as `ReqwestInstaboxControlApi`.
- `src/control/refusal.rs` maps create and resume refusals, also the error of a failed resume operation, to shared refusal types and reads their retry timing.
- `src/transport/http.rs` enforces HTTPS, the redacted key, no redirects, and the response bound.
- `src/transport/request.rs` validates routes and derives the delete confirmation.
- `tests/instabox_control/mod.rs` runs the HTTP contracts and the shared probes.
- `tests/instabox_control/support/fixture.rs` points the production clients at the local TLS fake server.

### Related Docs

- [InstaBox adapter contract](../../docs/instabox-adapter.md).
- [InstaBox runtime contract](../../docs/instabox-runtime.md).
- [Shared sandbox contract](../../docs/sandbox-contract.md).
- [Processes](../../docs/sandbox-process-contract.md).
- [File safety](../../docs/sandbox-file-safety.md).
- [Terminals and screens](../../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../../docs/sandbox-image-contract.md).
- [Transport safety](../../docs/sandbox-transport-safety.md).
- [Process diagnostics](../../docs/process-diagnostics.md).
- [Capability conformance](../../docs/sandbox-conformance.md).
- [Runtime assets README](../sandbox-runtime-assets/README.md).
- [Workspace README](../../README.md).
