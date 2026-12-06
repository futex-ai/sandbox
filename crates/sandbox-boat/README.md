# sandbox-boat

`sandbox-boat` implements the `sandbox-interface` capabilities for Boat:
lifecycle, resumable lifecycle, saved snapshots, image preparation, processes,
files, terminals, port ingress, screens, and account capacity. Use it in the
composition root that selects Boat. Application services should receive only
the interface trait objects that they need. `sandbox-e2b` is a separate
provider and is not a dependency of this crate.

## Responsibilities

- Create one-shot and `IdleAutoPause` sandboxes with durable operation identity.
- Recover uncertain starts through reads without another create.
- Inspect, list, and delete managed sandboxes without extending their TTL.
- Stop and resume `IdleAutoPause` sandboxes and keep their disk.
- Save snapshots of capture-enabled sources and restore saved snapshots.
- Prepare `IdleAutoPause` image sources: stage files, run setup and
  verification, scrub, and measure.
- Report account-eligible published sizes and exact USD hourly prices.
- Execute bounded exact argv with separate binary output and incremental events.
- Read confined regular files and replace them through trusted atomic writes.
- Run durable terminals under a trusted supervisor.
- Publish private sandbox ports with a cookie credential.
- Run template screen helpers and confirm exact viewport resizes.

## What This Crate Does

`BoatSandboxBackend` implements `SandboxLifecycle`, `SandboxResumableLifecycle`,
`SandboxSnapshots`, `SandboxImagePreparation`, `SandboxProcesses`,
`SandboxFiles`, `SandboxTerminals`, `SandboxPortIngress`, `SandboxScreens`, and
`SandboxAccountCapacity`. Composition roots share one backend with `Arc` and
inject only the capability objects that each service needs. The
[Boat adapter contract](../../docs/boat-adapter.md) and the
[Boat runtime contract](../../docs/boat-runtime.md) state the requirements.
This crate does not offer an egress allowlist, a pause that is sure to keep
memory, or port ingress on a one-shot sandbox. The
[remaining gaps](../../docs/boat-adapter.md#remaining-gaps) give the Boat
reason for each.

### Construction

- `BoatSandboxBackend::new(config)` builds the production HTTPS control client
  and trusted runtime. The backend supports every capability.
- `BoatSandboxBackend::with_trusted_runtime(config, control, runtime)` takes an
  injected `Arc<dyn BoatControlApi>` and an `Arc<BoatTrustedRuntime>`. The
  backend supports every capability.
- `BoatSandboxBackend::with_clients(config, control, runtime)` takes an
  injected control client and any `Arc<dyn BoatRuntime>`. It does not wire
  terminals, even when the runtime is a `BoatTrustedRuntime`. So every
  terminal operation of this backend fails with `BackendUnavailable`.
- `BoatTrustedRuntime::new(config, control, api)` composes the trusted runtime
  over an injected `BoatRuntimeApi`, such as `HttpsBoatRuntimeApi`.

Construction sends no provider request.

### Deployment Conventions

`BoatRuntimeConventions` holds the validated deployment values.
`BoatRuntimeConventions::default()` gives neutral defaults.
`BoatAdapterConfig::with_runtime_conventions` applies a value to the
configuration. Each fallible setter returns `BoatAdapterError::InvalidRequest`
for an invalid value.

| Value | Setter | Default | Accepted values |
| --- | --- | --- | --- |
| Routing domain of hosted ports | `with_routing_domain` | `on.boat.dev` | A DNS name of at most 253 bytes. Each label has 1 to 63 ASCII letters, digits, or hyphens and starts and ends with a letter or digit. An IP address fails. The setter stores the name in lowercase. |
| Ingress `localhost` | `with_ingress_localhost` | `false` | `true` or `false`. |
| Idle timeout | `with_idle_timeout_seconds` | 900 seconds | 1 to 2,592,000 seconds (30 days). |
| Terminal tag prefix | `with_terminal_tag_prefix` | `sandbox-terminal-` | At most 255 bytes of ASCII letters, digits, `-`, `_`, and `.` that end with `-`. |
| Screen-helper path | `with_screen_helper_path` | `/usr/local/bin/sandbox-screen` | An absolute path of at most 255 bytes with no empty, `.`, or `..` part and no whitespace or control character. |
| Image helper and agent process names | `with_image_process_names` | `sandbox-helper` and `sandbox-agent` | Each name has 1 to 15 bytes of ASCII letters, digits, `-`, `_`, and `.`, and is not `.` or `..`. |

`Debug` output of the value redacts the screen-helper path.
`BoatAdapterConfig::with_workload_user` selects the restricted workload account
separately. Its default is `sandbox-workload`.

### Lifecycle And Lifetimes

Each valid create sends one `POST /sandboxes` with `noEnv: true` and
`monitoring: false`. A one-shot create sends `snapshots: false` and its own
TTL. An `IdleAutoPause` create sends `snapshots: true` and the idle timeout as
`ttlSeconds`. Boat's create answer has no `snapshots` field, so the adapter
then reads the sandbox and requires `snapshots: true`. A mismatch is
delivery-ambiguous. A Boat create can return while the sandbox is `Creating`,
so runtime calls, resume, and resumable pause return
`SandboxStateConflict { state: Creating }` until it is `Ready`.
Each create sends the durable operation as
`Idempotency-Key`. The original owner, consumer, profile, requested size,
resolved size, deployment, network, lifetime, source identity, and correlation
values remain in labels. Recovery verifies one exact match, including the
lifetime and the `snapshots` value. Missing inventory remains pending.
Conflicting or multiple matches fail closed.

Restoration accepts a saved-snapshot name or a secret `bsh_...` share code from
another Boat account. Plain names keep their lowercase name validation.
The create request sends the exact reference in `from`. Recovery labels retain
only a SHA-256 digest of a share code.

A local create rejection returns `Error::SandboxCreateNotSent` with its typed
cause in `source`. It proves that no provider request was sent. The caller can
correct the request and start again. An uncertain create still requires
`recover_sandbox_create` with the original request. Definitive provider refusals
remain `Error::SandboxStartRefused`.

Profiles select a default published Boat size. Explicit sizing can select a
published name or minimum vCPU, memory, and disk amounts. Resource selection
chooses the smallest published size that meets all amounts, using explicit
decimal or binary units. Create performs no inventory or capacity preflight.
Account capacity filters the [published catalogue](../../docs/boat-capacity-and-refusals.md#account-capacity)
through `/limits`. The catalogue was checked on 4 November 2026.
Capacity is advisory. An eligible unknown machine type fails explicitly.
Definitive start refusals preserve typed temporary, plan, billing, and trial
reasons. Supplied retry seconds and UTC times remain separate.

Boat supports `OneShot` with positive whole seconds through 30 days, and
`IdleAutoPause` with the configured idle timeout. Six-hour one-shot requests
remain six hours. A provider trial refusal stays typed.
This crate supports `Open` egress. It rejects `Allowlist` before provider access.
Configuration rejects deployment deny rules and profiles requiring restricted
public egress. A Boat create can set a network policy other than the inherited
one only with the `network.write` action. Only Boat's `admin` preset holds that
action, and this crate does not need account administration. The
[network boundary](../../docs/boat-adapter.md#secrets-and-network-boundary)
states the rule.

### Stop And Resume

`pause_sandbox` stops a running `IdleAutoPause` sandbox with `POST /stop` and
never sends `force`. It requires `snapshots: true` and data that has not
expired. It waits up to 60 seconds for the `archived` state and confirms only
the stop that it identifies. `resume_sandbox` sends `POST /resume` with
`noEnv: true` and uses the idle timeout for a stopped sandbox. It waits up to
120 seconds for a ready sandbox. A stop keeps the disk. Memory and processes
can be lost on resume. On a one-shot sandbox, pause returns
`BackendUnavailable` before any mutation. Resume only verifies that a one-shot
sandbox is running.

Every process, file, terminal, port-ingress, image, and screen call reads the
sandbox first. A call on a stopped sandbox fails with `SandboxStateConflict`
and sends no runtime request. Runtime access and resume can only extend the
stop deadline of a running `IdleAutoPause` sandbox. They reserve at least the
idle timeout and preserve later deadlines known to the adapter. A stream also
reserves its full duration. Trusted maintenance, including restored terminal
cleanup, also reserves the helper's remaining time. Sandbox inspection and
inventory do not move the deadline.

The opening read runs without the deadline lock. A resumable deadline write
continues after its caller leaves. Later deadline writes for the same sandbox
in this process wait for the reply or transport failure within their call
budgets. See [Stop And Resume](../../docs/boat-runtime.md#stop-and-resume).

### Saved Snapshots And Deletion

The adapter derives each saved-snapshot name from the correlation name and the
operation ID of the capture. That name is the proof of creation that the
[snapshot contract](../../docs/sandbox-image-contract.md#snapshot-identity-and-sources)
requires. The adapter accepts any nonempty correlation name, because only
names derived from it reach Boat. Capture requires a source with snapshots
enabled in the same Boat account: an `IdleAutoPause` sandbox or a separately
prepared caller-owned source. One-shot adapter creates cannot be captured. A
nonempty `before` inventory or an existing derived name blocks capture with
`SnapshotReconciliationRequired`, so capture never replaces a saved snapshot.
Inventory finds the saved snapshots of a correlation by name prefix and
returns only those of the requested source. Recovery requires reconciliation
when the `before` inventory is not empty. Otherwise it reads only the name of
its own operation and checks the source. `saving` remains pending. Only
`ready` confirms a successful capture. A known failed capture retains its name
and `Failed` state so cleanup can delete it. The caller retains ownership of
the source.

Earlier adapter versions saved each snapshot under the correlation name
itself. Inspection also accepts such a name when the snapshot belongs to the
requested source. Recovery looks only for the derived name, so a capture that
an earlier version dispatched stays in progress after an upgrade. Finish each
capture before you upgrade the adapter.

Sandbox deletion derives `X-Ascii-Confirm-Delete` from its own target ID.
Each scoped DELETE includes that exact ID, including repeated requests until a
completed response or terminal 404. It never uses deletion-operation routes.
Injected transports must send `BoatHttpRequest::delete_confirmation()` as that
header when the value is present.
Saved-snapshot deletion validates its separate deleted acknowledgment.

### Transport, Processes, And Files

Transport requires an HTTPS origin or its exact `/api/v1` base. It uses that
origin and prefix for every request. It disables redirects and validates route
identifiers before adding the redacted Bearer key. Control bodies have a 1 MiB
ceiling. Each control request has a 60-second maximum. Deletion has a 60-second
absolute budget. Runtime attach uses its remaining absolute process budget. The optional additional PEM root keeps certificate and host
verification enabled. The same configured organization applies to all requests.

Process execution uses detached commands and live offset-resuming HTTPS attach.
Private typed manifests carry caller argv, cwd, and environment. Only constant
trusted source and generated identifiers appear in provider shell commands.
This avoids shell interpolation and the Linux single-argument limit. Binary
output uses bounded base64 frames with exact stdout and stderr separation.
A public start event carries the actual workload child's PID. It never carries
Boat's outer launcher PID or command ID. Release and final-ack handshakes keep
short commands available with monitoring disabled. Completion validates both
framing layers, normal supervisor exit, and HTTP EOF. Reconnect preserves
partial frames and byte offsets. Only new workload output resets idle time.

The default `user` account remains the trusted controller. Bootstrap protects
its home, creates private staging, and creates a restricted `sandbox-workload`
account when needed. `with_workload_user` selects a compatible existing account.
The workload must have no sudo rules, privileged groups, or trusted storage
access. Its child starts with a fresh environment, closed private descriptors,
cleared groups, and non-root UID/GID. Linux no-new-privileges also blocks setuid
and file-capability elevation. Restored images must preserve this boundary.
The base image needs absolute Python 3, sudo, useradd, and standard Linux PID
and file-descriptor support. Every helper uses isolated Python with site
startup disabled. Incompatible runtime images fail before caller code starts.

Native upload and download acknowledgments accept absolute paths or paths
relative to Boat's `/home/user` directory. Both use one checked path comparison.
It normalizes separators and `.` parts, rejects every `..` part, and requires
the same file inside that home directory.

Native files only transfer protected chunks of at most 4 MiB. The public
transfer bound remains 256 MiB. Trusted descriptor traversal performs final
reads and replacements. Upload assembly and atomic replacement both verify
the caller's full SHA-256 digest. The shared writer keeps private root-owned
same-filesystem temporary inodes and commit-or-revoke fences. Final files
belong to the non-root workload and preserve an existing file's mode.
An unresolved writer returns `FileWriteUnconfirmed` and retains its fence.
Normal completion and confirmed cleanup remove transient attempt staging.

### Port Ingress

`port_ingress` publishes one private port with `POST /sandboxes/{id}/host`. It
returns the upstream `https://<subdomain>-<port>.<routing domain>/` with a
`_port_auth` cookie credential. It refuses port 0 and Boat's own ports 22,
6080, 8090, 8911, and 47984 to 48010 with `InvalidPort` before any provider
request. A one-shot sandbox fails with `BackendUnavailable`, because
`POST /host` registers a route and one-shot access must not mutate. The
request never sends `public: true` and sends the configured `localhost` value.
The adapter checks the `subdomain` label. It fails closed unless Boat's answer
confirms a protected private route with the same host, the same port, and one
`_token`. A registration that Boat refuses with HTTP 400 fails with
`InvalidPort`. `Debug` output and errors omit the upstream URL and the token.

### Terminals

Terminals run under a root supervisor that the adapter starts through Boat's
HTTPS exec API. Input and transcripts move through protected native file
chunks. The shell runs as the workload in a 120 by 40 PTY with a fresh
environment that has no `ASCII_TOKEN` and no `SUDO_*` name. Every terminal has
a versioned identity record with its PID, start time, and boot ID, so a resume
on a new machine cannot match an old PID. Input accepts up to the shared limit
of 4 MiB in one call. Larger input fails with `InputTooLarge` before provider
access. Input succeeds only after the exact acknowledgment of the trusted
input helper.
Terminals need the trusted runtime that `new` and `with_trusted_runtime` wire.

### Image Preparation

`prepare_image` requires a platform owner. It validates every staged file and
command before provider access. The source must be a running `IdleAutoPause`
sandbox with `snapshots: true` for which Boat reports
`holdsCreatorLogins: false`. The adapter stages the files, then runs setup and
ordered verification as the workload through non-login shells. The scrub stops
the configured image helper and agent processes, removes `ASCII_TOKEN` from the
controller's startup files, stops workload processes, and removes only
completed adapter staging. The size measurement runs as root and never returns
a partial total.

### Screens

Screens use the template helper at the configured screen-helper path. The
sandbox must start from a screen-capable saved snapshot. `ensure_screen_stack`
runs the helper as the workload and reads its capabilities.
`resize_screen_stack` runs the helper under a supervisor that reports one of
three proven outcomes. Success needs the exact version, width, and height
acknowledgment. Consumers reach screen bridges through port ingress, so a Boat
screen template must put its bridges on ports that port ingress does not
refuse. The adapter does not use Boat's built-in desktop, because the desktop
runs as the controller account.

## Quick Start

```rust,no_run
use std::{collections::BTreeMap, sync::Arc};
use sandbox_boat::{BoatAdapterConfig, BoatProfile, BoatRuntimeConventions, BoatSandboxBackend};
use sandbox_interface::{
    SandboxAccountCapacity, SandboxFiles, SandboxImagePreparation, SandboxLifecycle,
    SandboxPortIngress, SandboxProcesses, SandboxResumableLifecycle, SandboxScreens,
    SandboxSnapshots, SandboxTerminals,
};

# fn example(key: String) -> Result<(), Box<dyn std::error::Error>> {
let profiles = BTreeMap::from([("general".to_owned(), BoatProfile {
    provider_size: "default".to_owned(),
    allow_public_egress: true,
    denied_destinations: Vec::new(),
})]);
let conventions = BoatRuntimeConventions::default().with_idle_timeout_seconds(1_800)?;
let config = BoatAdapterConfig::new("boat", "https://boat.dev", key, profiles)?
    .with_organization("personal")?
    .with_runtime_conventions(conventions);
let backend = Arc::new(BoatSandboxBackend::new(config)?);
let lifecycle: Arc<dyn SandboxLifecycle> = backend.clone();
let resumable: Arc<dyn SandboxResumableLifecycle> = backend.clone();
let snapshots: Arc<dyn SandboxSnapshots> = backend.clone();
let images: Arc<dyn SandboxImagePreparation> = backend.clone();
let processes: Arc<dyn SandboxProcesses> = backend.clone();
let files: Arc<dyn SandboxFiles> = backend.clone();
let terminals: Arc<dyn SandboxTerminals> = backend.clone();
let ingress: Arc<dyn SandboxPortIngress> = backend.clone();
let screens: Arc<dyn SandboxScreens> = backend.clone();
let capacity: Arc<dyn SandboxAccountCapacity> = backend;
# Ok(())
# }
```

The sandbox lifetime and process-call budgets are separate. A six-hour sandbox
can host an independent one-job runner. Collected calls remain limited to
300 seconds. Incremental calls remain limited to 3,600 seconds.
After writing the runner input with `write_file`, a short explicit shell argv
can launch it with redirected stdin and output:

```text
/bin/sh -c 'setsid /workspace/runner < /workspace/input > /workspace/stdout 2> /workspace/stderr &'
```

The short shell exits normally. A decoded child end prevents workload-group
termination, so the independent runner continues. The caller reads its real
output files and explicitly destroys the sandbox when the job finishes.
The original sandbox destruction deadline remains unchanged.

The key must permit the account, sandbox, saved-snapshot, command, and file
operations that the composition root uses. Port ingress also needs `host`. The
deadline update on a running `IdleAutoPause` sandbox needs `sandbox.update`.
Pause needs `sandbox.stop`, and resume needs `sandbox.resume`. Keep the key
outside the workload.

## Development

```bash
cargo build -p sandbox-boat
cargo test -p sandbox-boat
cargo test -p sandbox-boat --test trusted_runtime
cargo test -p sandbox-runtime-assets --test trusted_runtime
cargo clippy -p sandbox-boat --all-targets -- -D warnings
cargo xtask smoke-test
```

The API integration tests use production HTTPS clients and a local TLS server.
On that fake server, they run the complete conformance harness and the shared
lifecycle, one-shot, snapshot, process, file, resumable, terminal,
port-ingress, and screen probes. The two `trusted_runtime` targets run
real-account tests. The Boat target tests the Boat image token helper on real
controller startup files. It includes the fixture modules of
`sandbox-runtime-assets` through `#[path]`. The `sandbox-runtime-assets` target
tests the shared trusted helpers that Boat runs. Both targets use disposable
local directories, passwordless sudo, and distinct real controller and workload
UIDs. They change no system account. Missing local isolation support fails the
test. Default and all-feature test runs need no provider key and contact no
Boat or E2B service.

The `live-boat` feature compiles the live tests. Each live test is also
ignored, needs `BOAT_API_KEY`, and can cost money:

```bash
BOAT_API_KEY=... cargo test -p sandbox-boat --features live-boat \
  --test live_boat -- --ignored --test-threads=1 \
  --skip live_boat_saved_screen_snapshot_starts_and_resizes

BOAT_API_KEY=... BOAT_SCREEN_SNAPSHOT=... cargo test -p sandbox-boat \
  --features live-boat --test live_boat \
  live_boat_saved_screen_snapshot_starts_and_resizes -- --ignored
```

`BOAT_API_BASE` replaces the default `https://boat.dev/api/v1` base. The general
command covers port ingress, stop and resume, image preparation, and terminals.
Use the separate screen command with `BOAT_SCREEN_SNAPSHOT` set to the name of
a screen-capable saved snapshot. Every live client follows no redirect, and
every live test cleans up what it creates.

### Key Code

- `src/backend/configured.rs` defines `BoatSandboxBackend` and its constructors.
- `src/runtime_conventions.rs` validates `BoatRuntimeConventions`.
- `src/backend/capabilities.rs` dispatches lifecycle, snapshots, capacity, and port ingress.
- `src/backend/access_gate.rs` reads the sandbox and extends its deadline before runtime calls.
- `src/backend/resumable.rs` and `src/backend/resumable_stop.rs` implement resume and pause.
- `src/backend/ingress.rs` registers and confirms private ports.
- `src/backend/terminals.rs` creates, recovers, and inspects terminals.
- `src/backend/terminal_identity.rs` encodes and parses durable Boat terminal references.
- `src/backend/images.rs` and `src/backend/image_scrub.rs` prepare, scrub, and measure image sources.
- `src/backend/screens.rs` runs the screen helper and proves completion over Boat before checking the shared resize outcome.
- `src/runtime/configured.rs` implements process, file, and trusted-helper orchestration.
- `src/runtime/client.rs` decodes documented command and private-staging envelopes.
- `src/process/reader.rs` enforces framing, arrival timing, bounded queues, and cleanup.
- `src/trusted_runtime/attempt.rs` bootstraps each helper attempt, uploads its bundle, and runs the shared trusted commands over Boat.
- `src/trusted_runtime/layout.rs` holds the fixed Boat `RuntimeLayout` for the shared helpers.
- `src/trusted_runtime/helpers/image_token.py` removes `ASCII_TOKEN` from the startup files of the controller.
- `sandbox-runtime-assets` owns the shared trusted helpers, their wire codecs, and the atomic writer and reconciler.
- `src/control/api.rs` defines the typed, injectable control boundary.
- `src/transport/http.rs` enforces HTTPS, credentials, and response budgets.
- `src/transport/request.rs` validates routes and derives sandbox deletion confirmation.
- `src/catalogue.rs` owns published resources and exact prices.
- `tests/boat_control/mod.rs` runs HTTP contracts, the shared probes, and the complete harness.
- `tests/live_boat.rs` holds the opt-in live tests.

### Related Docs

- [Boat adapter contract](../../docs/boat-adapter.md).
- [Boat runtime contract](../../docs/boat-runtime.md).
- [Boat capacity and refusal contract](../../docs/boat-capacity-and-refusals.md).
- [Shared sandbox contract](../../docs/sandbox-contract.md).
- [Terminals and screens](../../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../../docs/sandbox-image-contract.md).
- [Transport safety](../../docs/sandbox-transport-safety.md).
- [Capability conformance](../../docs/sandbox-conformance.md).
- [Workspace README](../../README.md).
