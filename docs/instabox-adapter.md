# InstaBox Adapter Contract

Status: These parts are not built yet:
[the typed refusal of `spec_not_allowed` and `template_not_allowed`](../plans/instabox-adapter.md#milestone-5-lifecycle-and-account-capacity),
[retry timing for a resume whose memory restore fails](../plans/follow-ups/instabox-restore-failure-result.md),
[the workload boundary and processes](../plans/instabox-adapter.md#milestone-8-runtime-base-and-processes), [files](../plans/instabox-adapter.md#milestone-9-files),
[terminals](../plans/instabox-adapter.md#milestone-10-terminals), [image preparation](../plans/instabox-adapter.md#milestone-11-image-preparation),
[port ingress](../plans/instabox-adapter.md#milestone-12-port-ingress), [screens and the complete harness](../plans/instabox-adapter.md#milestone-13-screens),
and [the live tests](../plans/instabox-adapter.md#milestone-14-live-tests-and-docs).
Today both refusal codes are delivery-ambiguous, so a Free account's refusal
of a one-shot create is not yet a typed provider refusal. Today a resume whose
memory restore fails gives a state conflict with the `Failed` state and no
retry timing.

The InstaBox adapter implements lifecycle, resumable lifecycle, saved
snapshots, image preparation, processes, files, terminals, port ingress,
screens, and account capacity for [InstaBox](https://instabox.sh). It follows
the [shared sandbox contract](sandbox-contract.md) for each capability.
InstaBox calls a sandbox a machine and a pause a suspend. The
[crate README](../crates/sandbox-instabox/README.md) describes construction.

## Remaining Gaps

| Gap | InstaBox reason |
| --- | --- |
| Egress allowlist | The adapter supports `Open` only. InstaBox applies a domain entry through its own resolver and opens every port of each resolved address. It checks no SNI, so it cannot meet the shared domain rule. See [network policy](https://instabox.sh/docs/security/network-policy.md). |
| A pause that is sure to keep memory | When InstaBox cannot restore the memory of a suspended machine, a resume boots the machine fresh with its files. See [lifecycle](https://instabox.sh/docs/machines/lifecycle.md). |
| One-shot port ingress | A publish changes the port list of the machine, and one-shot access must not mutate. |

## Authentication And Transport

The API origin is `https://api.instabox.sh`. Configuration can name another
validated HTTPS origin, such as a local fake server. Requests send the key in
the `X-API-Key` header, and the key stays outside the sandbox. Credentialed
requests never follow redirects. The adapter bounds response bodies, process
output, and operation time. See the [API introduction](https://instabox.sh/docs/api-reference/introduction.md).

InstaBox error codes decide each handled result, as
[Account Capacity And Refusals](#account-capacity-and-refusals),
[Saved Snapshots](#saved-snapshots), [Pause And Resume](#pause-and-resume),
and [Destruction And Conformance](#destruction-and-conformance) say. It never copies `message`, because the message can
echo names, IDs, and network entries. `Debug` output and errors never show the
key, a private-port token, a signed upload URL, or an SSH token.

The adapter uses one API key that holds the scopes of the exposed
capabilities. It has no key kinds and no mapping from key scope to capability.
Machine and operation reads need `machines:read`, and machine deletes need
`machines:delete`. Creates, suspends, resumes, commands, file reads and
writes, and port publishes need `machines:write`. Snapshot reads, saves, and
deletes need `images:read`, `images:write`, and `images:delete`. Snapshot
capture also needs `machines:read`, because capture refuses a browser-session
source before dispatch, and only a machine read shows the consumer class. The key
reaches only its own workspace, and account capacity works with any scope.
See [API keys](https://instabox.sh/docs/security/api-keys.md).

## Deployment Conventions

One validated InstaBox conventions value holds the deployment values. They are
the routing domain of private ports, the idle timeout, and the template with
its optional version. They also include the terminal tag prefix, the
screen-helper path, and the image process names.

The routing domain defaults to `instabox.tech`. The idle timeout accepts 300
to 1,800 seconds in whole minutes, and a Free account accepts only 1,800
seconds. The tag prefix, the helper path, and the process names have neutral
defaults. The [crate README](../crates/sandbox-instabox/README.md#deployment-conventions) describes each value.

## Creation And Recovery

Every valid create sends one `POST /v1/machines` with these settings:

- An `Idempotency-Key` and a machine name, both derived from the durable
  create operation.
- `failFast: true`, `vault: false`, `secrets: []`, and no `env`.
- The configured template and the selected size, or the selected snapshot.
- Labels for deployment, owner, consumer, lifetime, operation, correlation,
  size, and profile.
- The lifetime settings that [Lifetimes](#lifetimes) gives.

Recovery only reads. It lists machines by their labels and reads the machine
by its name. It adopts exactly one machine that has the derived name, the
labels of the recorded request, `vault: false`, and no network policy. The
machine must report the requested snapshot, or no snapshot for a template
create. It must also report the size that the create sent: the selected size,
or for a profile size the size in its `sandbox.size` label, which both reads
must show. An empty result stays in progress, and conflicting or multiple
candidates fail closed. Managed inventory lists only machines whose
deployment label equals the deployment ID that the caller gives.

With `failFast`, InstaBox refuses a create at once when no host has room, and
it creates nothing. When an accepted create fails before placement, InstaBox
deletes its machine. Recovery then stays in progress until the consumer's
bound ends. `template_unavailable` and `kernel_unavailable` are temporary refusals, so
they never enter recovery. A non-`202` create answer without a typed refusal
is delivery-ambiguous, and recovery reads run. A duplicate machine name gets `409 operation_conflict` with
`retryable: false`. The adapter treats it as delivery-ambiguous and recovers,
because only this operation can hold that name.

## Lifetimes

A one-shot create sends `deleteAfterSeconds` equal to the maximum lifetime,
`autoSuspendAfterSeconds: 0`, and `maxRunMinutes: -1`. So InstaBox never
suspends the machine for idleness or for a maximum runtime. It deletes the
machine at the deadline in any state. The adapter accepts 60 to 86,400 seconds
and rejects other values before provider access. No adapter call changes the
deadline, and access must not extend it.

Only a paid plan accepts `autoSuspendAfterSeconds: 0`. A Free account refuses
a one-shot create with a typed provider refusal. The adapter does not change
the request to fit the Free plan. An `IdleAutoPause` create sends the
configured idle timeout as `autoSuspendAfterSeconds`. InstaBox suspends the
machine after that idle time. The adapter never sends `wake` or `resume` by
itself. See [auto-pause](https://instabox.sh/docs/machines/auto-pause.md).

## Secrets And Network Boundary

The create settings `vault: false`, `secrets: []`, and no `env` keep every
Vault entry, org Secret, and machine variable out of the sandbox. Every exec
sends `noHistory: true`, so InstaBox keeps no command text or output in its
history. Each running machine still holds a port-agent credential in
`/run/instabox-port/agent.json`. It belongs to the controller and can publish
any port of the machine on a public URL. So the adapter must not describe a
protected sandbox as one that holds no credentials.

The login user, `Machine.guestUser`, is a trusted controller. Every InstaBox
exec, file write, terminal, and SSH session runs as this user with
passwordless sudo, also on a machine restored from a snapshot. The adapter
refuses a `root` login user and fails closed without passwordless sudo.
Caller processes, terminal shells, image setup, and screen helpers run as a
restricted non-root workload account, which the adapter creates or validates.
That account has no supplementary groups, so it is in neither `sudo` nor
`docker`. Each workload child starts without inherited credentials or private
descriptors and with Linux no-new-privileges.

InstaBox runs the controller's login profile before every exec, also for
`argv`. So the workload must not be able to write any file that this login
shell reads, or its code could run as the controller. The adapter locks
`/data/home` to mode `0700` and creates `/workspace` for the workload. The
workload cannot read the port-agent credential or `/run/instabox/secrets`.

Trusted state lives in a root-owned `0700` directory on `/data`. It stays off
the root disk, because any `images:read` key can read the root-disk files of a
snapshot. These rules also hold on restored machines.

A runtime call fails before caller work starts while the built-in desktop runs
or a VNC server listens on loopback. Never start the built-in desktop on an
adapter sandbox. Its VNC server has no password and runs as the controller, so
a workload could use it to act as the controller. The adapter refuses instead
of only documenting this rule, because one desktop start from the dashboard
would otherwise break the boundary silently. See [desktop](https://instabox.sh/docs/access/desktop.md).

The adapter supports `Open`, and an `Open` create sends no `networkPolicy`.
It rejects `Allowlist` with `UnsupportedNetworkPolicy` before provider access.
Recovery fails with `SandboxNetworkPolicyMismatch` when the machine has a
network policy. Configuration refuses a deployment deny rule that an `Open`
machine cannot apply. InstaBox keeps every machine out of private, loopback,
link-local, and reserved ranges, with or without a policy.

## Account Capacity And Refusals

Capacity reads `allowedSpecs` from `GET /v1/me`. The answer describes the
workspace of the configured key, and that workspace pays for every create of
the key. Each offer reports the vCPUs, the memory, and the `persistentDiskGiB`
disk of the size. The hourly price in USD is the vCPU count times 0.004 plus
the memory in GiB times 0.00225. Memory in GiB is `memMiB` divided by 1,024.
No InstaBox route returns a price, so these unit prices come from the pricing
page on 1 December 2026.

The price does not include monthly credits, extra disk, or egress. It also
ignores the Free plan, which InstaBox does not bill. Capacity leaves out
a size with GPUs, because an adapter create cannot select a GPU, and it never
invents a price for such a size.
See [pricing](https://instabox.sh/docs/account/pricing.md) and [limits](https://instabox.sh/docs/account/limits.md).

InstaBox error codes decide the handled create refusal:

| InstaBox result | Required shared behaviour |
| --- | --- |
| `rate_limited` | Temporary refusal with the `RateLimited` reason. Keep `retryAfterSeconds` or `Retry-After`. |
| `no_capacity` | Temporary refusal with the `OutOfCapacity` reason. Keep the supplied retry timing. |
| `template_unavailable`, `kernel_unavailable` | Temporary refusal with the `NoReadyMachine` reason. Keep the supplied retry timing. |
| `concurrency_limit`, or `quota_exceeded` for the machine count | Temporary refusal with the `AccountConcurrencyLimit` reason. Keep supplied retry timing, and invent no delay. |
| `credit_exhausted` | Billing refusal with the `TrialComputeLimitReached` reason. |
| Every other `402` code | Billing refusal with the `BillingRequired` reason. |
| `spec_not_allowed`, `template_not_allowed` | A typed provider refusal. |

## Saved Snapshots

Snapshot create sends one `POST /v1/machines/{id}/snapshots` with a unique
name derived from the correlation value. InstaBox snapshots have no labels,
and their list has no filter. So recovery reads the full list and adopts
exactly one snapshot with that name and the requested `sourceMachineId`. A
snapshot with that name and another source fails closed. `pending` stays in
progress, and only `ready` confirms success. A `failed` snapshot returns its
identity with `Failed` state, so that cleanup can delete it.

A capture reply that proves that InstaBox made no snapshot gives a typed
error: `400` to `404`, `409 machine_not_running`, and `429 quota_exceeded`,
each with an error envelope. A `404` gives `NotFound` for the source sandbox.
Every other reply, the duplicate-name `409 operation_conflict` included, and
every transport failure is delivery-ambiguous, and recovery reads run.

Capture accepts any source that InstaBox accepts. A save of a running machine
is live and does not pause the source. InstaBox refuses a save of a suspended
machine. A create from a `sizeLocked` snapshot gets the size of its source,
and InstaBox refuses another size with `spec_not_allowed`. The adapter does
not read the snapshot before that create, because the shared contract forbids
a fallible read before a create. Deletion completes on `204` or
`404 not_found`, and deleting the source machine keeps its snapshots.
See [snapshots](https://instabox.sh/docs/machines/snapshots.md).

## Pause And Resume

Pause suspends a running `IdleAutoPause` machine with `POST /v1/machines/{id}/suspend`.
Resume uses `POST /v1/machines/{id}/resume`. A suspend keeps memory and
processes. A resume that cannot restore them boots the machine fresh with its
files and reports `processesPreserved: false`. That resume still succeeds,
because the shared contract does not promise memory. `restore_failed` and
`machine_cooldown` map to typed errors that keep any supplied retry timing.

Pause fails on a one-shot sandbox before any mutation. Resume never sends
`resume` or `wake` to a one-shot sandbox. Inspection maps every machine state
to a shared state, and a suspended `IdleAutoPause` machine is `Paused`.

Every runtime call reads the machine first. A call on a manually suspended
machine fails with a typed state error and sends no runtime request. InstaBox
answers exec on such a machine with `409 machine_not_running` and does not
wake it. InstaBox wakes a machine that suspended for idleness when a runtime
call uses it.

## Processes And Files

InstaBox exec gives no PID and no start event. It stops a command at 600
seconds and kills it when its stream closes. It also replaces invalid UTF-8
output. So caller work runs under a detached trusted supervisor instead of a
direct exec, and a closed or timed-out exec does not end that work.

The public start event carries the PID of the actual workload child. Output
travels in exact base64 frames, so stdout and stderr keep every byte. A stream
reconnects across the 600-second exec limit with exact offsets, so the shared
3,600-second limit applies. Cleanup kills a process only when its PID, start
time, and boot ID all match.

The adapter never reads or writes a caller's final path through the InstaBox
file routes. Those routes follow symlinks, read as root, write as the
controller, and cannot set an owner. Trusted helpers do every final read and
replacement without following a symlink, and the workload owns the final file.

Exec and file requests share one InstaBox pool across every machine that the
key reaches. The pool holds 32 requests on Free, 64 on Pro, and 256 on Builder
and above. A stream holds one slot for its whole run. The adapter reports the
`429 quota_exceeded` of a full pool as retryable provider unavailability.

## Terminals

Terminal shells run as the workload, and the
[terminal contract](sandbox-terminal-screen-contract.md) applies in full. The
adapter does not use the InstaBox terminal WebSocket, SSH, or mosh, because
each logs in as the controller and gives no input acknowledgment. After a
resume that boots fresh, an old terminal reports `Exited` with its retained
transcript, and no new process can match its identity.

## Image Preparation

Preparation requires a platform owner and validates every staged file and
command before provider access. Setup and verification run as the workload in
non-login shells. The scrub runs every shared scrub step and stops the
processes with the configured image process names. A prepared image holds no
private-port token. The scrub fails when the workload can read the port-agent
credential.

The scrub zeroes `/data/swapfile`, because a snapshot carries that file and it
can hold paged-out secrets. Preparation fails when the scrub cannot zero the
swapfile. The size measurement runs as root and never returns a partial total.

## Port Ingress

Port ingress publishes one private port and returns a call-local HTTPS
upstream with a cookie credential.

- Port 0, ports below 1024, 5901, and 6768 fail with `InvalidPort` before any
  provider request. InstaBox publishes only ports 1024 to 65535 and reserves
  5901 and 6768.
- A one-shot sandbox fails with `BackendUnavailable`, as on E2B and Boat.
- The port is always private, because a public port has no token.
- The host is `<port>-<machine id without m_>.<routing domain>`. The machine
  ID must start with `m_`, and the rest must be a valid DNS label.
- The credential is the cookie `__Host-instabox_port_auth` with the raw token.
  Consumers forward it as the [shared contract](sandbox-contract.md#port-ingress) says.

The adapter uses the cookie instead of the `Authorization: Bearer` header that
InstaBox also accepts. The proxy strips its own cookie and keeps the other
cookies and the app's own `Authorization` header. A header credential would
replace that app header. The app must listen on a non-loopback address. A
machine hosts at most 16 ports. See [ports](https://instabox.sh/docs/access/ports.md).

## Screens

Screens use the E2B design. The sandbox starts from a screen-capable snapshot.
A template helper at the configured screen-helper path runs as the workload.
Consumers reach the screen through port ingress, so a template must put its
bridges on ports that port ingress does not refuse. Every resize runs under
the trusted supervisor and accepts only the three proven outcomes of the
[E2B contract](e2b-adapter.md#files-processes-terminals-and-screens).

The adapter never uses the built-in desktop for screens. Its VNC server has no
password and runs as the controller. Its sizes of 800 to 2,560 by 600 to 1,600
pixels are also narrower than the shared viewport range.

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
everything that they create. A live snapshot can take minutes to become
`ready`, so the live snapshot test sets its own readiness budget.
