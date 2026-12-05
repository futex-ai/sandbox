# Sandbox

Reusable Rust contracts for remote development sandboxes and provider
adapters. The workspace keeps application code dependent on a provider-neutral
interface while composition roots choose a concrete provider.

```text
application -> sandbox-interface <- sandbox-e2b / sandbox-boat / sandbox-instabox / sandbox-agent37
```

## Workspace

| Crate | Purpose |
| --- | --- |
| [`sandbox-interface`](crates/sandbox-interface/README.md) | Stable IDs, data types, errors, service and capability traits, mocks, and supported capability conformance probes. |
| [`sandbox-e2b`](crates/sandbox-e2b/README.md) | The first concrete backend, implemented with E2B control and envd APIs. |
| [`sandbox-boat`](crates/sandbox-boat/README.md) | Boat lifecycle, resumable lifecycle, saved snapshots, image preparation, processes, files, terminals, port ingress, screens, and account capacity over verified HTTPS. |
| [`sandbox-instabox`](crates/sandbox-instabox/README.md) | The InstaBox adapter over the InstaBox control API. The [InstaBox adapter contract](docs/instabox-adapter.md) states its requirements. |
| [`sandbox-agent37`](crates/sandbox-agent37/README.md) | Agent37 lifecycle, resumable lifecycle, saved snapshots, image preparation, processes, files, terminals, port ingress, and screens over verified HTTPS and named exec. |
| [`sandbox-runtime-assets`](crates/sandbox-runtime-assets/README.md) | Internal trusted file-writer and reconciliation assets shared by adapters. |
| [`xtask`](xtask/README.md) | Repeatable formatting, linting, test, smoke, file-length, and review commands. |

Consumers should depend on `sandbox-interface`. Only the process that selects
and constructs providers should also depend on the selected provider crate. This keeps provider
credentials, payloads, access tokens, and errors out of higher-level services.
Each new provider implements the `sandbox-interface` contract in its own
adapter crate beside `sandbox-e2b`.

The independent provider traits are `SandboxLifecycle`,
`SandboxResumableLifecycle`, `SandboxSnapshots`, `SandboxImagePreparation`,
`SandboxProcesses`, `SandboxFiles`, `SandboxTerminals`, `SandboxPortIngress`,
`SandboxScreens`, and `SandboxAccountCapacity`. A provider implements only its supported capabilities.
Consumers receive explicit `Arc<dyn Capability>` dependencies.
`SandboxRegistry` resolves each capability by stable backend ID and returns
`None` for an optional unsupported capability.
Sandbox create requests carry their runtime-or-browser consumer class and typed
lifetime through provider metadata. Interactive sandboxes keep idle auto-pause.
A bounded one-shot sandbox ends at explicit destruction or at its original
provider deadline. An adapter never pauses, resumes, or wakes it. A provider
may suspend it for host reasons and wake it on use only when its processes and
its original deadline stay. The
[lifetime rules](docs/sandbox-contract.md#sandbox-lifetimes) state the
requirements. Shared durations accept six hours.
E2B keeps its 3,600-second maximum. Boat accepts one-shot lifetimes through
30 days, preserves six-hour requests, and reports typed trial refusals.
Agent37 accepts one-shot lifetimes through 86,400 seconds, and the adapter
enforces the deadline itself.
Boat implements lifecycle, resumable lifecycle, saved snapshots, image
preparation, processes, files, terminals, port ingress, screens, and account
capacity. Boat creates exclude account environment data and disable
monitoring. One-shot creates also disable snapshots. `IdleAutoPause` creates
enable snapshots, so a Boat pause is a stop that keeps the disk. Memory and
processes are not sure to survive a resume. Boat snapshot capture needs a
capture-enabled source: an `IdleAutoPause` sandbox or a separately prepared
source with snapshots on. Boat image sources are `IdleAutoPause` sandboxes.
Boat account capacity filters the published catalogue through `/limits`. Boat
terminals run under a trusted supervisor over HTTPS exec and file staging, and
they accept at most 4 MiB of input in one call. Boat port ingress returns a
`_port_auth` cookie credential and refuses one-shot sandboxes and Boat's own
ports. Boat screens run a template helper from a screen-capable saved snapshot,
and consumers reach them through port ingress. Boat's remaining gaps are the
egress allowlist, a pause that is sure to keep memory, and one-shot port
ingress. The [Boat adapter contract](docs/boat-adapter.md#remaining-gaps) gives
the Boat reason for each gap. Boat's trusted controller and restricted workload
use separate operating-system identities.
Agent37 implements lifecycle, resumable lifecycle, saved snapshots, image
preparation, processes, files, terminals, port ingress, and screens. Trusted
helpers run through root exec, and caller work runs
as a restricted workload account. An Agent37 pause is a sleep that usually
keeps memory, a saved snapshot is a workspace template, and port ingress
returns an expiring embed link. Agent37's remaining gaps are account capacity,
the egress allowlist, and a pause that is sure to keep memory. A fourth gap
is the deletion of a one-shot sandbox at its deadline. The
[Agent37 adapter contract](docs/agent37-adapter.md#remaining-gaps) gives the
Agent37 reason for each gap.
Detached HTTPS attach preserves exact binary output through private manifests
and authenticated frames. Native file calls transfer protected chunks.
Trusted helpers perform final descriptor-bound file operations. Managed inventory
returns recognized metadata and leaves missing or malformed values unknown.
Creates can select a provider size or minimum vCPU, memory, and disk amounts.
Absent selection keeps existing profile behavior. E2B rejects explicit sizing.
InstaBox rejects every resource-amount selection.
Optional account capacity reports eligible sizes and exact hourly prices.
It reserves no capacity. The create result decides whether a start succeeded.
Typed start refusals distinguish temporary, plan-size, billing, and trial
lifetime restrictions. Temporary refusals preserve supplied retry timing.
Creates can also select a typed deny-by-default egress allowlist of canonical
IP, CIDR, and DNS destinations. E2B supports the IP and CIDR forms, rejects DNS
policies before provider access, preserves private and deployment deny ranges,
and refuses to recover a sandbox created with a different policy. Its public
control client independently revalidates typed allow destinations before
transport. Boat, InstaBox, and Agent37 accept only `Open` and reject every
allowlist before provider access.
Image consumers also own the durable phase transitions: source creation,
one-shot preparation, snapshot dispatch, recover-only retries, and final source
cleanup are separate backend calls so eventual consistency cannot silently
duplicate provider work. An adapter sends no connect for the source while
snapshot recovery finds no completed result or more than one candidate; it
connects only after it proves exactly one completed snapshot. A caller must
not rely on a paused source during recovery. E2B pauses the source only for
its checkpoint and resumes it when the checkpoint ends, and a checkpoint that
fails for a reason that E2B cannot retry kills the source. The Boat, InstaBox,
and Agent37 adapters do not pause the source for capture.
Snapshot probes in the shared conformance harness accept immediate or
asynchronous completion. Independent lifecycle, one-shot, process, file, and
snapshot probes need only their supported capability. The standalone snapshot
probe accepts a caller-owned capture-enabled source and never destroys it.
The complete harness receives explicit `BackendConformance` references. E2B,
Boat, InstaBox, and Agent37 run it offline.
The harness retains every sandbox and snapshot create
request before dispatch,
proves each returned identity through bounded one-second-paced recovery, and
runs its cwd, environment, and collected and streaming split-output checks
through self-contained `/bin/sh` commands available in normal backend images.
Cleanup always attempts
every tracked terminal, snapshot, and sandbox; an operation error remains the
reported error even if a cleanup step also fails. Trusted adapter helpers
isolate their interpreter startup from sandbox-owned modules and Python
environment customization.
Authenticated control routes reject dot-segment provider identifiers before
dispatch, and concrete control clients validate their HTTPS origin and
credentials before construction. Sandbox creation and inventory require a
lowercase DNS-label ID that every envd route can use. Snapshot creation and
inventory reject IDs that later control routes cannot use, and snapshot
inspection verifies that the provider returned the requested ID. Accepted
creates remain delivery-ambiguous, while malformed inventory remains
retryable. Snapshot operations also require one nonempty source and correlation
value. Sandbox create and ordinary connect responses require nonblank process
and private-traffic credentials; one-shot reconnect uses GET-only envd access
so it cannot refresh the destruction deadline. Provider mutations accept only
their exact acknowledgment, including an exact versioned screen-resize object;
process start and inventory responses must contain a nonzero PID. Connect streaming
collectors keep reading after a process end until they validate the required
success trailer; a missing, malformed, or unsuccessful trailer cannot look like
ordinary completion. Envd and private-port hosts always use the configured
routing domain, never a domain supplied by an injected control response.
Missing read credentials stay retryable.
Sandbox creation sends its one provider mutation without an inventory
preflight; ambiguous delivery can only use recovery reads. Terminal supervisors
persist a root-owned versioned PID, operation, terminal, and tag record before
the login shell can exit, allowing recovery and inspection to return the same
provider reference as `Exited`, or as `Failed` when the adapter detects a
transcript storage failure. Input rejects both states, while close and
restored cleanup remain idempotent. Close retains trusted identity for final
output reads; restored cleanup removes it. Record-aware inspection and output
validate every present identity record, use selector-only fallback for
record-free live legacy E2B terminals, and keep the retained transcript available
after unrelated PID reuse. Every Boat terminal needs its record, and the record
also holds the start time and boot ID, so a resume on a new machine cannot
match an old PID. Typed provider absence remains an error, and an
absolute helper deadline reserves identity-helper termination and return time.
Caller-controlled process durations are capped before provider access,
including 30-second terminal output waits and 300-second process operations.
Incremental process streams additionally accept a deadline up to one hour and
a nonzero idle timeout no greater than the deadline. Their absolute budget
starts before connection; only newly arrived stdout or stderr resets idle
timing, independent of consumer speed. Completion requires the success trailer
and HTTP EOF; later bytes and expiry after exit are transport failures. Silence
before process start produces `IdleTimeout`, while EOF without a trailer
produces `TransportFailure`.
Bounded staging protects cleanup against slow consumers. Unfinished processes
are killed best-effort after timeout, overflow, failure, backpressure, or
consumer drop. Resumable sandboxes are connected for at least the stream
deadline; one-shot sandboxes retain their original destruction deadline.
On consumer drop, the adapter preserves a decoded PID even if its start event
was not delivered, and retains a polled open or provider stream for at most
three seconds (never past the absolute deadline) to learn a late PID before
cleanup. A decoded process end prevents a kill.
Before staging or yielding, the reader records the first PID and any subsequent
process end from each decoded batch. Frames after a failed frame are ignored,
so an invalid event cannot suppress cleanup.
Terminal creation and recovery also reject transcript limits above the shared
256 MiB readable-file ceiling before provider access. Stateless commands reject
an empty executable, more than 128 KiB of argv, or more than 64 MiB of combined
output before credentials are acquired. Trusted collected and streaming
process calls may select a validated absolute working directory and bounded
environment map, while template-owned resolution variables remain protected.
Process, terminal, and file-write request diagnostics expose selected metadata
only; command text, paths, file-write contents, environment entries, and output
contents are omitted. Streaming command diagnostics use argument
counts, cwd presence, environment counts, and limits, and streamed output
diagnostics use byte counts. Both conformance process probes verify `/workspace`
and an explicit environment entry with distinct values for each run. Terminal
output, saved transcripts, and returned stdout/stderr remain unmasked. Image
failures report exit and capture facts without output snippets. Image preparation validates every input path
and size before it connects, incomplete filesystem-size measurements fail closed, and cache
cleanup cannot follow setup-created symlink parents. Trusted provider helpers
keep uncertain-write fences and terminal logs in root-owned storage. A
replacement payload remains inside a root-owned private directory on the
destination filesystem until it is renamed through held descriptors. Recovery
reapplies the validated non-root workload owner, preserves the visible file
mode, and syncs the file and directory before success. Attempts with no possible
live writer discard their resolved fence, while uncertain writers keep it. The
interactive shell runs as an explicitly configured non-root account.

The
[InstaBox adapter contract](docs/instabox-adapter.md), the
[InstaBox runtime contract](docs/instabox-runtime.md), and the
[InstaBox terminals, images, and screens](docs/instabox-terminals-images-and-screens.md)
page state its requirements for the same ten capabilities that Boat
implements. Under that contract, InstaBox one-shot lifetimes accept 60 to
86,400 seconds on paid plans. Caller work runs as a restricted workload
account, because the InstaBox login user has passwordless sudo. InstaBox port
ingress returns a `__Host-instabox_port_auth` cookie credential. The
[remaining InstaBox gaps](docs/instabox-adapter.md#remaining-gaps) are the
egress allowlist, size selection by resource amounts, a pause that is sure to
keep memory, and one-shot port ingress.

## Developer Setup

The repository pins Rust 1.95.0 and installs `rustfmt` and Clippy through
`rust-toolchain.toml`. From the repository root, run:

```bash
cargo xtask check
```

That command performs locked metadata validation, formatting, workspace
Clippy with warnings denied, all-feature tests, the 300-line Rust source audit,
and a credential-free construction smoke test. Individual commands are:

```bash
cargo metadata --locked --format-version 1 --no-deps
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo xtask rust-file-length-lint --all
cargo xtask smoke-test
```

None of these commands contacts Agent37, Boat, E2B, or InstaBox. Agent37,
Boat, and InstaBox integration tests use a local TLS fake server with the
production HTTPS clients. GitHub Actions runs the same deterministic checks
without provider secrets. Without `--all`, the file-length command checks
branch, staged, unstaged, and untracked Rust files. `cargo xtask check` and
the explicit `--all` form audit the complete workspace.

## Optional Live E2B Tests

Live tests are feature-gated, ignored by default, and may incur provider cost.
Run them only when external calls are intended:

```bash
E2B_API_KEY=... cargo test -p sandbox-e2b \
  --features live-e2b --test live_e2b -- --ignored

E2B_API_KEY=... E2B_SCREEN_TEMPLATE_ID=... \
  cargo test -p sandbox-e2b --features live-e2b --test live_e2b \
  live_e2b_private_screen_bridges -- --ignored
```

`E2B_TEMPLATE_ID` selects a lifecycle-test template; it defaults to E2B's
`base` template. `E2B_SCREEN_TEMPLATE_ID` must identify a compatible template
published by the separately owned template release project. The tests attempt
cleanup even after an operation fails. Every sandbox and snapshot request is
stored in cleanup state before dispatch; uncertain or eventually consistent
creation uses recover-only polling, and a returned sandbox is tracked before
later initialization can fail.

## Optional Live InstaBox Tests

The `live-instabox` feature compiles the InstaBox live tests. Each live test
is also ignored. A live run can cost money. The first command runs every live
test except the screen test, one at a time. The second command runs the
screen test:

```bash
INSTABOX_API_KEY=... cargo test --locked -p sandbox-instabox \
  --features live-instabox --test live_instabox -- --ignored --nocapture \
  --test-threads=1 --skip live_instabox_saved_screen_snapshot_starts_and_resizes

INSTABOX_API_KEY=... INSTABOX_SCREEN_SNAPSHOT=... cargo test --locked \
  -p sandbox-instabox --features live-instabox --test live_instabox \
  live_instabox_saved_screen_snapshot_starts_and_resizes -- --ignored --nocapture
```

Both commands need `INSTABOX_API_KEY`. The screen command also needs
`INSTABOX_SCREEN_SNAPSHOT`, the ID of a screen-capable saved snapshot.
`INSTABOX_API_BASE` and `INSTABOX_TEMPLATE` can replace the default API origin
and template. The
[`sandbox-instabox` README](crates/sandbox-instabox/README.md#development)
gives the settings, what the suite covers and creates, the cleanup, and what
the suite does not cover.

## Optional Live Agent37 Tests

The Agent37 live tests are also feature-gated and ignored by default, and they
can cost money. Nobody has run them yet, because no Agent37 credential exists.
Run them only when external calls are intended. The
[crate README](crates/sandbox-agent37/README.md#development) gives the
commands and their settings.

## Review Workflow

Agents review a pushed branch with the `implementation-review` skill of
[`futex-ai/skills`](https://github.com/futex-ai/skills). The skill says which
findings the agent fixes and which findings wait for a maintainer.

`cargo xtask review` is an optional manual AI review with the Codex CLI. It
needs a local Codex CLI that is installed and authenticated. To run it:

1. Make sure that all checks pass.
2. Commit every change.
3. Push the current branch.
4. Run the command:

   ```bash
   cargo xtask review
   ```

The command fetches `origin/main`. It requires a clean worktree and a pushed
upstream commit. It runs `codex exec review` on the complete branch diff
against `origin/main`. Then it verifies that the reviewer did not change the
worktree. CI never runs the command.

## Provenance

The original `sandbox-interface` and `sandbox-e2b` library crates were extracted
from Juno commit
`64e6dd1c1fcc0d44c73fa1b31879cb4ba80448c6`. Workspace layout and automation
were adapted from the standalone AI shared-library repository at commit
`35da3dd9f5b7316bcfbdfa99c665e406220ffaec`.

The extraction copied provider-neutral behavior, conformance coverage, the E2B
transport boundary, and safe opt-in live tests. It adapted package names,
documentation, diagnostics, fixtures, and deployment conventions; it did not
copy application orchestration or provider template infrastructure.

## Key Code And Docs

- [`sandbox-interface/src/backend.rs`](crates/sandbox-interface/src/backend.rs)
  defines provider obligations.
- [`sandbox-e2b/src/backend/configured.rs`](crates/sandbox-e2b/src/backend/configured.rs)
  dispatches those obligations to E2B.
- [`docs/sandbox-contract.md`](docs/sandbox-contract.md) documents the shared
  protocol.
- [`docs/e2b-adapter.md`](docs/e2b-adapter.md) documents adapter guarantees and
  configuration.
  [`docs/e2b-files-and-processes.md`](docs/e2b-files-and-processes.md) and
  [`docs/e2b-terminals-images-and-screens.md`](docs/e2b-terminals-images-and-screens.md)
  hold its runtime guarantees.
- [`crates/sandbox-boat/README.md`](crates/sandbox-boat/README.md) documents the
  supported Boat capabilities, trusted runtime, and construction.
- [`docs/boat-adapter.md`](docs/boat-adapter.md) defines Boat's adapter contract.
  [`docs/boat-capacity-and-refusals.md`](docs/boat-capacity-and-refusals.md)
  defines Boat's account capacity and start refusals.
- [`docs/boat-runtime.md`](docs/boat-runtime.md) defines Boat's process, file,
  port-ingress, stop-and-resume, terminal, image, and screen requirements.
- [`crates/sandbox-agent37/README.md`](crates/sandbox-agent37/README.md)
  documents the supported Agent37 capabilities, construction, and deployment
  conventions.
- [`docs/agent37-adapter.md`](docs/agent37-adapter.md) defines Agent37's
  adapter contract.
- [`docs/process-diagnostics.md`](docs/process-diagnostics.md) separates exact
  sensitive process data from metadata-only diagnostics.
- [`docs/instabox-adapter.md`](docs/instabox-adapter.md) defines the InstaBox
  adapter contract.
  [`docs/instabox-capacity-and-refusals.md`](docs/instabox-capacity-and-refusals.md)
  defines InstaBox's account capacity and start refusals.
- [`docs/instabox-runtime.md`](docs/instabox-runtime.md) defines InstaBox's
  workload boundary and its suspend, process, file, and port-ingress
  requirements.
  [`docs/instabox-terminals-images-and-screens.md`](docs/instabox-terminals-images-and-screens.md)
  defines its terminal, image, and screen requirements.
- [`docs/juno-adoption.md`](docs/juno-adoption.md) describes the separate
  consumer cutover.
