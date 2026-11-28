# Boat Adapter Contract

Status: planned and not yet implemented: the Boat conventions value ([Milestone 2](../plans/boat-capability-parity.md#milestone-2-shared-boat-scaffolding)), the access gate ([Milestone 4](../plans/boat-capability-parity.md#milestone-4-boat-access-gate-and-state-map)), port ingress ([Milestone 5](../plans/boat-capability-parity.md#milestone-5-boat-port-ingress)), `IdleAutoPause` creation, capture, and resumable lifecycle ([Milestone 6](../plans/boat-capability-parity.md#milestone-6-boat-resumable-lifecycle)), terminals ([Milestone 7](../plans/boat-capability-parity.md#milestone-7-boat-terminal-helpers) and [Milestone 8](../plans/boat-capability-parity.md#milestone-8-boat-terminal-capability)), image preparation ([Milestone 9](../plans/boat-capability-parity.md#milestone-9-boat-image-staging-and-setup) and [Milestone 10](../plans/boat-capability-parity.md#milestone-10-boat-image-scrub-and-measurement)), screens ([Milestone 11](../plans/boat-capability-parity.md#milestone-11-boat-screens)), the complete harness run ([Milestone 12](../plans/boat-capability-parity.md#milestone-12-complete-harness-on-the-fake-server)), and the live Boat tests ([Milestone 13](../plans/boat-capability-parity.md#milestone-13-live-boat-tests)).

The Boat adapter implements lifecycle, resumable lifecycle, saved snapshots,
image preparation, processes, files, terminals, port ingress, screens, and
account capacity. Each capability is an independent capability object. The
adapter does not require a local Boat CLI. It follows the
[shared sandbox contract](sandbox-contract.md) for each supported capability.
See the [crate README](../crates/sandbox-boat/README.md) for construction and
the capabilities available in the current implementation.

The [Boat runtime contract](boat-runtime.md) is part of this contract. It
states the requirements for processes, files, port ingress, stop and resume,
terminals, image preparation, and screens.

## Remaining Gaps

The adapter does not offer these behaviors. Each gap has a Boat reason.

| Gap | Boat reason |
| --- | --- |
| Egress allowlist | Only the admin-preset `network.write` action can set a policy, and the adapter needs no account administration. |
| A pause that is sure to keep memory | Boat has no pause. A stop can remove the machine. Boat says that a resume within 10 minutes usually keeps memory, but "Do not count on it". |
| One-shot port ingress | `POST /host` registers a route, and one-shot access must not mutate. |

See [Boat concepts](https://docs.boat.dev/concepts.md) and
[stop a sandbox](https://docs.boat.dev/snapshots/stop.md).

## Authentication And Transport

Boat's API base is `https://boat.dev/api/v1`. Requests use a Bearer API key.
The adapter keeps that key outside the sandbox and redacts it in diagnostics.
It validates the configured origin and provider route segments before adding
credentials. It uses that exact HTTPS origin and the fixed `/api/v1` prefix.
It rejects arbitrary API paths, query parameters, and fragments in configuration.
Credentialed requests never follow redirects. Response bodies, process output,
and operation time are bounded.
See the [API overview](https://docs.boat.dev/api/v1.md).

The configured key needs the actions of the capabilities that the adapter
exposes. These include account reads, sandbox create/read/delete, and snapshot
reads and writes. Process and file transport also needs its documented actions.
Port ingress needs `host`. A deadline update needs `sandbox.update`. Pause
needs `sandbox.stop`, and resume needs `sandbox.resume`. An older Boat `ci`
preset key does not have `sandbox.resume`. The adapter uses one key. It has no
key kinds and no mapping from key scope to capability. The adapter does not
require account administration or access to the organization-forbidden
deletion-operation endpoint.
See [key scopes](https://docs.boat.dev/api-keys/scopes.md).

One validated Boat conventions value holds the deployment values: the routing
domain, the ingress `localhost` value, the idle timeout, the terminal tag
prefix, the screen-helper path, and the image process names. The routing
domain defaults to `on.boat.dev`. The ingress `localhost` value defaults to
`false`.

## Creation And Recovery

Every valid adapter create sends one `POST /sandboxes` with these settings:

- `noEnv: true`.
- `monitoring: false`.
- For a one-shot sandbox, `snapshots: false` and the one-shot TTL.
- For an `IdleAutoPause` sandbox, `snapshots: true` and the configured idle
  timeout as `ttlSeconds`.
- The selected provider size.
- Stable labels for owner, consumer, lifetime, operation, and request correlation.
- The saved snapshot name or shared reference when the request selects restoration.

Boat's create answer has no `snapshots` field. After an `IdleAutoPause` create,
the adapter reads the sandbox and requires `snapshots: true`. A mismatch is
delivery-ambiguous.

The adapter derives `Idempotency-Key` from the durable create operation.
It preserves the same request identity for recovery. It does not perform an
inventory preflight or repeat create after dispatch begins. Recovery reads
provider inventory and adopts exactly one matching resource. Missing inventory
remains in progress. Conflicting or multiple candidates fail closed. Recovery
also checks the lifetime and the `snapshots` value.
Boat retains create idempotency keys for 24 hours. That limit does not permit
an adapter to replay a create after recovery becomes uncertain.
See [create sandbox](https://docs.boat.dev/api/reference/sandboxes/create-sandbox.md).

A local create rejection must report that no request was sent. It must remain
distinct from uncertain delivery. The caller can correct the rejected request
and start again without provider reconciliation. A failure after possible
dispatch must never claim that nothing was sent.

Inspection and managed inventory preserve recognized owner, consumer, size,
network, lifetime, and correlation metadata. Missing or malformed optional
metadata stays unknown. Returned IDs must match Boat's documented sandbox ID
format before an authenticated route uses them.

## Lifetimes

The adapter supports bounded one-shot work and `IdleAutoPause`. It accepts six
hours of one-shot work on an eligible paid account. Boat's maximum TTL is
2,592,000 seconds, or 30 days.
The adapter validates positive whole seconds and this provider maximum before
provider access. It preserves the original requested lifetime in recovery data.

Boat trials permit at most two hours and require auto-stop. A trial refusal
remains typed as `trial_auto_stop_required`. The adapter does not reduce a
six-hour request to two hours. Account capacity remains advisory.
See [auto-stop](https://docs.boat.dev/long-running-tasks/auto-stop.md).

Ordinary process and file access must not resume, extend, or replace the
one-shot sandbox. The adapter treats a sandbox with an unknown or malformed
lifetime label as one-shot. It never sends a deadline update or a resume to
such a sandbox. The adapter must not invoke Boat's integrated agent prompts,
which can extend auto-stop. At expiry, snapshots-disabled sandboxes lose their
machine and disk. At its deadline, Boat stops an `IdleAutoPause` sandbox and
keeps its disk. Consumers still destroy completed work explicitly.
See [snapshots and monitoring off](https://docs.boat.dev/data-retention/snapshots-and-monitoring-off.md).

## Secrets And Network Boundary

`noEnv: true` excludes account environment variables, secret files, GitHub
credentials, AI logins, and the in-sandbox account API key.
`ASCII_TOKEN` survives `noEnv`. Boat puts it in the controller's command
environment and in the controller's `~/.bashrc`. It can publish any port of
that sandbox on a public URL. The workload never receives it. Workload
processes, terminal shells, image setup, and screen helpers start with a fresh
environment, and the workload cannot read the controller home.
The adapter must not describe a protected sandbox as containing no credentials.
Monitoring off prevents retained command/output history, process inventory,
and resource samples. Live process output remains available.
See [security](https://docs.boat.dev/security.md) and
[snapshots and monitoring off](https://docs.boat.dev/data-retention/snapshots-and-monitoring-off.md).

The adapter supports `Open`. It must reject `Allowlist` before provider
dispatch rather than claim that workload-controlled firewall rules enforce it.
It must also refuse any configuration whose deployment denies it cannot
preserve. A Boat create can set a policy other than the inherited one only
with the `network.write` action. Only Boat's `admin` preset holds that action,
and the adapter must not need account administration. Egress is an account
administration setting, not a request for each sandbox. So the adapter does
not use an admin key for each request, Boat environments that the deployment
owns, or an in-sandbox firewall. Boat's hosted ports and desktop work in every
outbound mode.
See [who can change a policy](https://docs.boat.dev/network-policy/reference.md#who-can-change-it)
and [outbound modes](https://docs.boat.dev/network-policy/outbound.md).

Boat's default `user` account has passwordless sudo. It is a trusted controller.
Caller processes use a distinct restricted non-root workload account. The
adapter creates its default restricted account in a normal base image or
validates the configured account. It refuses an incompatible account.
The child loses supplementary groups, trusted descriptors, and inherited
credentials before execution. Linux no-new-privileges prevents later setuid
or file-capability elevation. The workload cannot traverse the controller home
or trusted state. These guarantees apply to restored images as well.
The default controller alone cannot provide the
[shared file-safety boundary](sandbox-file-safety.md).
See [sandbox isolation](https://docs.boat.dev/security.md#isolation-between-sandboxes).

## Account Capacity And Refusals

Capacity reads `GET /limits` for the same configured account or organization
that create will bill. Its `machineTypes` entries contain `type`, `available`,
and `reason`. The adapter filters the published size catalogue through entries
whose `available` value is true. `/limits` does not supply the full resource
and hourly-price catalogue. An unknown size fails explicitly.
See [account limits](https://docs.boat.dev/api/reference/account/get-boat-limits.md).

The published catalogue below was checked on 4 November 2026.
Memory and disk use Boat's published GB units. Hourly rates use USD.

| Size | vCPU | Memory | Disk | USD per hour |
| --- | --- | --- | --- | --- |
| `small` | 2 | 4 GB | 51 GB | 0.018 |
| `default` | 4 | 8 GB | 51 GB | 0.036 |
| `large` | 8 | 16 GB | 111 GB | 0.072 |
| `xlarge` | 16 | 32 GB | 251 GB | 0.200 |

Boat bills running machine time per second. Eligibility can change with the
account, plan, and trial state. The adapter must not invent resource or price
values for a size that this catalogue does not recognize.
See [Boat pricing](https://docs.boat.dev/pricing.md).

Provider error codes determine the handled refusal. HTTP status alone does not
distinguish temporary start, plan-size, lifetime-trial, and billing refusals.

| Provider result | Required shared behavior |
| --- | --- |
| `rate_limited`, `no_ready_machine`, `out_of_capacity` | Temporary start refusal. Preserve `retryAfterSeconds` and `nextStartAt` when supplied. |
| `limit_reached`, `member_limit_reached` | Account or member concurrency refusal. Preserve supplied retry timing without inventing a delay. |
| `machine_class_plan_required`, `trial_machine_class_not_allowed` | Plan-size refusal. |
| `billing_required`, `team_member_cap_reached`, `trial_compute_limit_reached` | Billing or account-allowance refusal with its typed reason. |
| `trial_auto_stop_required` | Typed trial lifetime refusal. |

A refused start does not queue for later execution. A transport failure after
dispatch remains ambiguous and uses recovery. It must not become a temporary
refusal that falsely proves no resource exists.
See [limits and errors](https://docs.boat.dev/limits.md).

## Saved Snapshots

Saved snapshots use `/saved-snapshots`. Automatic sandbox snapshots are a
different provider resource. Create-from-snapshot restores a saved snapshot
into a new sandbox with all required create settings of its lifetime.

Restoration accepts a plain saved-snapshot name or a secret share code with the
`bsh_` prefix. Plain names retain their existing validation. Shared references
must reach the create request unchanged. Recovery must verify the same source
without placing the secret share code in provider labels or diagnostics.
See [shared saved snapshots](https://docs.boat.dev/snapshots/templates.md#share-a-saved-snapshot-with-another-account).

Snapshots-disabled sandboxes cannot be captured. Every one-shot create keeps
snapshots disabled, including a one-shot sandbox restored from a saved
snapshot. Saved-snapshot capture accepts a capture-enabled source in the same
Boat account: an `IdleAutoPause` sandbox, or a separately prepared
caller-owned source with snapshots enabled. The caller supplies the provider
reference of the source. The adapter does not enable snapshots on a one-shot
sandbox or create a hidden capture source.
See [snapshots and monitoring off](https://docs.boat.dev/data-retention/snapshots-and-monitoring-off.md).

Snapshot create dispatches once with a stable correlation name. It must not
replace a saved snapshot from an unrelated operation. Recovery reads the exact
name and verifies its source. `saving` remains in progress. Only `ready`
confirms successful completion. A uniquely identified failed capture returns
its name with `Failed` state so cleanup can delete it. It must not look
successful or cause redispatch.
Deleting the original source does not delete a saved snapshot.
See [save snapshot](https://docs.boat.dev/api/reference/snapshots/save-saved-snapshot.md) and
[list saved snapshots](https://docs.boat.dev/api/reference/snapshots/list-saved-snapshots.md).

## Destruction And Conformance

Destruction repeatedly uses `DELETE /sandboxes/{id}` with
`X-Ascii-Confirm-Delete` equal to that request's target sandbox ID. The deletion
operation derives confirmation from its own target. The caller supplies no
separate confirmation value. It completes only after a confirmed completed response or
terminal 404. Pending deletion remains incomplete. Destruction must not depend
on `/deletion-operations/{id}`. Saved snapshots remain independent resources.
See [sandbox deletion](https://docs.boat.dev/api/reference/sandboxes/permanently-delete-sandbox-data.md).

Offline tests and construction smoke checks make no real Boat or E2B calls.
Boat runs the complete [conformance harness](sandbox-conformance.md) and its
independent probes on its fake server. Snapshot conformance receives a separate
capture-enabled source. Fake-server coverage must also prove rejection of
capture from snapshots-disabled sources. The `live-boat` feature compiles the
live Boat tests, and each live test is also ignored. Every live client follows
no redirect. Every live test cleans up what it creates. The live screen test
runs only when an environment variable names a screen-capable saved snapshot.
