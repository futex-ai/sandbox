# sandbox-agent37

Status: Nothing in this crate is built yet. Plan milestones build
[the crate, its configuration, its clients, and lifecycle](../../plans/agent37-adapter.md#milestone-2-crate-configuration-transport-and-lifecycle),
[the trusted runtime and processes](../../plans/agent37-adapter.md#milestone-3-trusted-runtime-base-and-processes),
[files](../../plans/agent37-adapter.md#milestone-4-files), [pause and resume](../../plans/agent37-adapter.md#milestone-5-resumable-lifecycle),
[snapshots](../../plans/agent37-adapter.md#milestone-6-saved-snapshots), [port ingress](../../plans/agent37-adapter.md#milestone-7-port-ingress),
[terminals](../../plans/agent37-adapter.md#milestone-8-terminals), [image preparation](../../plans/agent37-adapter.md#milestone-9-image-preparation),
[screens](../../plans/agent37-adapter.md#milestone-10-screens), and
[the complete harness run and the live tests](../../plans/agent37-adapter.md#milestone-11-live-tests-and-shared-files).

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

The crate has no code yet. The
[Agent37 adapter contract](../../docs/agent37-adapter.md) states every
requirement that the code must meet. The planned backend implements
`SandboxLifecycle`, `SandboxResumableLifecycle`, `SandboxSnapshots`,
`SandboxImagePreparation`, `SandboxProcesses`, `SandboxFiles`,
`SandboxTerminals`, `SandboxPortIngress`, and `SandboxScreens`. It does not
implement `SandboxAccountCapacity`. It offers no egress allowlist, no pause
that is sure to keep memory, and no deletion of a one-shot sandbox at its
deadline. The [remaining gaps](../../docs/agent37-adapter.md#remaining-gaps)
give the Agent37 reason for each.

### Construction

These are the planned public types:

- `Agent37AdapterConfig` holds a stable backend ID, one API key, the
  profiles, and an `Agent37RuntimeConventions` value. It validates every value
  when it is built. Its `Debug` output redacts the key.
- The configuration also holds the two exact HTTPS origins and the create
  timeout. The origins default to `https://api.agent37.com` and
  `https://sandbox.agent37.app`, with no path, query, or fragment. The create
  timeout defaults to 900 seconds and accepts 1 to 1,800 seconds, so that it
  covers a `vm` boot.
- `Agent37Profile` holds a workspace template with an optional `@<revision>`
  pin, an `Agent37InstanceType`, and an `Agent37Region`. It also holds a
  default `Agent37Shape`, a disk size in GB, and a `mount_path`, which
  defaults to `/workspace`.
- `Agent37SandboxBackend::new(config)` builds the production HTTPS clients
  and the trusted runtime. Construction sends no provider request.

A composition root shares one backend with `Arc`. It gives each service only
the capability objects that the service needs.

### Deployment Conventions

`Agent37RuntimeConventions` holds the validated deployment values. Its
default value holds these neutral defaults:

| Value | Default | Accepted values |
| --- | --- | --- |
| Routing domain of embed links | `agent37.app` | A lowercase DNS name. An IP address fails. |
| Metadata key prefix | `sandbox` | Lowercase ASCII letters, digits, and `_`, starting with a letter. |
| Snapshot name prefix | `sandbox-snapshot-` | A prefix that keeps each snapshot template name inside Agent37's name rule. It must not start with `agent37-`. |
| Idle timeout | 900 seconds | 300 to 86,400 seconds. |
| Embed link lifetime | 3,600 seconds | 60 to 604,800 seconds. |
| Controller account | `node` | A non-root account name. It must be the default user of every profile template, and it must not be able to use `sudo`. |
| Workload account | `sandbox-workload` | A non-root account name other than the controller. |
| Terminal tag prefix | `sandbox-terminal-` | ASCII letters, digits, `-`, `_`, and `.` that end with `-`. |
| Screen-helper path | `/usr/local/bin/sandbox-screen` | An absolute path with no empty, `.`, or `..` part and no whitespace or control character. |
| Image helper and agent process names | `sandbox-helper` and `sandbox-agent` | 1 to 15 bytes of ASCII letters, digits, `-`, `_`, and `.`. |

`Debug` output of the value redacts the screen-helper path. Each invalid
value fails when the configuration is built, before any provider request.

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

### Trusted Runtime

`src/trusted_runtime/` holds an unedited copy of the shared trusted helpers,
their Rust codecs, and their tests. The source is
`crates/sandbox-runtime-assets/src/trusted_runtime/` at commit `0a409dd`,
which is not on `main`. The atomic writer and its reconciler come from
`sandbox-runtime-assets` on `main`, where they are identical. All Agent37 code
lives in other modules. They hold the exec transport, the chunked upload
assembler, the framed long-poll reader, and the listener guard. They also hold
the self-checks, the workspace owner step, and the one-shot watchdog.

Every trusted helper command runs through exec as root. The copied commands
keep their `sudo -n env -i` prefix, which works when root runs it. The
default user of the template is the controller, which runs the uploads and
cannot use `sudo`. Each profile template must meet the
[template requirements](../../docs/agent37-adapter.md#profiles-and-templates).
Every trusted bootstrap checks the accounts, the listeners, and the
self-checks, and it refuses runtime work when a check fails.

### Runtime Capabilities

- Processes run under a detached trusted supervisor. The adapter reads their
  framed output through named long-poll exec calls.
- Uploads move in exec commands of at most 96 KiB, and downloads in chunks
  of at most 256 KiB. The trusted atomic writer and its reconciler replace
  the file after they verify the caller's digest.
- Terminals run under the trusted terminal supervisor. Input of up to 4 MiB
  is staged in exec chunks.
- Port ingress returns an expiring embed link with no credential field. The
  link cannot be revoked.
- Screens run the template helper at the configured screen-helper path, and
  consumers reach them through port ingress.
- Snapshots are workspace templates, pinned at revision 1. Capture does not
  pause the source.
- Image preparation scrubs a running `IdleAutoPause` source and measures it.

## Quick Start

The crate has no code yet, so this section has no example code. The planned
construction has these steps:

1. Build `Agent37RuntimeConventions` from its neutral defaults and the
   deployment values.
2. Build one `Agent37Profile` for each logical profile. Each profile names a
   workspace template that the deployment owns.
3. Build `Agent37AdapterConfig` from the backend ID, the API key, the
   profiles, and the conventions value.
4. Call `Agent37SandboxBackend::new(config)`. This step sends no provider
   request.
5. Give each service only the capability objects that it needs.

```bash
# These commands work after the crate exists:
# cargo build -p sandbox-agent37
# cargo test -p sandbox-agent37
# cargo xtask smoke-test
```

Keep the API key outside every sandbox and every consumer, because it is root
on every instance of the workspace. In the Agent37 dashboard, lock the key to
the IP addresses of the servers that run the adapter. Destroy a one-shot
sandbox when its work ends, because Agent37 deletes an abandoned one only
hours after its deadline.

## Development

Default tests use a local TLS fake server with the production HTTPS clients.
They run the complete conformance harness and the shared probes. The trusted
helper tests use disposable local directories, passwordless `sudo`, and real
controller and workload accounts. Default and all-feature test runs need no
provider key and contact no Agent37, Boat, or E2B service.

The `live-agent37` feature compiles the live tests. Each live test is also
ignored, reads `AGENT37_API_KEY`, can cost money, and cleans up what it
creates.

```bash
# These commands work after the crate exists:
# cargo test -p sandbox-agent37
# cargo clippy -p sandbox-agent37 --all-targets -- -D warnings
# AGENT37_API_KEY=... cargo test -p sandbox-agent37 --features live-agent37 -- --ignored --test-threads=1
```

Do not edit a file in `src/trusted_runtime/`. Put each Agent37 change in its
own module, and wrap a copied helper when Agent37 needs other behaviour.
Record a new source commit in [Trusted Runtime](#trusted-runtime) when you
copy the helpers again.

### Key Code

The crate has no code yet, so it has no entry points.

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
