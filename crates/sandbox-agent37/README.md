# sandbox-agent37

`sandbox-agent37` is the Agent37 adapter for the `sandbox-interface`
capabilities: lifecycle, resumable lifecycle, saved snapshots, image
preparation, processes, files, terminals, port ingress, and screens.
[Agent37 Cloud](https://www.agent37.com/docs/) calls a sandbox an instance.
Use this crate in the composition root that selects Agent37. Application
services should receive only the interface trait objects that they need.

`sandbox-e2b` and `sandbox-boat` are separate providers and are not
dependencies of this crate. This crate depends on `sandbox-interface`, and on
`sandbox-runtime-assets` for the atomic file writer and its reconciler. It
owns the Agent37 transport, its copy of the trusted helpers, and its wiring.

## Responsibilities

- Create one-shot and `IdleAutoPause` instances with durable operation
  identity.
- Recover uncertain creates through list reads, never through a second
  create.
- Inspect, list, and delete managed instances.
- End one-shot work at its deadline, and let Agent37 delete the abandoned
  instance later.
- Sleep and wake `IdleAutoPause` instances.
- Save snapshots as workspace templates and create instances from them.
- Prepare `IdleAutoPause` image sources: stage files, run setup and
  verification, scrub, and measure.
- Run exact argv as a restricted workload account under a trusted supervisor.
- Read and replace confined regular files through exec chunks and trusted
  helpers.
- Run terminals whose shells run as the workload.
- Give port ingress through expiring embed links.
- Run template screen helpers and confirm exact viewport resizes.

## What This Crate Does

`Agent37SandboxBackend` implements `SandboxLifecycle`,
`SandboxResumableLifecycle`, `SandboxSnapshots`, `SandboxImagePreparation`,
`SandboxProcesses`, `SandboxFiles`, `SandboxTerminals`,
`SandboxPortIngress`, and `SandboxScreens`. It does not implement
`SandboxAccountCapacity`. It offers no egress allowlist, no pause that is
sure to keep memory, and no deletion of a one-shot sandbox at its deadline.
The [remaining gaps](../../docs/agent37-adapter.md#remaining-gaps) give the
Agent37 reason for each. The
[Agent37 adapter contract](../../docs/agent37-adapter.md) states every
requirement that the code meets.

### Construction

- `Agent37AdapterConfig::new(backend_id, api_key, profiles)` validates the
  stable backend ID, one API key, and the logical profiles. It uses the
  origins `https://api.agent37.com` and `https://sandbox.agent37.app` and a
  900-second create timeout. Its `Debug` output redacts the key.
- `with_create_timeout_seconds` accepts 1 to 1,800 seconds, so that a create
  can cover a `vm` boot. `with_origins` sets both exact HTTPS origins, with
  no path, query, or fragment. `with_runtime_conventions` applies an
  `Agent37RuntimeConventions` value.
- `Agent37Profile::new(template, instance_type, region, shape, disk_gb)`
  validates a workspace template with an optional `@<revision>` pin, an
  `Agent37InstanceType`, an `Agent37Region`, a default `Agent37Shape`, and a
  disk size in GB. `with_mount_path` moves the data disk from its default
  `/workspace`. It refuses `/tmp`, `/var/tmp`, and a direct child of either,
  as the [profile rules](../../docs/agent37-adapter.md#profiles-and-templates)
  say.
- `Agent37SandboxBackend::new(config)` builds both verified HTTPS clients.
  `Agent37SandboxBackend::with_trust_root(config, pem)` also trusts a PEM
  root for a deployment with a private certificate authority. Construction
  sends no provider request.
- `with_clock` takes an `Agent37Clock` for one-shot deadlines. `with_pacer`
  takes an `Agent37Pacer` for the waits between pause and resume reads.
  Tests use both to control time without real sleeps.

Each invalid value fails with an `Agent37AdapterError` when it is built,
before any provider request. A composition root shares one backend with
`Arc`. It gives each service only the capability objects that the service
needs.

### Deployment Conventions

`Agent37RuntimeConventions::default()` holds neutral defaults. Each setter
returns `Agent37AdapterError::InvalidConvention` for an invalid value.

| Value | Setter | Default | Accepted values |
| --- | --- | --- | --- |
| Routing domain of embed links | `with_routing_domain` | `agent37.app` | A lowercase DNS name of at most 253 bytes. Each label has 1 to 63 letters, digits, or `-` and starts and ends with a letter or digit. An IP address fails. Another domain must be an active custom domain of the workspace, or every port ingress call fails. |
| Metadata key prefix | `with_metadata_key_prefix` | `sandbox` | 1 to 63 lowercase letters, digits, and `_`, starting with a letter. |
| Snapshot name prefix | `with_snapshot_name_prefix` | `sandbox-snapshot-` | 1 to 31 lowercase letters, digits, and `-`, starting with a letter. It must not start with `agent37-`. |
| Idle timeout | `with_idle_timeout_seconds` | 900 seconds | 300 to 86,400 seconds. |
| Embed link lifetime | `with_ingress_link_lifetime_seconds` | 3,600 seconds | 60 to 604,800 seconds. |
| Controller and workload accounts | `with_accounts` | `node` and `sandbox-workload` | Two different names other than `root`, each with at most 31 lowercase letters, digits, `-`, and `_`, starting with a letter. The controller must be the default user of every profile template. |
| Terminal tag prefix | `with_terminal_tag_prefix` | `sandbox-terminal-` | At most 255 bytes of ASCII letters, digits, `-`, `_`, and `.` that end with `-`. |
| Screen-helper path | `with_screen_helper_path` | `/usr/local/bin/sandbox-screen` | An absolute path of at most 255 bytes with no empty, `.`, or `..` part and no whitespace or control character. |
| Image helper and agent process names | `with_image_process_names` | `sandbox-helper` and `sandbox-agent` | Each name has 1 to 15 bytes of ASCII letters, digits, `-`, `_`, and `.`, and is not `.` or `..`. |

`Debug` output of the value redacts the screen-helper path.

Keep the metadata key prefix and the snapshot name prefix the same while
resources made under them exist. After a change of the metadata key prefix,
recovery and managed inventory miss each existing instance, and runtime
calls, pause, and resume refuse it. After a change of the snapshot name
prefix, each existing snapshot reference fails before any request, and
snapshot inventory and recovery miss each existing template.

### Profiles, Sizes, And Lifetimes

- A profile names a workspace template that the deployment owns. A name with
  the `agent37-` prefix fails, so no Agent37 system template is accepted.
- The instance type is `default`, `vm`, or `performance`, and the region is
  `us`, `eu`, or `ap-south`. The `default` type runs only in `us`.
- A provider size is one exact shape: `2x4`, `4x8`, `4x16`, `4x32`, or
  `8x64`. Only `vm` and `performance` offer `8x64`. A resource request maps
  to the smallest shape that meets every amount.
- `IdleAutoPause` instances sleep after the configured idle timeout.
  `OneShot` accepts at most 86,400 seconds.

The adapter contract gives the disk range of each shape in
[Sizes](../../docs/agent37-adapter.md#sizes) and the one-shot deadline rules
in [Lifetimes](../../docs/agent37-adapter.md#lifetimes).

### Template Requirements

Each profile template belongs to the deployment. Its default user is the
controller account, and no non-root account can use `sudo`. It has
`/bin/sh`, `/usr/bin/python3` 3.10 or later, `/usr/sbin/useradd`,
`/usr/bin/sudo`, and the GNU coreutils `/usr/bin/env`, `/usr/bin/du`, and
`/usr/bin/timeout`. Terminals also need `/bin/bash`, which the workload
account can start, and `/usr/bin/pkill` and `/usr/bin/pgrep`. It runs no
platform service of its own. Only the platform's root `sshd` on TCP port
22022 and root `agent37-init` on the abstract socket `@agent37-init` may
listen, and no other process holds a listening or datagram Unix socket, also
a private one. A
screen template also has the screen helper at the configured path.

Bootstrap also requires the data disk as a separate mount at the profile
`mount_path`. The
[template requirements](../../docs/agent37-adapter.md#profiles-and-templates)
give each rule and the bootstrap checks that refuse a template that breaks
one.

### Trusted Runtime

`src/trusted_runtime/` holds an unedited copy of the shared trusted helpers,
their Rust codecs, and their unit tests. The source is
`crates/sandbox-runtime-assets/src/trusted_runtime/` at commit `0a409dd`,
which is not on `main`. `tests/trusted_runtime/` holds the copied helper
integration tests beside the Agent37 helper tests. Its copied `mod.rs` adds
one line that registers the Agent37 mount tests, because the copied fixtures
are private to that module. The atomic writer and its
reconciler come from `sandbox-runtime-assets` on `main`, where they are
identical.

All Agent37 code lives in other modules. They hold the exec transport, the
chunked upload assembler, the framed long-poll reader, and the listener and
port guards. They also hold the self-checks, the workspace owner step, the
one-shot watchdog, and the resize launch cutoff. The terminal modules hold
the template tool check, the masked input staging, and the root wrapper
that bounds each terminal action.

Every trusted helper command runs through exec as root. The copied commands
keep their `sudo -n env -i` prefix, which works when root runs it. The
default user of the template is the controller, which runs the uploads and
cannot use `sudo`. Every trusted bootstrap checks the accounts, the
listeners, the data disk mount, and the self-checks. It refuses runtime work
when a check fails.

### Runtime Capabilities

- Processes run under a detached trusted supervisor. The adapter reads their
  framed output through named long-poll exec calls.
- A file read returns a byte range of one regular file, and a write replaces
  one file. Each moves at most 256 MiB. Uploads move in exec commands of at
  most 96 KiB, and downloads in slices of at most 256 KiB.
- The trusted atomic writer and its reconciler replace the file after they
  verify the caller's digest. An unresolved write returns
  `FileWriteUnconfirmed`.
- Pause sleeps an `IdleAutoPause` instance, and resume starts it. Each waits
  at most 300 seconds. Each successful resume then sends one exec of `true`
  to a running instance, so that the idle timer starts again.
- Snapshots are workspace templates, pinned at revision 1. Capture does not
  pause the source. Deletion removes only a template whose identity and
  single revision the adapter proves.
- Image preparation scrubs a running `IdleAutoPause` source. It measures the
  root filesystem and the data disk.
- Terminals run under the trusted terminal supervisor, and the shell runs as
  the workload. Input of up to 4 MiB travels masked in exec chunks, and one
  read returns at most 256 KiB. Restored cleanup follows the
  [restored-cleanup rules](../../docs/agent37-adapter.md#image-preparation-terminals-and-screens)
  of the adapter contract.
- Port ingress returns an expiring embed link with no credential field. The
  link cannot be revoked, and a one-shot link expires by the deadline.
- Screens run the template helper at the configured screen-helper path, and
  consumers reach them through port ingress.

## Quick Start

```rust,no_run
use std::{collections::BTreeMap, sync::Arc};

use sandbox_agent37::{
    Agent37AdapterConfig, Agent37InstanceType, Agent37Profile, Agent37Region,
    Agent37RuntimeConventions, Agent37SandboxBackend, Agent37Shape,
};
use sandbox_interface::{
    SandboxFiles, SandboxImagePreparation, SandboxLifecycle, SandboxPortIngress,
    SandboxProcesses, SandboxResumableLifecycle, SandboxScreens, SandboxSnapshots,
    SandboxTerminals,
};

# fn example(key: String) -> Result<(), Box<dyn std::error::Error>> {
let general = Agent37Profile::new(
    "deployment-sandbox@3",
    Agent37InstanceType::Default,
    Agent37Region::Us,
    Agent37Shape::TwoByFour,
    10,
)?;
let screen = Agent37Profile::new(
    "deployment-screen",
    Agent37InstanceType::Vm,
    Agent37Region::Us,
    Agent37Shape::FourByEight,
    20,
)?;
let profiles = BTreeMap::from([
    ("general".to_owned(), general),
    ("screen".to_owned(), screen),
]);
let conventions = Agent37RuntimeConventions::default()
    .with_idle_timeout_seconds(1_800)?
    .with_snapshot_name_prefix("deployment-snapshot-")?;
let config = Agent37AdapterConfig::new("agent37", key, profiles)?
    .with_runtime_conventions(conventions);
let backend = Arc::new(Agent37SandboxBackend::new(config)?);
let lifecycle: Arc<dyn SandboxLifecycle> = backend.clone();
let resumable: Arc<dyn SandboxResumableLifecycle> = backend.clone();
let snapshots: Arc<dyn SandboxSnapshots> = backend.clone();
let images: Arc<dyn SandboxImagePreparation> = backend.clone();
let processes: Arc<dyn SandboxProcesses> = backend.clone();
let files: Arc<dyn SandboxFiles> = backend.clone();
let terminals: Arc<dyn SandboxTerminals> = backend.clone();
let ingress: Arc<dyn SandboxPortIngress> = backend.clone();
let screens: Arc<dyn SandboxScreens> = backend;
# Ok(())
# }
```

Keep the API key outside every sandbox and every consumer, because it is root
on every instance of the workspace. In the Agent37 dashboard, lock the key to
the IP addresses of the servers that run the adapter. Destroy a one-shot
sandbox when its work ends, because Agent37 deletes an abandoned one only
hours after its deadline.

## Development

```bash
cargo build -p sandbox-agent37
cargo test -p sandbox-agent37
cargo test -p sandbox-agent37 --test trusted_runtime
cargo clippy -p sandbox-agent37 --all-targets -- -D warnings
cargo xtask smoke-test
```

The `agent37_control` tests use the production HTTPS clients and a local TLS
fake server. On that fake server, they run the shared lifecycle, one-shot,
resumable, snapshot, process, file, terminal, port-ingress, and screen
probes. They also run the complete conformance harness on the backend, with
no test double.

The `trusted_runtime` tests run the real helpers on Linux with real local
accounts. They need passwordless `sudo`, `/usr/bin/python3` 3.10 or later,
and `/usr/bin/unshare`. They also need an existing restricted non-root
account with its own group, which acts as the workload. Some tests run in
fresh network, PID, or mount namespaces, and no test creates an account.
Default and all-feature test runs need no provider key and contact no
Agent37, Boat, or E2B service.

The `live-agent37` feature compiles the live tests. Each live test is also
ignored, needs `AGENT37_API_KEY` and `AGENT37_TEMPLATE`, and can cost money.
Nobody has run them yet, because no Agent37 credential exists.

```bash
AGENT37_API_KEY=... AGENT37_TEMPLATE=... cargo test -p sandbox-agent37 \
  --features live-agent37 --test live_agent37 -- --ignored --test-threads=1 \
  --skip live_agent37_screen_template_starts_and_resizes

AGENT37_API_KEY=... AGENT37_TEMPLATE=... AGENT37_SCREEN_TEMPLATE=... \
  cargo test -p sandbox-agent37 --features live-agent37 --test live_agent37 \
  live_agent37_screen_template_starts_and_resizes -- --ignored
```

The general command runs every live test except the screen test. Run those
tests one at a time, so that each test stays within the workspace memory
limit. `AGENT37_TEMPLATE` names a deployment template that meets the
template requirements. The optional `AGENT37_TYPE` and `AGENT37_REGION`
select the instance type and the region. The screen command also needs
`AGENT37_SCREEN_TEMPLATE`, a screen-capable template, and the screen test
fails with a configuration error without it. Every live client follows no
redirect, and every live test cleans up what it creates.

Do not edit a file in `src/trusted_runtime/`, so that a later swap to the
shared helpers stays mechanical. Put each Agent37 change in its own module,
and wrap a copied helper when Agent37 needs other behaviour.
Record a new source commit in [Trusted Runtime](#trusted-runtime) when you
copy the helpers again.

### Key Code

- `src/config.rs` validates `Agent37AdapterConfig`: the key, the origins,
  the profiles, and the create timeout.
- `src/profile.rs` and `src/catalogue.rs` validate profiles and map size
  selections to exact shapes.
- `src/runtime_conventions.rs` validates `Agent37RuntimeConventions`.
- `src/backend/mod.rs` defines `Agent37SandboxBackend`, its constructors,
  `with_clock`, and `with_pacer`.
- `src/backend/lifecycle.rs`, `validation.rs`, and `identity.rs` create,
  recover, list, inspect, and destroy instances.
- `src/backend/access.rs` reads the instance before runtime work and applies
  the deadline and wake fences. `src/backend/mapping.rs` maps the Agent37
  status, the lifetime, the one-shot deadline, and settings drift to one
  state for inspection, that read, and each read after a refused exec.
- `src/backend/processes.rs` is the shared process entry. It validates each
  run and chooses its wake policy.
- `src/backend/resumable.rs` and `src/backend/pacing.rs` implement pause and
  resume with bounded reads.
- `src/backend/snapshots.rs` and `snapshot_identity.rs` implement saved
  snapshots on workspace templates.
- `src/backend/files.rs` and `src/runtime/file.rs` implement ranged reads,
  verified writes, and reconciliation.
- `src/runtime/export.rs` downloads and verifies the staged exports of file
  and transcript reads: the JSON object header, the slices, and the digest.
- `src/backend/images.rs`, `image_phase.rs`, and `image_scrub.rs` prepare,
  scrub, and measure image sources.
- `src/backend/ingress.rs` and `src/control/signed_url.rs` guard the port
  and mint and confirm embed links.
- `src/backend/screens.rs` runs the screen helper and classifies resizes.
- `src/backend/terminals.rs`, `terminal_operations.rs`, and
  `terminal_output.rs` create, recover, inspect, write, read, close, and
  clean up terminals. `src/runtime/terminal.rs` checks the template tools
  and starts the terminal supervisor.
- `src/process/` polls the trusted supervisor and enforces framing, limits,
  idle time, and cleanup.
- `src/runtime/` wraps the copied helpers: bootstrap, attempts, sessions,
  the port guard, and the resize cutoff. `src/runtime/helpers/` holds the
  Agent37 Python helpers.
- `src/transport/` holds the HTTPS clients, the routes, and the named exec
  client with its resend window and concurrency limits.
  `src/transport/exec_target.rs` holds the checked route of one call. After
  a refused exec, it lets a later exec of the call out only after a read
  shows `running`.
- `src/control/` holds the typed control API and its refusal mapping.
- `src/reply.rs` holds the decoder that refuses a reply whose top-level JSON
  value is not an object. The control and exec replies, their error
  objects, and the helper replies use it. The copied supervisor event lines
  and image command status do not.
- `tests/agent37_control/mod.rs` runs the HTTP contracts, the shared probes,
  and the complete harness.
- `tests/trusted_runtime/entry.rs` runs the helper tests on real local
  accounts.
- `tests/live_agent37.rs` holds the opt-in live tests.

### Related Docs

- [Agent37 adapter contract](../../docs/agent37-adapter.md).
- [Shared sandbox contract](../../docs/sandbox-contract.md).
- [Processes](../../docs/sandbox-process-contract.md).
- [File safety](../../docs/sandbox-file-safety.md).
- [Terminals and screens](../../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../../docs/sandbox-image-contract.md).
- [Transport safety](../../docs/sandbox-transport-safety.md).
- [Process diagnostics](../../docs/process-diagnostics.md).
- [Capability conformance](../../docs/sandbox-conformance.md).
- [Boat runtime contract](../../docs/boat-runtime.md), which uses the same
  trusted helper model.
- [Workspace README](../../README.md).
