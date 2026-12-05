# sandbox-instabox

`sandbox-instabox` is the InstaBox adapter for the `sandbox-interface`
capabilities: lifecycle, resumable lifecycle, saved snapshots, image
preparation, processes, files, terminals, port ingress, screens, and account
capacity. [InstaBox](https://instabox.sh) calls a sandbox a machine. Use this
crate in the composition root that selects InstaBox. Application services
should receive only the interface trait objects that they need.

`sandbox-e2b` and `sandbox-boat` are separate providers and are not
dependencies of this crate. This crate owns the InstaBox transport and wiring.
The shared trusted helpers that run inside a sandbox come from
`sandbox-runtime-assets`, which `sandbox-boat` uses too. This crate adds four
InstaBox helpers. `boundary.py` checks the workload boundary and disables
the built-in desktop. `image_ports.py` and `image_swap.py` run the InstaBox
image scrub steps. `port_tokens.py` keeps private-port token records in
root-only storage.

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
`SandboxResumableLifecycle`, `SandboxSnapshots`, `SandboxImagePreparation`,
`SandboxProcesses`, `SandboxFiles`, `SandboxTerminals`, `SandboxPortIngress`,
`SandboxScreens`, and `SandboxAccountCapacity`.
Composition roots share one backend with `Arc` and give each service only the
capability objects that it needs. The
[InstaBox adapter contract](../../docs/instabox-adapter.md), the
[InstaBox runtime contract](../../docs/instabox-runtime.md), and the
[InstaBox terminals, images, and screens](../../docs/instabox-terminals-images-and-screens.md)
page state every requirement that the code must meet. The crate does not
offer an egress allowlist, size selection by resource amounts, a pause that is
sure to keep memory, or port ingress on a one-shot sandbox. The
[remaining gaps](../../docs/instabox-adapter.md#remaining-gaps) give the
InstaBox reason for each.

### Behaviour At The Boundary

- Each create sends one `POST /v1/machines` with an `Idempotency-Key` from the
  durable create operation. An uncertain create recovers only through reads by
  label and by machine name.
- A create that fails local validation returns `Error::SandboxCreateNotSent`
  with the typed cause in `source`. That create sends no request. A refusal
  that the [refusal table](../../docs/instabox-capacity-and-refusals.md#start-refusals)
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
  mutation. Resume on a one-shot sandbox uses read-only checks. See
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
- Before any runtime request, each process, file, and terminal call reads the
  machine by its exact ID. A ready machine goes on. A suspended machine goes
  on only when its newest operation in `GET /v1/machines/{id}/logs` is a
  succeeded `suspend` with the trigger `memory_pressure`, or with the trigger
  `idle` on an `IdleAutoPause` machine. InstaBox wakes such a machine when the
  call uses it. In every other state, the call returns `SandboxStateConflict`
  and sends no runtime request. A read-only exec accepts only a ready machine,
  so it never wakes a suspended one. A screen resize with an initialization
  deadline also accepts only a ready machine, because bounded initialization
  must not resume a sandbox. The adapter never sends `wake` or `resume` by
  itself.
- Inspection, inventory, and recovery report a one-shot machine that InstaBox
  suspended for low host memory as `Paused`, and as `Creating` while a call
  wakes it. They report a one-shot machine that InstaBox suspended or stopped
  for another reason as `Failed`.
- Caller work runs as the restricted non-root account `sandbox-workload` under
  trusted helpers, because the InstaBox login user has passwordless sudo. The
  login user in the machine's `guestUser` is the trusted controller. Its home
  is `/data/home`, and its private staging is `/data/home/.sandbox-instabox`.
  The root-owned trusted state is `/data/.sandbox-instabox`, and the workspace
  is `/workspace`. A `root` or invalid login user returns `Error::Internal`
  before any runtime request. The
  [workload boundary](../../docs/instabox-runtime.md#workload-boundary) gives
  the rules.
- One exec prepares each process call, each file call, and each trusted helper
  that a terminal call runs. It runs the shared bootstrap and the InstaBox
  boundary helper. A private request bundle whose base64 fits the 1 MiB stdin
  limit of InstaBox exec travels on the stdin of that exec. A larger bundle
  travels in one verified `PUT /v1/machines/{id}/files` into private staging
  after that exec. The helper refuses work while the built-in desktop runs:
  display `:1` has an X socket, a server listens on loopback port 5901, or a
  `tigervncserver@` unit is active. It does not stop a running desktop. Then
  it holds display `:1` with root-owned X lock files and masks the
  `tigervncserver@` units. It also refuses work when the controller home is
  not private, or when the workload can write a login profile file, read the
  port-agent credential, or read or enter the secrets directory. A refusal
  returns `Error::Internal` for processes, files, and terminals. Never start
  the built-in desktop on a sandbox of this adapter.
- Processes run under the shared detached supervisor, so neither the
  600-second exec limit of InstaBox nor a closed exec stream ends them. An
  attach helper streams the event log as base64 frames over SSE exec. It
  reconnects at the exact byte offset before that limit. The shared limits
  apply: 300 seconds for a collected or read-only call and 3,600 seconds for a
  stream. The start event carries the PID of the workload child, and stdout
  and stderr keep every byte.
- A file call checks its root, path, and size before provider access, with the
  same rules as `sandbox-boat`. The root is `/` or an absolute path, and the
  path is relative. Neither can have an empty, `.`, or `..` part or a NUL
  byte, and each has at most 4,096 bytes. A payload or a read range has at
  most 256 MiB. A read, and a write that its writer confirms, return within
  300 seconds. Access, preparation, transfer, and the writer stop 5 seconds
  before that deadline, at 295 seconds. So the cleanup of private staging,
  which has its own 5 seconds, finishes before the call returns its result.
  A file call whose preparation fails also returns within 300 seconds,
  because its bounded abandon of the attempt has the same 5 seconds. A write
  that its writer does not confirm can return up to 5 seconds after the
  300 seconds, at 305 seconds. After the 295 seconds it runs one reconcile
  request of up to 5 seconds and then the cleanup of up to 5 seconds. When
  the writer result is unknown and reconciliation cannot prove the outcome,
  the write returns
  `FileWriteUnconfirmed` within 300 seconds, with no cleanup, and its
  private staging stays in place.
- A write of at most 786,432 bytes (768 KiB) sends its payload inline as base64
  on exec stdin. That is the largest payload whose base64 fits the 1 MiB stdin
  limit of InstaBox exec. A larger write uploads chunks of at most 4 MiB with
  `PUT /v1/machines/{id}/files` into private staging. A read exports chunks of
  at most 4 MiB into private staging, and the adapter downloads each chunk with
  `GET /v1/machines/{id}/files/content`. The adapter checks the size of every
  chunk and the SHA-256 digest of the whole payload. The InstaBox file routes
  never get a caller path. Trusted helpers do the final read and the atomic
  replacement, and the workload owns the final file. A write whose result the
  adapter cannot prove returns `FileWriteUnconfirmed`.
- Each terminal has one detached root supervisor, which the adapter starts
  through exec. The shell runs as `sandbox-workload`. Each terminal has a
  versioned identity record with the PID, start time, and boot ID of its
  supervisor. Input accepts at most 4 MiB in one call. Larger input fails with
  `Error::InputTooLarge` before provider access. Input of at most 786,432
  bytes (768 KiB) travels as base64 on the stdin of the input helper's exec.
  Such input never waits on disk before delivery. Input above 786,432 bytes
  travels in one verified `PUT /v1/machines/{id}/files` upload into private
  controller staging. Input succeeds only after the exact acknowledgment of
  the input helper. An uncertain result returns `Error::DeliveryUnknown`. In
  one exec, an output read checks the identity record, opens the transcript
  under the same storage lock, and exports the requested range into private
  staging. So the state, the size, and the bytes of one read come from one
  check of the terminal. A read with a wait waits for new output inside that
  exec. That exec holds one slot of the InstaBox pool of exec and file
  requests for up to the wait, at most 30 seconds. The adapter then downloads
  the chunks and checks their sizes and digest. A read whose transcript is
  gone returns `Error::NotFound` for the terminal in every terminal state.
  The input helper removes staged input after delivery and after a failure
  that it detects. When neither the input helper nor the adapter's cleanup
  can run, for example because the machine is suspended after the upload,
  the input stays in private controller staging. Today only machine deletion
  removes it, and a saved snapshot of that machine can contain it. The same
  is true for a transcript range that the adapter exported and could not
  clean up. Create, recovery, input, and close each have a 45-second budget.
  An inspection has 20 seconds. An output read has the wait plus 20 seconds.
  Restored cleanup has 300 seconds. The transcript path, `provider_log_path`,
  is `/data/.sandbox-instabox/terminals/<terminal ID>.log`. After a resume
  that boots fresh, an old terminal reports `Exited` and keeps its
  transcript. Restored cleanup stops the terminal supervisors and removes all
  terminal storage. It also stops `sandbox-drive-*` helpers, unmounts
  `/drives/me`, and removes `/tmp/sandbox-drive`.
  [Terminals](../../docs/instabox-terminals-images-and-screens.md#terminals) gives the rules.
- A full InstaBox pool of exec and file requests (`429 quota_exceeded`) gives
  retryable `BackendUnavailable`. So does a machine that stops running after
  the state check (`409 machine_not_running`). During a stream, either reply
  ends the stream with `TransportFailure`.
- `prepare_image` requires a platform owner. Another owner returns
  `PlatformOwnerRequired` before any other check. Before any provider request,
  the adapter checks each input file with the root, path, and size rules of a
  file write. It also checks that setup and each verification command, with
  the capture wrapper, fit the shared argv limit of 128 KiB. A larger command
  returns `CommandTooLarge`. The source must be an `IdleAutoPause` machine. The
  first provider request reads the source. A browser-session source returns
  `RuntimeConsumerRequired` first, as capture does, whatever its lifetime.
  Another source whose labels do not give that lifetime returns
  `SandboxStateConflict` with the `Failed` state. A refused source gets no
  runtime request. The adapter writes the input files in request order with
  its own `write_file`. Then setup and each verification command run in order
  as the workload in a non-login `/bin/sh`, with 300 seconds each. A
  failure returns `ImageSetupFailed` or `ImageVerificationFailed` with only the
  exit and capture facts and with the source in `retained_sandbox`. The scrub
  steps and the measurement run as root and share one 300-second budget. Each
  step reads the machine first. A manual suspend fails the step with
  `SandboxStateConflict`. A machine that InstaBox suspended for idleness wakes
  on use. A failed scrub step returns `ImageScrubFailed`, and a failed
  measurement returns `ImageSizeUnavailable`. A full exec pool also gives these
  errors, not `BackendUnavailable`. Neither error carries command text, paths,
  or output.
  [Image Preparation](../../docs/instabox-terminals-images-and-screens.md#image-preparation)
  gives the scrub steps and the measured filesystems.
- Port ingress refuses ports 0 to 1023, 5901, and 6768 with `InvalidPort`
  before any provider request. Each call has a 60-second budget. It reads the
  machine first and applies the state rules of process and file calls. Then a
  machine whose lifetime is not `IdleAutoPause`, such as a one-shot sandbox,
  fails with `BackendUnavailable` before any port route request or exec. The
  adapter lists ports with `GET /v1/machines/{id}/ports`. It publishes with
  `POST /v1/machines/{id}/ports` and the body `{"port":N,"access":"private"}`.
  A rotation adds `"rotateToken":true`. A publish sends no `Idempotency-Key`.
  The upstream is `https://<port>-<machine id without m_>.<routing domain>/`.
  The routing domain comes from configuration. A provider URL only confirms
  this host. The credential is the cookie `__Host-instabox_port_auth` with the
  raw `ibp_` token. `Debug` output hides the token and the upstream URL.
- The token store is `/data/.sandbox-instabox/ports` in the root-owned trusted
  state. It belongs to root and has mode `0700`. It holds one record for each
  port. Each record belongs to root and has mode `0600`. A root helper does
  every read and write under an exclusive lock. It refuses a directory or a
  record that is a symlink or has another owner or mode. The helper gets and
  returns the token only on exec stdin and stdout. The token never travels in
  a command line, because the workload can read command lines.
- A call returns the stored token while the record names the private
  publication ID that InstaBox lists for the port. InstaBox gives a port a new
  publication ID after each rotation, access change, or unpublish. After each
  read of a stored token, the call lists the ports again. It returns the token
  only when InstaBox still lists the same private publication ID. Otherwise it
  starts again with a new listing. When the record is missing or names another
  publication, the call takes a 30-second lease on the record and lists the
  ports again. When that listing names the publication of the record, the call
  reads the stored token and makes the same check after the read. Otherwise it
  rotates the token of a port that InstaBox lists as private. It publishes a
  port that InstaBox lists as public or does not list. It also rotates when a
  publish returns no token. It stores the new token and publication ID only
  when the record still names its lease.
- A call never starts a publish or a rotation more than 30 seconds after it
  asks for the lease. The root helper measures each lease on the monotonic
  clock of the machine and keeps the boot ID of the machine with it. So a
  change of the wall clock does not shorten a lease. A lease that another call
  took before a restart of the machine lasts 30 more seconds after the first
  call that finds it. A call that finds the active lease of another call waits
  for it within its budget, also when the record names the listed publication.
  Then it reads the stored record. A call that cannot get the record within its
  budget fails with retryable `BackendUnavailable`. When a call fails while it
  can hold the lease, it tries to release the lease within a separate 5-second
  bound. A cancelled call leaves its lease to expire.
  [Port Ingress](../../docs/instabox-runtime.md#port-ingress) gives the rules.
- `ensure_screen_stack` and `resize_screen_stack` read the machine first. Then
  they run the template helper at the configured screen-helper path as
  `sandbox-workload`. Ensure runs the `ensure` action of the helper with 300
  seconds and its `capabilities` action with 15 seconds. A resize runs under the
  trusted supervisor and accepts only the three proven outcomes of the E2B
  contract. A resize without a deadline has 15 seconds in total, and the helper
  gets 12 of them. A resize with a deadline has the time left until that
  deadline, at most 18 seconds, in total, and the helper gets that total less 3
  seconds. The supervisor starts the helper's time just before it starts the
  helper, so access, preparation, and launch can use part of the 3 seconds that
  the total keeps for the stop of the helper. The cleanup after the run is not
  part of the total: each cleanup request has its own 5-second limit, so the
  result of a resize can arrive after its total. A deadline that leaves no time
  for the helper returns `BackendUnavailable` before any provider request. A
  resize that fails before the supervisor can start the helper, or whose start
  step InstaBox refuses with a confirmed reply, returns the typed error of that
  failure, such as retryable `BackendUnavailable` for a full exec pool. Every
  other resize that ends without a proven outcome returns
  `ScreenViewportResizeUnconfirmed`. The adapter never uses the built-in desktop
  for screens.
  [Screens](../../docs/instabox-terminals-images-and-screens.md#screens) gives
  the rules.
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

- `InstaboxSandboxBackend::new(config)` builds the production HTTPS transport.
  The backend uses it for the control API and for the runtime routes: exec, SSE
  exec, and the private file routes. Runtime requests use a separate client
  with the same HTTPS, origin, and redirect rules. That client has no control
  read timeout, so a quiet helper can use its whole request budget. A
  non-streaming exec asks InstaBox for keepalive bytes while it waits.
- `with_clock` takes an `Arc<dyn InstaboxClock>` that tells the time against
  which the backend compares a one-shot `deleteAt`. The default is the system
  clock. Tests use a fixed clock.
- `InstaboxSandboxBackend::with_runtime_transport(config, control, runtime)`
  takes an injected `Arc<dyn InstaboxControlApi>` and an injected
  `Arc<dyn InstaboxRuntimeTransport>`. `ReqwestInstaboxHttpTransport`
  implements both `InstaboxHttpTransport` and `InstaboxRuntimeTransport`, so
  one transport can serve the control client and the runtime.
- `InstaboxSandboxBackend::with_clients(config, control)` takes an injected
  `Arc<dyn InstaboxControlApi>` and no runtime transport. So its process,
  file, terminal, port-ingress, and screen calls return `BackendUnavailable`.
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
`Debug` output of runtime requests and replies hides commands, stdin, file
paths, digests, file bytes, and process output.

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
    SandboxAccountCapacity, SandboxFiles, SandboxImagePreparation, SandboxLifecycle,
    SandboxPortIngress, SandboxProcesses, SandboxResumableLifecycle, SandboxSnapshots,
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
let images: Arc<dyn SandboxImagePreparation> = backend.clone();
let processes: Arc<dyn SandboxProcesses> = backend.clone();
let files: Arc<dyn SandboxFiles> = backend.clone();
let ingress: Arc<dyn SandboxPortIngress> = backend.clone();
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
cargo test -p sandbox-instabox --test runtime_boundary
cargo test -p sandbox-instabox --test runtime_image
cargo test -p sandbox-instabox --test runtime_port_tokens
cargo clippy -p sandbox-instabox --all-targets -- -D warnings
cargo xtask smoke-test
```

The integration tests use the production HTTPS client and a local TLS fake
server. On that server, they run the shared lifecycle, one-shot, resumable,
snapshot, process, file, terminal, port-ingress, and screen probes. They also
run the complete shared backend harness with every capability from the
adapter. That harness holds the shared image probe.

The fake server also answers exec, SSE exec, the operation log, the private
file routes, and the port routes. It acts out the trusted helper actions from
the exact commands and bundles that the adapter sends. It answers each image
helper step with its acknowledgment and records the step and its arguments.
It also acts out the port-token helper from its exact command and stdin
manifest.

Default tests need no provider key and contact no InstaBox, Boat, or E2B
service. `cargo xtask smoke-test` constructs the backend with placeholder
credentials and sends no provider request.

The `runtime_boundary` target runs the InstaBox boundary helper as root on the
local host. The current user is the controller and must not be root. The
target uses disposable directories, a stand-in `systemctl`, and the `nobody`
account as the workload. It changes no system account and starts no
desktop. It needs Linux, passwordless `sudo`, and Python 3.10 or later at
`/usr/bin/python3`. A host without them fails the target. The plain
`cargo test -p sandbox-instabox` command runs this target too.

The `runtime_image` target runs the InstaBox image steps as root on the local
host: the port-token removal, the port-agent check, and the swapfile step. As
in `runtime_boundary`, the current user is the controller and must not be
root, and the `nobody` account is the workload. The target uses disposable
directories, a stand-in `swapoff`, and a stand-in swaps table. It never turns
real swap on or off. It has the same host needs as `runtime_boundary`: Linux,
passwordless `sudo`, and Python 3.10 or later at `/usr/bin/python3`. The plain
`cargo test -p sandbox-instabox` command runs this target too.

The `runtime_port_tokens` target runs the port-token helper as root against
disposable directories under `/var/lib`. It uses a fixed helper clock. The
current user is the controller and must not be root. Like `runtime_boundary`,
the target needs Linux, passwordless `sudo`, and Python 3.10 or later at
`/usr/bin/python3`. The plain `cargo test -p sandbox-instabox` command runs
it too.

The `live-instabox` feature compiles the `live_instabox` test target. A build
without the feature skips the target. Each of its 13 tests is also ignored.
`cargo xtask check` and CI compile the target, because they use
`--all-features`. They run no ignored test. So they make no InstaBox call. A
live run can cost money.

The general command runs 12 tests, one at a time. It skips the screen test by
name:

```bash
INSTABOX_API_KEY=... cargo test --locked -p sandbox-instabox \
  --features live-instabox --test live_instabox -- --ignored --nocapture \
  --test-threads=1 --skip live_instabox_saved_screen_snapshot_starts_and_resizes
```

The screen command runs only the screen test:

```bash
INSTABOX_API_KEY=... INSTABOX_SCREEN_SNAPSHOT=... cargo test --locked \
  -p sandbox-instabox --features live-instabox --test live_instabox \
  live_instabox_saved_screen_snapshot_starts_and_resizes -- --ignored --nocapture
```

The tests read these environment variables:

- `INSTABOX_API_KEY` is required. Without it, each test fails with
  `INSTABOX_API_KEY is required`. The key needs the scopes of every
  capability.
  [Authentication And Transport](../../docs/instabox-adapter.md#authentication-and-transport)
  lists them.
- `INSTABOX_API_BASE` replaces the default API origin,
  `https://api.instabox.sh`.
- `INSTABOX_TEMPLATE` replaces the default template, `agent-browser`.
- `INSTABOX_SCREEN_SNAPSHOT` is for the screen test only. Set it to the ID of
  a screen-capable saved snapshot.
  [Screens](../../docs/instabox-terminals-images-and-screens.md#screens) says
  what such a snapshot needs. The live tests keep the default screen-helper
  path, `/usr/local/bin/sandbox-screen`. Without the variable, the screen test
  fails with a configuration error before any InstaBox call.

A variable that is set but is not valid UTF-8 fails the setup with an error
that names the variable, before any InstaBox call. The tests never print the
value of a variable.

The tests use one profile with the smallest size, `2vcpu-4096mib`: 2 vCPUs and
4,096 MiB of memory. `IdleAutoPause` machines have an idle timeout of 600
seconds. The one-shot machines of the shared probes have a lifetime of 60
seconds. The one-shot lifetime test uses a lifetime of 300 seconds. The
snapshot and image tests restore at `2vcpu-4096mib`. The screen test creates
its machine from the given snapshot without a size. A live snapshot can take
minutes to become ready. So the tests wait up to 600 seconds for each
snapshot.

The general command covers these behaviours:

- The shared lifecycle and one-shot probes.
- One-shot lifetime evidence. InstaBox reports `autoSuspendAfterSeconds: null`,
  `maxRunMinutes: -1`, and a `deleteAt` no later than `createdAt` plus the
  lifetime plus 60 seconds. The adapter reports the machine as `Ready`.
- Account capacity that offers `2vcpu-4096mib`.
- The shared resumable probe, and a file that stays after a suspend and a
  resume of the same machine.
- Snapshot capture and inspection, and a restore to a new machine that holds
  the file of the source.
- Image preparation on a source with a private port, then a capture and a
  restore that keep the prepared file. Before the preparation, a second
  port-ingress call returns the same credential, so a token record exists.
  After the capture, InstaBox still lists the same private publication for
  the port, and a port-ingress call on the source returns a new credential.
  So no record named that publication: the scrub removed the record, and
  the snapshot holds no port token.
- The shared process probe with collected and streaming processes, and the
  shared file probe.
- A file of 5 MiB and 17 bytes that uses the staged upload and chunked reads,
  a read of one range of that file, and one read-only exec.
- The shared terminal probe, a transcript that stays readable after two close
  calls, and a new terminal after a suspend and a resume.
- A terminal read with no wait that returns the shell output within its
  adapter budget of 20 seconds. The test prints the time of the create,
  inspect, input, read, and close calls beside the adapter budget of each
  call.
- The shared port-ingress probe, and one real HTTPS request with the
  `__Host-instabox_port_auth` cookie to a server that the test starts in the
  sandbox. A second call for the same port returns the same upstream and the
  same credential. A request without the cookie gets a 4xx status.

The general command creates 16 machines, 2 snapshots, and 3 private port
publications, one test at a time. The screen command creates 1 machine from
the given snapshot.

Each test records each create before it sends it. So cleanup can also find a
machine or a snapshot when the result of its create is unknown. Cleanup
deletes such a snapshot only when it carries the exact operation marker of its
capture. When cleanup cannot find the result of such a create, it fails. It
prints the correlation name of the capture or the operation ID of the machine
create, so that a person can look for it. After a pass or a failure, the test
deletes its machines and snapshots. A `404` or the `Destroyed` state proves
the deletion of a machine. A `404` proves the deletion of a snapshot. Then the
test checks that the managed inventory of its deployment ID holds no machine
in a state other than `Destroyed`. A cleanup failure also fails the test.
Terminals and port publications end with the deletion of their machine.

The adapter sends a deletion deadline only for a one-shot machine. InstaBox
deletes a one-shot machine at that deadline. An `IdleAutoPause` test machine
has no deadline. When a run stops before its cleanup, for example because
someone kills the process, its `IdleAutoPause` machines and its snapshots
stay. InstaBox suspends such a machine after 600 idle seconds. A person must
delete the leftover machines and snapshots. The tests print each deployment
ID and each machine and snapshot ID. The deployment ID is the value of the
`sandbox.deployment` label. The commands pass `--nocapture`. So the test
harness shows this output during the run, also for a test that passes and
for a run that someone kills. The output also gives the time of each
terminal call and the measured one-shot deadline.

The tests print IDs, HTTP statuses, sizes, and times. They print a provider
error code only when it is in a fixed list of the codes that the adapter
handles. They never print the key, a port token, an upstream URL, a command,
process output, file bytes, or terminal bytes. Every live client follows no
redirect.

The suite does not cover these cases:

- The daily start cap, `extra_starts_daily_cap`. A test must start more
  machines than the account allows in one day. That costs money. A
  fake-server test checks a resume that InstaBox refuses with
  `machine_cooldown` and this reason.
- A failed resume operation, such as `restore_failed`. It needs a provider
  fault. A fake-server test checks a resume operation that fails with
  `restore_failed`.
- Other provider refusals and faults, such as a full exec pool. The
  fake-server tests check them.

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
- `src/backend/clock.rs` defines `InstaboxClock`, the time source of one-shot expiry.
- `src/backend/snapshots.rs` implements snapshot inventory, capture, recovery, inspection, and deletion.
- `src/backend/capacity.rs` reports the account sizes with exact hourly prices.
- `src/backend/access_gate.rs` reads the exact machine and checks its state and login user before the first runtime request.
- `src/backend/wake.rs` reads the newest operations of a machine to prove a suspend that wakes on use.
- `src/backend/processes.rs` and `src/process/` run collected, streaming, and read-only processes over the detached supervisor, with SSE framing, output bounds, cleanup, an access policy and output accounting for each call, and a private launch result that tells a resize whether the workload could have started.
- `src/backend/files.rs` and `src/files/` check file requests and run bounded reads and atomic writes with inline or chunked payloads.
- `src/backend/terminals.rs` and `src/terminal/` create, recover, inspect, and close terminals, deliver exact input, read transcript ranges, and run restored cleanup.
- `src/backend/images.rs` implements `SandboxImagePreparation` and adds the retained source to setup and verification errors.
- `src/backend/image_source.rs` checks each input file with the file-write rules and requires the `IdleAutoPause` lifetime of the source.
- `src/backend/image_phase.rs` checks setup and verification commands against the argv limit and runs each one under the capture wrapper.
- `src/backend/image_scrub.rs` composes the image helper source with the InstaBox extension and runs the ordered scrub steps and the measurement as root under one 300-second budget.
- `src/backend/ingress/` implements port ingress, checks each port listing and publish reply, and publishes or rotates only under its lease.
- `src/backend/screens.rs` runs the `ensure` and `capabilities` actions of the screen helper on the collected process path and runs each resize under the shared resize supervisor on the streaming process path, with ready-only access for a resize with a deadline and the typed error for a resize that did not start.
- `src/trusted_runtime/` builds the checked layout of each login user, prepares each attempt with one bootstrap exec and, for a large bundle, one staged upload, and owns bounded attempt cleanup.
- `src/trusted_runtime/attempt/terminal.rs` builds the detached supervisor launch, the waiting read of the record and the transcript range, and the inline or staged input delivery of a terminal attempt.
- `src/trusted_runtime/helpers/boundary.py` refuses a running desktop, disables the desktop, and checks the workload's access to the login profiles and credentials.
- `src/trusted_runtime/helpers/image_ports.py` removes the port-token store and checks that the workload cannot read or own the port-agent credential.
- `src/trusted_runtime/helpers/image_swap.py` turns an active swapfile off and zeroes every byte of it in place.
- `src/trusted_runtime/port_tokens.rs` and `src/trusted_runtime/helpers/port_tokens.py` keep the token record and the lease of each port in root-only state.
- `src/runtime/` decodes the exec result and keeps only sizes and exit facts in `Debug` output.
- `src/control/api.rs` defines the typed, injectable control boundary, `InstaboxControlApi`.
- `src/control/client.rs` implements that boundary over the HTTP transport as `ReqwestInstaboxControlApi`.
- `src/control/refusal.rs` maps create and resume refusals, also the error of a failed resume operation, to shared refusal types and reads their retry timing.
- `src/control/logs.rs` decodes the recent operations of a machine and leaves its console output unread.
- `src/control/ports.rs` lists and publishes ports and keeps the token and the URLs out of `Debug` output.
- `src/transport/http.rs` enforces HTTPS, the redacted key, no redirects, and the response bound.
- `src/transport/request.rs` validates routes and derives the delete confirmation.
- `src/transport/runtime.rs` defines `InstaboxRuntimeTransport` and sends bounded exec and SSE exec requests with no replay. `src/transport/runtime_files.rs` transfers private staging chunks and verifies each acknowledgment and length.
- `tests/instabox_control/mod.rs` runs the HTTP contracts and the shared probes.
- `tests/instabox_control/runtime_process_tests.rs` and `file_tests.rs` run the shared process and file probes. The other `runtime_*` and `file_*` test files cover runtime access, wake evidence, faults, timing, reconciliation, and a result that waits for its staging cleanup inside the 300-second file budget.
- `tests/instabox_control/terminal_lifecycle_tests.rs` runs the shared terminal probe and tests create, recovery, the launch, and restored cleanup.
- The other `tests/instabox_control/terminal_*_tests.rs` files test the machine gate, input bounds and delivery, output waits, failed capture, cancellation, record checks, and timing.
- `tests/instabox_control/complete_conformance_tests.rs` runs the complete shared backend harness, which holds the shared image probe, with the backend for every capability of the harness, and checks one restored-terminal cleanup on each restore and the terminal identity read, input, and output read on the ordinary source.
- The `tests/instabox_control/image_*` test files cover input checks, the source lifetime, the phase order, phase failures, and scrub access.
- `tests/instabox_control/ingress_tests.rs` runs the shared port-ingress probe and covers reuse, rotation, and redaction. `ingress_timing_tests.rs` covers the lease wait and the lease window, and `ingress_validation_tests.rs` covers refusals and reply checks.
- `tests/instabox_control/screen_conformance_tests.rs` runs the shared screen probe and checks that the probe deletes the restored machine after a success and after a failed resize.
- `tests/instabox_control/screen_stack_tests.rs` tests ensure, capability discovery and its fallback after a refused reply, a failed exit, an overflow, or a refused discovery exec, and the machine gate of screen calls.
- `tests/instabox_control/screen_resize_tests.rs` tests the result of each resize outcome.
- `tests/instabox_control/screen_resize_deadline_tests.rs` tests the exact supervisor arguments and the launch cutoff in both deadline modes, the 18-second cap, and the ready-only refusal of a resize with a deadline.
- `tests/instabox_control/screen_resize_launch_tests.rs` tests a quota refusal, a lost reply, and a failed exit of the runner start before `release`, an expired attach before `release`, a confirmed quota refusal of `release`, and a lost `release` reply.
- `tests/instabox_control/screen_support.rs` builds the screen fixture with a custom screen-helper path, and holds the exec suffixes of the runner start and `release` and the quota refusal that the screen tests share.
- `tests/instabox_control/support/fixture.rs` points the production clients at the local TLS fake server.
- `tests/instabox_control/support/runtime_routes.rs` and `file_routes.rs` act out exec, the operation log, and the private file routes on the fake server.
- `tests/instabox_control/support/terminal_routes.rs` and `terminal_routes/` act out the terminal helpers on the fake server from the exact bundle and argv.
- `tests/instabox_control/support/image_routes.rs`, `image_phases.rs`, and `image_fixture.rs` answer the image helper steps and the capture wrapper on the fake server and seed an `IdleAutoPause` source.
- `tests/instabox_control/support/port_routes.rs` and `port_tokens.rs` act out the port routes and the port-token helper on the fake server.
- `tests/instabox_control/support/screen_replies.rs` answers the screen helper actions and the resize supervisor on the fake server from the exact manifest.
- `tests/runtime_boundary.rs` runs the boundary helper as root against disposable desktop, profile, and credential paths.
- `tests/runtime_image.rs` runs the InstaBox image steps as root against disposable port-token, credential, and swapfile paths.
- `tests/runtime_port_tokens.rs` runs the port-token helper as root against disposable store directories with a fixed helper clock.
- `tests/live_instabox.rs` and `tests/live_instabox/` hold the opt-in live tests.

### Related Docs

- [InstaBox adapter contract](../../docs/instabox-adapter.md).
- [InstaBox runtime contract](../../docs/instabox-runtime.md).
- [InstaBox terminals, images, and screens](../../docs/instabox-terminals-images-and-screens.md).
- [InstaBox capacity and refusal contract](../../docs/instabox-capacity-and-refusals.md).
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
