# InstaBox Adapter Contract

Status: These parts are not built yet:
[the typed refusals for `spec_not_allowed`, the template codes, `quota_exceeded`, and the daily start cap, the one-shot lifetime evidence, the snapshot operation marker, the typed capture refusal, and the snapshot list limit](../plans/instabox-adapter.md#milestone-17-instabox-control-fixes),
[the complete conformance harness](../plans/instabox-adapter.md#milestone-13-screens),
and [the live tests](../plans/instabox-adapter.md#milestone-14-live-tests-and-docs).
Today `spec_not_allowed` and the three template codes are delivery-ambiguous.

The InstaBox adapter implements lifecycle, resumable lifecycle, saved
snapshots, image preparation, processes, files, terminals, port ingress,
screens, and account capacity for [InstaBox](https://instabox.sh). It follows
the [shared sandbox contract](sandbox-contract.md) for each capability.
InstaBox calls a sandbox a machine and a pause a suspend. The
[crate README](../crates/sandbox-instabox/README.md) describes construction.
The [InstaBox runtime contract](instabox-runtime.md) is part of this contract.
It states the workload boundary and the requirements for suspend and resume,
processes, files, terminals, port ingress, image preparation, and screens.

## Remaining Gaps

The adapter does not offer these behaviours. Each gap has an InstaBox reason.

| Gap | InstaBox reason |
| --- | --- |
| Egress allowlist | The adapter supports `Open` only. A restricted InstaBox policy resolves only the names that it lists, so an IP or CIDR list fits only fixed addresses or a proxy. A domain entry opens every port of each address that it resolves to and checks no SNI, so it cannot meet the shared domain rule. Only an account with the policy feature accepts a policy, and the adapter cannot read that feature before a create. See [network policy](https://instabox.sh/docs/security/network-policy.md). |
| Size selection by resource amounts | An InstaBox size fixes its disk, so a create cannot ask for another disk amount. A read of the account sizes before a create breaks the shared rule against a fallible read before that create. A configured size list can drift from the account. |
| A pause that is sure to keep memory | When InstaBox cannot restore the memory of a suspended machine, a resume boots the machine fresh with its files. See [lifecycle](https://instabox.sh/docs/machines/lifecycle.md). |
| One-shot port ingress | A publish changes the port list of the machine, and one-shot access must not mutate. |

## Authentication And Transport

The API origin is `https://api.instabox.sh`. Configuration can name another
validated HTTPS origin, such as a local fake server. Requests send the key in
the `X-API-Key` header, and the key stays outside the sandbox. Credentialed
requests never follow redirects. The adapter bounds response bodies, process
output, and operation time. See the [API introduction](https://instabox.sh/docs/api-reference/introduction.md).

The error `code` decides each handled result. The `reason` also decides it
where this contract names a reason. The adapter never copies `message`,
because the message can echo names, IDs, and network entries. `Debug` output
and errors never show the key, a private-port token, a signed upload URL, or
an SSH token.

One API key holds the scopes of the exposed capabilities. The adapter has no
key kinds and no mapping from key scope to capability. Machine and operation
reads need `machines:read`, and machine deletes need `machines:delete`.
Creates, suspends, resumes, commands, file reads and writes, and port
publishes need `machines:write`. Snapshot reads, saves, and deletes need
`images:read`, `images:write`, and `images:delete`. Capture also needs
`machines:read`, because capture refuses a browser-session source before
dispatch, and only a machine read shows the consumer class. The key reaches
only its own workspace, and account capacity works with any scope.
See [API keys](https://instabox.sh/docs/security/api-keys.md).

One validated conventions value holds the deployment values. They are the
routing domain of private ports, the idle timeout, and the template with its
optional version. They also include the terminal tag prefix, the screen-helper
path, and the image process names. The routing domain defaults to
`instabox.tech`. The idle timeout accepts 300 to 1,800 seconds in whole
minutes, and a Free account accepts only 1,800 seconds. The tag prefix, the
helper path, and the process names have neutral defaults. The
[crate README](../crates/sandbox-instabox/README.md#deployment-conventions)
describes each value.

## Creation And Recovery

Every valid create sends one `POST /v1/machines` with these settings:

- An `Idempotency-Key` and a machine name, both derived from the durable
  create operation.
- `failFast: true`, `vault: false`, `secrets: []`, and no `env`.
- The configured template or the selected snapshot, and the size that
  [Size Selection](#size-selection) gives.
- Labels for deployment, owner, consumer, lifetime, operation, correlation,
  size, and profile.
- The lifetime settings that [Lifetimes](#lifetimes) gives.

Recovery only reads. It lists machines by their labels and reads the machine
by its name. It adopts exactly one machine that has the derived name, the
labels of the recorded request, `vault: false`, and no network policy. The
machine must report the requested snapshot, or no snapshot for a template
create. It must also report the size that the create sent: the selected size,
or for a profile size the size in its `sandbox.size` label, which both reads
must show. A one-shot machine must also report the lifetime evidence of
[Lifetimes](#lifetimes). An empty result stays in progress, and conflicting or
multiple candidates fail closed. Managed inventory lists only machines whose
deployment label equals the deployment ID that the caller gives.

With `failFast`, InstaBox refuses a create at once when no host has room, and
it creates nothing. When an accepted create fails before placement, InstaBox
deletes its machine, and recovery stays in progress until the consumer's bound
ends. A refusal that the [refusal rules](#account-capacity-and-refusals) type
never enters recovery. Every other non-`202` answer is delivery-ambiguous, and
recovery reads run. The adapter also recovers after a duplicate machine name,
`409 operation_conflict` with `retryable: false`, because only this operation
can hold that name.

## Size Selection

A provider size names an InstaBox size as `<vcpus>vcpu-<memMiB>mib`, for
example `4vcpu-8192mib`, the form of each account capacity offer. A create
sends a well-formed provider size without a check against the account.
InstaBox refuses a size that the account does not offer with
`spec_not_allowed`. Every other name and every selection of resource amounts
fail with `UnsupportedSizeSelection` before provider access. The name format
is part of this contract instead of an opaque name, because recovery reads the
same format from the `sandbox.size` label.

A template create sends the selected size, or the profile size when the
request selects none. A snapshot create sends a size only when the request
selects one. A create from a `sizeLocked` snapshot gets the size of its
source, and InstaBox refuses another size with `spec_not_allowed`. The adapter
does not read the snapshot before that create, because the shared contract
forbids a fallible read before a create.

## Lifetimes

A one-shot create sends `deleteAfterSeconds` equal to the maximum lifetime,
`autoSuspendAfterSeconds: 0`, and `maxRunMinutes: -1`. So InstaBox never
suspends the machine for idleness or for a maximum runtime, and it deletes the
machine at the deadline in any state. The adapter accepts 60 to 86,400 seconds
and rejects other values before provider access. No adapter call changes the
deadline, and access must not extend it.

A running and ready one-shot machine is `Ready` only with its lifetime
evidence. InstaBox must report `autoSuspendAfterSeconds: null`,
`maxRunMinutes: -1`, and a `deleteAt` no later than `createdAt` plus the
maximum lifetime plus 60 seconds. The 60 seconds cover the time until InstaBox
accepts the deadline. Every read path reports a one-shot machine without this
evidence as `Failed` with its machine ID, so that the caller can destroy it.
Recovery treats such a machine as a conflicting candidate. Create keeps its
`Creating` result and sends no extra read. Recovery ignores the idle timeout
of an `IdleAutoPause` machine, because configuration can change after the
create. The adapter checks this evidence instead of the create settings,
because a server can ignore `deleteAfterSeconds` or apply its own idle suspend.

Only a paid plan accepts `autoSuspendAfterSeconds: 0`. A Free account refuses
a one-shot create with `spec_not_allowed`, which the refusal rules classify.
The adapter does not change the request to fit the Free plan. An
`IdleAutoPause` create sends the configured idle timeout as
`autoSuspendAfterSeconds`, and InstaBox suspends the machine after that idle
time. The adapter never sends `suspend`, `resume`, or `wake` to a one-shot
machine. [Suspend And Resume](instabox-runtime.md#suspend-and-resume)
states the suspends that InstaBox makes by itself.
See [auto-pause](https://instabox.sh/docs/machines/auto-pause.md).

## Secrets And Network Boundary

The create settings `vault: false`, `secrets: []`, and no `env` keep every
Vault entry, org Secret, and machine variable out of the sandbox. The
[workload boundary](instabox-runtime.md#workload-boundary) states the
credential that each machine still holds.

The adapter supports `Open`, and an `Open` create sends no `networkPolicy`.
It rejects `Allowlist` with `UnsupportedNetworkPolicy` before provider access.
Recovery fails with `SandboxNetworkPolicyMismatch` when the machine has a
network policy. Configuration refuses a deployment deny rule that an `Open`
machine cannot apply. InstaBox keeps every machine out of private, loopback,
link-local, and reserved ranges, with or without a policy. For the reasons in
[Remaining Gaps](#remaining-gaps), the adapter offers no IP or CIDR list for
each request, no block-all profile, and no profile list of allowed addresses.

## Account Capacity And Refusals

Capacity reads `allowedSpecs` from `GET /v1/me`. The answer describes the
workspace of the configured key, which pays for every create of the key. Each
offer reports the vCPUs, the memory, and the `persistentDiskGiB` disk of the
size. The hourly price in USD is the vCPU count times 0.004 plus the memory in
GiB times 0.00225. Memory in GiB is `memMiB` divided by 1,024. No InstaBox
route returns a price, so these unit prices come from the pricing page on 1
December 2026. The price leaves out monthly credits, extra disk, egress, and
the Free plan, which InstaBox does not bill. Capacity leaves out a size with
GPUs, because an adapter create cannot select a GPU, and it never invents a
price for such a size. See
[pricing](https://instabox.sh/docs/account/pricing.md) and
[limits](https://instabox.sh/docs/account/limits.md).

InstaBox error codes decide the handled refusal of a create or a resume:

| InstaBox result | Required shared behaviour |
| --- | --- |
| `rate_limited`, or a `429` with the reason `extra_starts_daily_cap` | Temporary refusal with the `RateLimited` reason. Keep `retryAfterSeconds` or `Retry-After`. |
| `no_capacity` | Temporary refusal with the `OutOfCapacity` reason. Keep the supplied retry timing. |
| `template_unavailable`, `kernel_unavailable` | Temporary refusal with the `NoReadyMachine` reason. Keep the supplied retry timing. |
| `concurrency_limit` | Temporary refusal with the `AccountConcurrencyLimit` reason. Keep supplied retry timing, and invent no delay. |
| `quota_exceeded` | Refusal with the shared reason for an account quota with an unspecified limit, because the code covers several limits, such as the machine count and stored data, and only its `message` names the limit. Keep the supplied retry timing. |
| `credit_exhausted` | Billing refusal with the `TrialComputeLimitReached` reason. |
| Every other `402` code | Billing refusal with the `BillingRequired` reason. |
| `template_not_allowed`, `template_job_only` | Plan-size refusal with the `PlanRequired` reason. |
| `template_limit` | Refusal with the shared reason for a template limit. |
| `spec_not_allowed` | For a create, the classification below. |

After a definitive `spec_not_allowed` refusal of a create, the adapter reads
`GET /v1/me` once, and the snapshot when the create named one. It classifies
the refusal with `allowedSpecs`, `alwaysOnAllowed`, and `idleChoicesSeconds`:

- A size outside `allowedSpecs`, or other than the size of a `sizeLocked`
  snapshot, gives a plan-size refusal with the `PlanRequired` reason.
- A one-shot create with `alwaysOnAllowed: false` gives
  `TrialAutoStopRequired`.
- An idle timeout outside `idleChoicesSeconds` gives `TrialAutoStopRequired`,
  the closest shared type.

When a read fails, or the facts show no cause, the status rule applies. A
`400` gives a plan-size refusal with `PlanRequired`. A `403` gives
`TrialAutoStopRequired` for a one-shot create of 4 vCPUs and 8 GiB, and a
plan-size refusal with `PlanRequired` otherwise. The reads come only after a
definitive refusal, because the shared contract forbids a fallible read before
a create. The adapter uses the plan facts instead of the request alone, one
type for every code, or a delivery-ambiguous result, because sizes, admin
grants, and size-locked snapshots change.

## Saved Snapshots

Snapshot create sends one `POST /v1/machines/{id}/snapshots` with a unique
name derived from the correlation value and with `description` equal to
`sandbox-operation:<snapshot operation ID>`. InstaBox stores `description`,
returns it in the read and the list, and has no route that changes a snapshot
later. Recovery reads the full list and adopts exactly one snapshot with that
name, the requested `sourceMachineId`, and that exact marker. A snapshot with
that name and another source or another marker fails closed. Inventory and
inspection get no operation ID, so they require only a marker of this form. A
matching snapshot without one is an identity conflict. The marker gives the
[proof of creation](sandbox-image-contract.md#snapshot-identity-and-sources)
through a documented field, because InstaBox has no lookup by operation.
`pending` stays in progress, and only `ready` confirms success. A `failed`
snapshot returns its identity with `Failed` state, so that cleanup can delete
it.

Inventory and recovery read the whole snapshot list in one reply, because
InstaBox snapshots have no labels, and the list route has no filter and no
pages. That reply has its own validated limit, 8 MiB by default, and every
other control reply keeps the 1 MiB limit. A larger list gives retryable
`BackendUnavailable`. The adapter raises the limit of this route instead of a
streaming read or a terminal result for a large list. A streaming read
downloads the same bytes, and only a provider `name` filter makes the reply
size independent of the workspace.

A `429 quota_exceeded` capture reply gives the typed capture refusal of the
shared contract, with the reason for an account quota with an unspecified
limit. The caller then ends the request without recovery. `400` to `404` and
`409 machine_not_running`, each with an error envelope, give a typed error,
and a `404` gives `NotFound` for the source sandbox. Every other reply, the
duplicate-name `409 operation_conflict` included, and every transport failure
is delivery-ambiguous, and recovery reads run.

Capture accepts any source that InstaBox accepts. A save of a running machine
is live and does not pause the source. InstaBox refuses a save of a suspended
machine. Deletion completes on `204` or `404 not_found`, and deleting the
source machine keeps its snapshots.
See [snapshots](https://instabox.sh/docs/machines/snapshots.md).

## Destruction And Conformance

Destruction sends `DELETE /v1/machines/{id}` with `X-Confirm-Delete` equal to
the target machine ID of that request. It retries a retryable
`409 operation_conflict` within its budget. It completes only after a finished
delete operation or `404 not_found`. A wrong confirmation gets
`409 delete_confirmation_required` and deletes nothing.

Offline tests and construction smoke checks make no InstaBox call. The adapter
runs the complete [conformance harness](sandbox-conformance.md) and its
independent probes on a local TLS fake server with the production client. The
`live-instabox` feature compiles the live tests, and each live test is also
ignored. Live tests read `INSTABOX_API_KEY`, follow no redirect, and clean up
everything that they create.
