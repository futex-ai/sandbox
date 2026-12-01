# sandbox-instabox

Status: Nothing in this crate is built yet. Plan milestones build
[the crate, its configuration, and its client](../../plans/instabox-adapter.md#milestone-4-crate-client-and-fake-server), [lifecycle and capacity](../../plans/instabox-adapter.md#milestone-5-lifecycle-and-account-capacity),
[pause and resume](../../plans/instabox-adapter.md#milestone-6-resumable-lifecycle), [snapshots](../../plans/instabox-adapter.md#milestone-7-snapshots),
[the workload boundary and processes](../../plans/instabox-adapter.md#milestone-8-runtime-base-and-processes), and [files](../../plans/instabox-adapter.md#milestone-9-files).
They then build [terminals](../../plans/instabox-adapter.md#milestone-10-terminals), [image preparation](../../plans/instabox-adapter.md#milestone-11-image-preparation),
[port ingress](../../plans/instabox-adapter.md#milestone-12-port-ingress), [screens](../../plans/instabox-adapter.md#milestone-13-screens),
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
`sandbox-runtime-assets`, which `sandbox-boat` uses too. Today the directory
holds only this README. It has no `Cargo.toml` and is not a workspace member.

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

The crate has no code yet. The
[InstaBox adapter contract](../../docs/instabox-adapter.md) states every
requirement that the code must meet. The crate does not offer an egress
allowlist, a pause that is sure to keep memory, or port ingress on a one-shot
sandbox. The [remaining gaps](../../docs/instabox-adapter.md#remaining-gaps)
give the InstaBox reason for each.

### Behaviour At The Boundary

- Each create sends one `POST /v1/machines` with an `Idempotency-Key` from the
  durable create operation. An uncertain create recovers only through reads by
  label and by machine name.
- One-shot sandboxes accept 60 to 86,400 seconds and need a paid plan. The
  refusal of a Free account stays a typed provider refusal. `IdleAutoPause`
  machines use the configured idle timeout.
- The adapter supports `Open` egress only. It rejects `Allowlist` before
  provider access.
- Pause is an InstaBox suspend, and resume is an InstaBox resume. A resume can
  boot the machine fresh with its files.
- Caller work runs as a restricted non-root workload account under trusted
  helpers, because the InstaBox login user has passwordless sudo.
- A runtime call fails while the built-in desktop runs or a VNC server listens
  on loopback. Never start the built-in desktop on a sandbox of this adapter.
- Port ingress returns a `__Host-instabox_port_auth` cookie credential for a
  private port. It refuses one-shot sandboxes.
- Account capacity reads `allowedSpecs` from `GET /v1/me`. It prices each size
  from the published vCPU and memory unit prices.

### Construction

A composition root builds one backend from an adapter configuration. The
configuration holds a stable backend ID, the HTTPS API origin, one API key,
the profiles, and the conventions value. The origin defaults to
`https://api.instabox.sh`. Another origin must be a validated HTTPS origin,
such as a local fake server in tests. Construction validates the configuration
and sends no provider request. The composition root shares the backend with
`Arc` and gives each service only the capability objects that it needs.

### API Key

The adapter takes one API key and keeps it outside the sandbox. The key holds
the scopes of the capabilities that the composition root exposes:

| Scope | Calls that need it |
| --- | --- |
| `machines:read` | Machine and operation reads. |
| `machines:write` | Creates, suspends, resumes, commands, file reads and writes, and port publishes. |
| `machines:delete` | Machine deletes. |
| `images:read` | Snapshot reads. |
| `images:write` | Snapshot saves. |
| `images:delete` | Snapshot deletes. |

The adapter has no key kinds and no mapping from key scope to capability.
Account capacity works with any scope. A key reaches only its own workspace.

### Deployment Conventions

One validated conventions value holds the deployment values. Configuration
rejects an invalid value before the adapter sends a request.

- The routing domain of private ports. It must be a DNS name, and it defaults
  to `instabox.tech`.
- The idle timeout of `IdleAutoPause` machines. It accepts 300 to 1,800
  seconds in whole minutes. A Free account accepts only 1,800 seconds.
- The template, with an optional version.
- The terminal tag prefix, the screen-helper path, and the image process
  names. Each has a neutral default.

## Quick Start

The crate has no code yet, so this section has no example code. The intended
construction has these steps:

1. Build the conventions value.
2. Build the adapter configuration from the backend ID, the API key, the
   profiles, and the conventions value.
3. Build the backend from the configuration. This step sends no provider
   request.
4. Give each service only the capability objects that it needs.

```bash
# These commands work after the crate exists:
# cargo build -p sandbox-instabox
# cargo xtask smoke-test
```

## Development

Default tests use a local TLS fake server with the production HTTPS client.
They need no provider key and contact no InstaBox, Boat, or E2B service. The
`live-instabox` feature compiles the live tests. Each live test is also
ignored, reads `INSTABOX_API_KEY`, and can cost money. Every live test cleans
up what it creates. A live snapshot can take minutes to become ready.

```bash
# These commands work after the crate exists:
# cargo test -p sandbox-instabox
# cargo clippy -p sandbox-instabox --all-targets -- -D warnings
# INSTABOX_API_KEY=... cargo test -p sandbox-instabox --features live-instabox -- --ignored
```

### Key Code

The crate has no code yet, so it has no entry points.

### Related Docs

- [InstaBox adapter contract](../../docs/instabox-adapter.md).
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
