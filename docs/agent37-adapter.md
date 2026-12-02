# Agent37 Adapter Contract

Status: Nothing on this page is built yet. Plan milestones build
[configuration, transport, sizes, creation, recovery, and lifetimes](../plans/agent37-adapter.md#milestone-2-crate-configuration-transport-and-lifecycle),
[the template checks, the trusted runtime, and processes](../plans/agent37-adapter.md#milestone-3-trusted-runtime-base-and-processes),
[files](../plans/agent37-adapter.md#milestone-4-files), [pause and resume](../plans/agent37-adapter.md#milestone-5-resumable-lifecycle),
[snapshots](../plans/agent37-adapter.md#milestone-6-saved-snapshots), [port ingress](../plans/agent37-adapter.md#milestone-7-port-ingress),
[terminals](../plans/agent37-adapter.md#milestone-8-terminals), [image preparation](../plans/agent37-adapter.md#milestone-9-image-preparation),
[screens](../plans/agent37-adapter.md#milestone-10-screens), and
[the complete harness run and the live tests](../plans/agent37-adapter.md#milestone-11-live-tests-and-shared-files).

The Agent37 adapter implements lifecycle, resumable lifecycle, saved
snapshots, image preparation, processes, files, terminals, port ingress, and
screens for [Agent37 Cloud](https://www.agent37.com/docs/). It follows the
[shared sandbox contract](sandbox-contract.md) for each capability. Agent37
calls a sandbox an instance and a pause a sleep. The
[crate README](../crates/sandbox-agent37/README.md) describes construction and
the deployment conventions.

Nobody has checked this page against the live Agent37 API, because no Agent37
credential exists. Each Agent37 fact comes from Agent37's public docs of
2 December 2026. The words "Agent37 said" mark a vendor statement that
Agent37 gave by email in late November 2026.
[Assumptions that need a live run](#assumptions-that-need-a-live-run) lists
the facts that only a live run can settle.

## Remaining Gaps

The adapter does not offer these behaviours. Each gap has an Agent37 reason.

| Gap | Agent37 reason |
| --- | --- |
| Account capacity | Agent37 publishes monthly rates and meters each minute at the monthly rate divided by 730 hours. The shared exact hourly price cannot hold that rate, and the shared price unit has no month. See [compute pricing](https://www.agent37.com/docs/agents-api/billing.md#compute-pricing). |
| Egress allowlist | Agent37's `network` allow list differs from the shared rule. Its `*.x` entry also matches `x`, its domain entries cover only HTTPS on port 443, and it refuses IPv6 entries. See [network access](https://www.agent37.com/docs/agents-api/instance-network.md). |
| A pause that is sure to keep memory | "In-memory state usually survives a wake, but it is not guaranteed." A wake that rebuilds the instance boots it fresh. See [auto-sleep](https://www.agent37.com/docs/agents-api/instance-auto-sleep.md). |
| Deletion of a one-shot sandbox at its deadline | Agent37 never deletes a running instance. Auto-delete counts only while an instance sleeps or is stopped. See [auto-delete](https://www.agent37.com/docs/agents-api/instance-auto-delete.md). |

## Authentication And Transport

The control plane is `https://api.agent37.com/v1`, with the key in
`Authorization: Bearer`. Exec runs on `https://sandbox.agent37.app`, with the
raw key in `X-Agent37-Key`. Each configured origin is an exact HTTPS origin
with no path, query, or fragment. Credentialed requests never follow
redirects. The adapter adds the key only after it checks the host and every
route identifier. An instance ID must have exactly 10 characters, each a
lowercase letter or a digit. The adapter bounds operation time and every
response body, the full instance list included. See
[two planes, one key](https://www.agent37.com/docs/agents-api/concepts.md#two-planes-one-key).

The adapter calls instance create, list, read, delete, sleep, and start. It
also calls exec, signed URLs, snapshots, and template read and delete. It
never sends an update, restart, resize, restore, stop, or fork. The control
plane answers an error as `{"error": {"code", "message", "detail"}}`, and the
exec host can answer a flat `{"error": "<code>"}`. The adapter branches on the
code. It never copies `message` or `detail`, because `detail` holds the tail
of the container console. See
[errors](https://www.agent37.com/docs/agents-api/errors.md).

The adapter takes one API key, with no key kinds and no map from key scope to
capability. Agent37 said that one key covers the whole workspace and that
scoped keys are on its roadmap. It also said that the dashboard can lock a key
to server IP addresses. The key is root on every instance: "any path the key
can reach on the instance's filesystem is fair game". So the key never leaves
the adapter. No sandbox, consumer result, `Debug` output, or error holds it.
Each SSH key of the workspace also logs in as root on every instance, and the
adapter registers none. See
[files](https://www.agent37.com/docs/agents-api/files.md) and
[SSH](https://www.agent37.com/docs/agents-api/ssh.md#keys-are-workspace-wide).

## Profiles And Templates

One validated conventions value holds the deployment values. The idle timeout
accepts Agent37's range of 300 to 86,400 seconds. The embed link lifetime
accepts Agent37's range of 60 to 604,800 seconds, because Agent37 clamps
other values without an error. The
[crate README](../crates/sandbox-agent37/README.md#deployment-conventions)
lists each value and its neutral default.

Each profile names a workspace template, a `type`, a `region`, a default
shape, a disk, and a `mount_path`. Configuration rejects these values before
any request:

- A template name that breaks Agent37's rule `^[a-z][a-z0-9-]{1,62}$`. A
  name can end with an `@<revision>` pin. A name with the reserved `agent37-`
  prefix also fails, so no profile names a system template or another
  workspace's template.
- The `default` type outside region `us`, because Agent37 runs it only there.
- A shape or a disk that the type does not offer, as [Sizes](#sizes) says.
- A `mount_path` that is not absolute, or that is `/`.

The neutral defaults are type `default`, region `us`, and `mount_path`
`/workspace`. So caller data lives on the billed disk, not on the shared
10 GB operating-system layer. A root bootstrap step makes the workload account
own that mount. `default` is a gVisor container with its own user-space
kernel, so caller code does not reach the host kernel. `vm` is a KVM machine
at 2.5 times the compute rate. A profile that needs a screen, or a kernel
feature that gVisor lacks, uses `vm`. `performance` is a `vm` with dedicated
cores at 4 times the rate. On every type, caller code can use only rootless
Docker, because bootstrap refuses a workload account in the `docker` group.

The template belongs to the deployment and meets these requirements:

- Its default user is the configured controller account, which is not root.
- No non-root account, the controller included, can use `sudo`.
- It has `/bin/sh`, `/usr/bin/python3` 3.10 or later, `/usr/sbin/useradd`,
  and `/usr/bin/sudo` with the standard rule that lets root run any command.
  Each copied helper command starts with `sudo -n env -i`, which works when
  root runs it.
- Its first process runs for the life of the instance, as Agent37 requires
  for an image that serves no port.
- No process listens on a port, an abstract Unix socket, or a pathname Unix
  socket that the workload can connect to. A root-owned SSH listener on port
  22022 is the only exception.

`agent37-base` and the agent templates serve "a shell in the container" on
port 7681, and the docs do not say which account runs it. A workload that
reaches such a service can act as its account, so the template runs no
platform service. One rejected alternative is to stop the shell on
`agent37-base`, whose start logic is unknown. Another is a network namespace
for the workload, whose gVisor support is unknown. Nested containers on `vm`
are rejected too, because they cost 2.5 times the compute.

Every trusted helper command runs through exec with `"user": "root"`. Uploads
into private staging run as the default user, the controller. Caller work runs
as the restricted workload account under a root supervisor. So no non-root
account in the instance can reach root. Rejected alternative: a controller
with passwordless `sudo`, as on Boat, which gives one more account a path to
root.

Each trusted bootstrap refuses runtime work in these cases:

- The default user is root or differs from the configured controller.
- The controller or the workload can use `sudo`.
- The root listener guard finds a socket that an account other than the
  workload owns. The guard checks TCP and UDP listeners, abstract Unix
  sockets, and pathname Unix sockets that the workload can connect to. The
  only exception is a root-owned SSH listener on port 22022.
- A self-check fails. The self-checks cover the system calls that the helpers
  need under gVisor, the `/proc` permissions, the socket owner map, and the
  managed-token override.

The guard runs only at a bootstrap. A service that starts between two
bootstraps can serve workload processes that already run, with the rights of
its account. Every later bootstrap refuses work. This residual risk stays.

The docs say that the entrypoint is PID 1 and that no init system runs.
Agent37 said that systemd runs today on a `vm` instance with the entrypoint
`unshare --pid --fork --mount-proc /lib/systemd/systemd`. Agent37 also said
that until native boot ships, `systemctl` runs over exec with the prefix
`nsenter -t $(pgrep -o -x systemd) -p -m systemctl ...`. The adapter needs no
init system. A template with systemd must still pass the listener guard.

## Secrets And Network

Caller processes, terminal shells, image setup, and screen helpers run as the
workload account, also on restored instances. Bootstrap creates the default
`sandbox-workload` account when it is missing, and it validates any other
configured account. The workload has no `sudo` rule and no privileged group.
It cannot read the controller home, the trusted state, or the
`/proc/<pid>/environ` file of another account.

Every instance boots with `AGENT37_MANAGED_TOKEN`, the managed service URLs,
and `AGENT37_INSTANCE_ID` in its environment. Accounts from before
20 November 2026 also get the token as `AGENT37_STARTER_TOKEN` and
`OPENCLAW_STARTER_TOKEN`. The token can spend workspace credit, and the docs
give no way to remove it. So every create sends `env` with an inert value for
these three names, and sends no `budget`. The instance budget then stays 0,
and Agent37 refuses paid managed calls. Trusted helpers and caller processes
inherit no environment. The instance still holds platform values, so the
adapter must not describe a sandbox as free of credentials. See
[managed services](https://www.agent37.com/docs/agents-api/managed-services.md).

The adapter supports `Open` only. Create and recovery reject `Allowlist` with
`UnsupportedNetworkPolicy` before any request. A create sends no `network`,
so Agent37 applies `allow-all`. Recovery requires `network` to read
`allow-all`, and returns `SandboxNetworkPolicyMismatch` for another value.
Profiles hold no deny rules, because Agent37 blocks private ranges, other
instances, and the host under every policy. Agent37's `network` field also
accepts `deny-all` or an allow list of up to 100 domains and IPv4 entries.
The adapter does not use the field, for the reason in
[Remaining Gaps](#remaining-gaps).

## Sizes

A provider size names one exact shape, as vCPU x GB of memory. Each shape has
its own disk range in GB:

| Shape | Disk on `default` | Disk on `vm` and `performance` |
| --- | --- | --- |
| `2x4` | 2 to 12 | 2 to 60 |
| `4x8` | 2 to 20 | 2 to 100 |
| `4x16` | 2 to 40 | 2 to 100 |
| `4x32` | 2 to 80 | 2 to 100 |
| `8x64` | Not offered | 2 to 100 |

A create without a size uses the profile's shape and disk. A provider size
uses the profile disk, which must fit the range of that shape. A resource
request maps to the smallest shape whose vCPU, memory, and disk range meet
every amount. Its disk is the requested amount, rounded up to whole GB. The
adapter counts an Agent37 GB as 10^9 bytes, so a request in binary units
never gets less. A selection that the adapter cannot map fails before
dispatch with `UnsupportedSizeSelection`.

So the adapter never asks for more vCPU than a shape has. Agent37 would
answer such a request with the cores of the shape and no error. After
create, the returned `resources` must equal the requested shape and disk. A
mismatch is delivery-ambiguous. Recovery then adopts the instance as
`Failed`, so that the caller destroys it. See
[instance sizing](https://www.agent37.com/docs/agents-api/instance-sizing.md).

## Creation And Recovery

Every valid create sends one `POST /v1/instances` directly after local
validation, with no inventory read before it. The body holds the profile
template or the snapshot reference, the profile `type`, `region`, and
`mount_path`, and the shape and disk as `resources`. It also holds the inert
`env` values and the lifetime settings of [Lifetimes](#lifetimes). Its
`metadata` holds the deployment, profile, owner, consumer, lifetime, size,
network policy, snapshot selection, operation, sandbox, and correlation
values under the configured prefix. The body holds no `budget`, `network`, or
`public_ports`, and no `name` with caller data. Create has no idempotency key.
Agent37 answers `201` once the instance is `running`. The client timeout of
the create covers a `vm` boot, so that fewer creates become ambiguous.

Only these exact codes in the control-plane error object prove that no
instance started:

| Agent37 answer | Shared result |
| --- | --- |
| `402 insufficient_balance` | Billing refusal with the `BillingRequired` reason. |
| `409 instance_limit_reached` | Temporary refusal with the `AccountConcurrencyLimit` reason and no invented retry delay. |
| `503 no_capacity` | Temporary refusal with the `OutOfCapacity` reason. |

Every other answer after dispatch is delivery-ambiguous. This includes `400`,
`401`, `403`, `409 try_again`, `502 provisioning_failed`, and a timeout. The
shared interface has no typed result for them, as on Boat. A local
validation failure returns `SandboxCreateNotSent` with its typed cause.

After a `201`, the instance must have a usable ID and the requested template,
`type`, `region`, `mount_path`, resources, lifetime settings, and metadata.
Its `network` must read `allow-all`, and it must have no public port. A
mismatch is delivery-ambiguous, never success.

Recovery never sends a create. The instance list has no filter and no
documented paging, so recovery reads all of it. It adopts exactly one
instance whose metadata matches the original request exactly. When that
instance fails another check after create, recovery adopts it as `Failed`,
so that the caller destroys it. A different network policy returns
`SandboxNetworkPolicyMismatch` instead. Zero matches stay in progress.
Several matches or a conflicting identity fail closed. A fork keeps the
metadata of its source, so a fork of an adapter instance makes recovery fail
closed. A `502 provisioning_failed` create can leave a `failed` instance,
which recovery adopts as `Failed`. An invalid row is retryable
`BackendUnavailable`. A list above the body bound is retryable
`BackendUnavailable` too, never zero matches.

Managed inventory lists the instances that have the requested deployment in
their metadata. It returns recognized owner, consumer, lifetime, and
correlation values, and it leaves the others unknown. Inspection maps the
Agent37 status as follows:

- `running` is `Ready`. `provisioning`, `starting`, `restarting`, and
  `updating` are `Creating`.
- For `IdleAutoPause`, `sleeping`, `waking`, `stopping`, and `stopped` are
  `Paused`. [Lifetimes](#lifetimes) gives the one-shot states.
- `failed` is `Failed`, `deleting` is `Destroying`, and `deleted` is
  `Destroyed`. An instance whose settings conflict with its metadata is
  `Failed`.
- A `404` returns `NotFound`, because Agent37 gives the same answer for a
  deleted, an unknown, and a foreign instance.

## Lifetimes

An `IdleAutoPause` create sends `auto_sleep: true`, the configured idle
timeout, and `auto_delete_seconds: null`. Agent37 counts only exec calls and
data on the instance URLs as activity. A `background: true` command and an
API read do not count. So background work does not keep a sandbox awake. A
sleep freezes it, and a wake that boots fresh ends it.

`OneShot` accepts at most 86,400 seconds, Agent37's largest idle timeout. A
longer lifetime fails before dispatch with `InvalidSeconds`. The deadline is
the instance's `created` time plus the lifetime in its metadata, so a slow
`vm` create uses part of a short lifetime. A one-shot create sends
`auto_sleep: true`, `idle_timeout_seconds` equal to the larger of 300 and the
lifetime, and `auto_delete_seconds: 3600`. So the instance cannot sleep for
idleness before its deadline. Agent37 never deletes a running instance, so
the adapter builds the deadline in three parts:

- Each trusted bootstrap of a one-shot sandbox starts a root watchdog when
  none runs. The watchdog ends every workload process at the deadline, and
  it keeps ending them after the deadline.
- After the deadline, the adapter refuses every runtime call and every
  snapshot capture before any request, with
  `SandboxStateConflict { state: Destroying }`. Inspection and inventory
  report `Destroying`. Nothing that the adapter sends counts as activity.
  Every embed link of the sandbox expires by the deadline, because an open
  link could keep an abandoned instance awake.
- Agent37 then sleeps the abandoned instance within one idle timeout of its
  last activity, and it deletes the instance one to two hours later.

This differs from the shared contract, in which the provider deadline ends the
sandbox. After the deadline, an abandoned instance can bill compute for up to
its idle timeout. That timeout is the larger of 300 seconds and one more
lifetime. The instance bills its disk until the deletion. So consumers must
destroy completed work explicitly. One rejected alternative is to refuse
`OneShot`, which also blocks the shared resumable probe. Another is a deadline
without the provider net, which bills an abandoned sandbox without limit.

Before its deadline, a one-shot sandbox that Agent37 reports as `sleeping`,
`waking`, `stopping`, or `stopped` is `Failed`. The adapter never sleeps,
wakes, or starts a one-shot sandbox. Pause fails with `BackendUnavailable`
before any mutation, as on Boat. Resume only reads a one-shot sandbox. A
running sandbox succeeds, and any other state fails with
`SandboxStateConflict`. No access moves the deadline, because the adapter
derives it from `created`. See
[auto-sleep](https://www.agent37.com/docs/agents-api/instance-auto-sleep.md)
and [auto-delete](https://www.agent37.com/docs/agents-api/instance-auto-delete.md).

## Pause, Resume, And Wakes

Pause sends `POST /v1/instances/{id}/sleep` to a running `IdleAutoPause`
instance and waits, with a bound, for `sleeping`. A pause of a sleeping
instance succeeds. A `502 memory_not_saved` answer also confirms the pause.
The instance then sleeps without its memory, and the shared contract promises
no memory. The adapter never stops an instance, because a stop always loses
memory and a sleep usually keeps it.

Resume sends `POST /v1/instances/{id}/start` and waits, with a bound, for
`running`. It maps `402 insufficient_balance` to a billing refusal. It maps
`409 instance_limit_reached` and `409 capacity_unavailable` to temporary
refusals. A wake that rebuilds the instance boots it fresh, with its files
but without its processes. See
[sleep](https://www.agent37.com/docs/agents-api/instances/sleep.md) and
[start](https://www.agent37.com/docs/agents-api/instances/start.md).

A pause does not hold an instance down. A request to an instance URL, an
opened embed link, an exec, or a start wakes a sleeping instance. Every
process, file, terminal, port-ingress, image, and screen call reads the
instance before its first exec or link request:

- On a sleeping `IdleAutoPause` instance, the call continues, and its exec
  wakes the instance. On a `waking` instance, the call waits within its
  budget.
- A read-only exec on a sleeping instance fails with
  `SandboxStateConflict { state: Paused }` before any exec, because
  read-only execution targets a live sandbox. A sleep can still start between
  the read and the exec. The exec then wakes the instance.
- On a `stopped` or `failed` instance, the call fails with
  `SandboxStateConflict` before any exec.

## Processes And Files

Agent37 exec runs one `sh -c` string as the default user or as root. It has
no stdin, PTY, or streaming. It cuts the middle of a `stdout` or `stderr`
above 512 KB and sets `truncated`. It caps the body at 1 MB, waits at most
900 seconds, and runs at most 48 commands at a time on one instance. Exit
codes 125 to 127 can come from the container runtime. Agent37 keeps a `name`
while its command runs and for five minutes after the command ends. In that
window, a resend with the same name returns the first run. See
[exec](https://www.agent37.com/docs/agents-api/exec.md).

The adapter meets the [process contract](sandbox-process-contract.md) and the
[file contract](sandbox-file-safety.md) within these limits:

- A detached trusted supervisor, started with `background: true`, runs each
  process. It writes bounded framed output to root-owned storage. Collected
  and streaming runs read that output through long-poll execs, and each long
  poll ends well within the 900-second wait.
- The `stdout` of each answer stays below 512,000 bytes after base64 and
  framing. An answer with `truncated: true` fails closed.
- Each `command` string is at most 96 KiB, encoded input included, because
  Linux caps one argument at 128 KiB.
- The adapter runs fewer than 48 commands at once on one instance.
- Every exec has a unique `name`. A resend after an uncertain answer repeats
  the same name and body, and only within five minutes of the first send.
  That time is always inside Agent37's window. After it, the adapter settles
  the step through its trusted state, never through a resend.
- The adapter retries `503 try_again`, `503 wake_failed`, and
  `503 wake_timeout` within the call budget, because those commands never
  started.
- Completion needs the trusted framing and a normal supervisor exit. An exec
  exit code alone never proves completion.
- Caller argv, working directory, and environment travel in a private staged
  manifest, never in shell syntax.
- Exec command text carries encoded caller data. It stays out of `Debug`,
  errors, and diagnostics.

Uploads travel in exec commands into private staging. Downloads read chunks
of at most 256 KiB, so each base64 answer stays below the output cap. The
trusted atomic writer and its reconciler replace the file after they verify
the caller's SHA-256 digest. The adapter does not use the `/v1/files` API,
because only agent templates serve it and it reaches every path that the key
reaches. It does not use SSH, `scp`, or SFTP, because they need a workspace
SSH key, which is root on every instance.

## Saved Snapshots

A saved snapshot is a workspace template. The snapshot call saves the whole
disk while the source keeps running, so capture does not pause the source.
Capture accepts a `running`, `stopped`, or `sleeping` instance of a workspace
template, a one-shot sandbox before its deadline included. Agent37 refuses an
instance in cold storage. The template name is the configured prefix plus a
digest of the deployment, the source, and the correlation name. Its
`description` holds the source and the correlation, and the provider
reference is `<name>@1`.

A snapshot under a used name publishes the next revision, and the call has no
idempotency key. So these rules apply:

- Creation reads the name first. When a template has that name, creation
  sends nothing and returns delivery-ambiguous, so the caller uses recovery.
  Otherwise, creation dispatches once.
- Inventory and recovery read the template by its name and never resend.
  Inventory lists it only when its description matches. Recovery adopts it
  only when its description matches and revision 1 is its only revision. It
  fails closed on another template with that name.
- `saving` stays in progress, and only `ready` is complete. `failed` returns
  the failed capture with its identity, so that cleanup can delete it.
- Inspection returns the exact requested name and checks the description.
- Deletion sends `DELETE /v1/templates/{name}` and treats `404` as done.
  Deleting the source keeps the snapshot.

A restore creates from `<name>@1` with the profile values. Agent37 takes
`type` and `region` from the snapshot, answers `400` to other values, and
lets the disk only grow. So a profile restores only snapshots of its own type
and region. A snapshot keeps no `env`, name, or metadata, so the restore
sends them again. A create from a snapshot that is still `saving` can answer
`409 try_again`, which stays delivery-ambiguous.

A snapshot bills $0.09 per GB-month on what the source disk held, until its
template is deleted. Snapshot templates share the template names of the
workspace and stay private. A fork is not a snapshot, because it copies the
name and metadata of its source, which would confuse list recovery. Agent37
said that most customers create from templates and that a fork copies the
whole machine. A backup is not a snapshot either, because it belongs to its
instance. See
[snapshot](https://www.agent37.com/docs/agents-api/instances/snapshot.md).

## Image Preparation, Terminals, And Screens

Image sources are running `IdleAutoPause` sandboxes, as on Boat. The scrub
runs every shared scrub step and stops the configured image processes with
bounded escalation. It also stops workload processes, because capture does
not pause the source. A snapshot keeps no `env`, so the token overrides need
no scrub step. Agent37 reports no creator logins, so the adapter has no check
like Boat's `holdsCreatorLogins`.

Terminals use the trusted terminal supervisor, started through exec. The
shell runs as the workload with a fresh environment that holds no Agent37
token and no `SUDO_*` name. Input of up to 4 MiB is staged in exec chunks,
because the trusted input helper reads staged bytes. So one input needs
several execs. Input that the helper never delivers stays in private staging
until the instance is deleted, and a snapshot can contain it. The identity
record holds the boot ID, so a terminal from before a fresh boot reports
`Exited`. The adapter does not use SSH or the port 7681 shell, because
neither gives a trusted transcript or acknowledgment.

Screens use the E2B design. The profile names a screen-capable deployment
template with the helper at the configured path, and the helper runs as the
workload. Consumers reach the screen through port ingress. A resize accepts
only the three proven outcomes of the
[E2B contract](e2b-adapter.md#files-processes-terminals-and-screens). The
adapter does not use the `agent37-ubuntu` desktop, because the docs do not say
which account runs it or whether its X server checks authentication. The
[image](sandbox-image-contract.md) and
[terminal and screen](sandbox-terminal-screen-contract.md) contracts apply in
full.

## Port Ingress

Port ingress mints an embed link with `POST /v1/instances/{id}/signed-url` and
`embed: true`. The token is part of the host name, so the upstream has no
header or cookie credential.

- Port 0, 22022, and 7681 fail with `InvalidPort` before any request. Port
  22022 is Agent37's SSH port, and system templates serve a shell on 7681.
- Before it mints a link, the adapter runs the listener guard. A listener on
  the requested port must belong to the workload, and a foreign one fails
  with `InvalidPort`. A port with no listener passes.
- The adapter builds the upstream host from the configured routing domain,
  the instance ID, the requested port, and the token. The token is the one
  host part that the returned URL supplies, and it must be exactly 40
  lowercase hexadecimal characters.
- The link lifetime comes from configuration. A one-shot link expires by the
  deadline. When less than Agent37's minimum of 60 seconds remains, port
  ingress fails with `BackendUnavailable` before the request.
- The upstream URL stays out of `Debug`, errors, and diagnostics.

This differs from the rule of the
[transport contract](sandbox-transport-safety.md#credentials-and-routes) that
a returned URL never chooses a host part. Agent37 mints the token, so no
configured value can hold it, and the adapter accepts only its exact shape.

A link cannot be revoked before it expires. The host name is the credential.
It appears in DNS queries, in TLS SNI, and in the `Host` header that the app
sees. An opened link wakes a sleeping instance. One-shot ingress works,
because a link changes neither the instance nor its deadline. E2B and Boat
refuse it. One rejected alternative is the `X-Agent37-Key` header, which is
the workspace key. Another is a default link, because the shared credential
cannot carry its query token and Agent37 does not document its cookie name.
See
[embed links](https://www.agent37.com/docs/agents-api/urls.md#embed-a-preview-in-your-own-app).

## Destruction And Data Retention

Destruction sends `DELETE /v1/instances/{id}`. A `200` or a `404` completes
it, and every other answer is an error. Agent37 keeps data after that:

- It backs up the data disk of each instance every night. A copy of a deleted
  instance's data stays in backup storage for seven days. Agent37 support can
  turn off backups for the account, and no API reports that setting.
- It keeps the result of each named exec, file chunks included, for five
  minutes after the command ends.
- A snapshot stays until its template is deleted.

When the workspace balance goes negative, Agent37 force-sleeps every
instance. The next wake boots fresh, and Agent37 deletes an instance that
stays suspended for 30 days. See
[backups](https://www.agent37.com/docs/agents-api/instance-backups.md) and
[suspension](https://www.agent37.com/docs/agents-api/billing.md#past-due-and-suspension).

## Conformance And Live Tests

Default tests and smoke checks make no Agent37 call. The adapter runs the
complete [conformance harness](sandbox-conformance.md) and its independent
probes on a local TLS fake server with the production clients. The
`live-agent37` feature compiles the live tests, and each one is also ignored.
Live tests read `AGENT37_API_KEY`, follow no redirect, clean up what they
create, and can cost money.

## Differences From E2B And Boat

| Area | Agent37 adapter | E2B and Boat |
| --- | --- | --- |
| Create | No idempotency key. Recovery scans the whole instance list. Create answers once the instance runs. | Boat sends `Idempotency-Key` and can answer while `Creating`. E2B recovery queries by metadata. |
| Sizes | At most 4 vCPU, or 8 on `vm` and `performance`. Exact shapes, because Agent37 cuts extra vCPU without an error. | Boat rounds up to a published size of up to 16 vCPU. E2B refuses explicit sizes. |
| Type and region | Each profile sets both. `default` runs only in `us`, and `vm` costs 2.5 times the compute. | Profiles set neither. |
| API key | One workspace key, root on every instance, with no scopes. Each workspace SSH key logs in as root everywhere. | Boat keys have scopes. |
| Template | Deployment-owned, with a non-root default user, no `sudo` for any non-root account, Python 3.10 or later, and no platform service. Trusted helpers run through root exec. | Boat's controller reaches root through passwordless `sudo`. E2B uses configured templates. |
| Managed credentials | Every instance holds an Agent37 token. The create overrides it and keeps the budget at 0. | Boat keeps `ASCII_TOKEN` in the controller environment. |
| Platform services | An SSH server on port 22022 in every image, and a shell on port 7681 in system templates. A listener guard refuses foreign listeners and sockets. | Boat's desktop runs as the controller, and the adapter does not use it. |
| One-shot lifetime | At most 86,400 seconds. The adapter enforces the deadline. Agent37 deletes an abandoned instance hours after the deadline. | E2B allows 3,600 seconds and Boat 30 days. Each provider ends the sandbox at its deadline. |
| Pause | A sleep that usually keeps memory. A wake can boot fresh. A URL request, a link, or an exec wakes the instance. Every exec counts as activity, and a background command does not. | E2B disables automatic resume. Boat refuses runtime calls on a stopped sandbox. |
| Exec | No stdin, PTY, or streaming. Middle-cut 512 KB streams, a 1 MB body, a 900-second wait, 48 commands at a time, and a resend window that ends five minutes after the run. | E2B streams through Connect, and Boat through detached attach. |
| Files | Upload commands of at most 96 KiB and download chunks of at most 256 KiB. | Boat moves native chunks of up to 4 MiB. E2B uses envd. |
| Port ingress | An embed link that expires and cannot be revoked, with no credential field. Its token shows in DNS, TLS SNI, and `Host`. It works on a one-shot sandbox. | E2B returns a traffic-token header, and Boat a `_port_auth` cookie. Both refuse one-shot ingress. |
| Snapshots | One workspace template for each snapshot, billed for storage until deleted. Capture does not pause the source and accepts a one-shot sandbox. A restore keeps the type and region of its source. | E2B pauses the source for capture. Boat captures only sources with snapshots on. |
| Image sources | No creator-login check. | Boat refuses a source that holds creator logins. |
| Account capacity | A gap, because Agent37 publishes monthly rates. | Boat reports exact hourly prices. E2B offers no capacity. |
| Egress | `Open` only. Agent37's `network` field stays unused. | E2B supports IP and CIDR allowlists. Boat supports `Open` only. |
| Data retention | Deleted instance data stays in backups for seven days. Named exec results, file chunks included, stay for five minutes. A negative balance force-sleeps every instance. | Boat runs with monitoring off. |

## Assumptions That Need A Live Run

The docs support each assumption or are silent on it. Only a live run can
settle it. The bootstrap self-checks refuse work when the third or the fourth
assumption fails.

1. `GET /v1/instances` returns every instance of the workspace in one answer.
2. `metadata` keeps the adapter's string values and echoes them exactly.
3. The `env` override replaces the managed token and its two older names in
   the first process and in every exec process.
4. Under gVisor, root exec can create the workload account, and the helpers
   can use `setgroups`, `setuid`, no-new-privileges, and PID file
   descriptors. The listener guard can map each socket to its owner.
5. Exec accepts a `command` of 96 KiB, and 512 KB is at least 512,000 bytes.
6. A `vm` instance reads `type: "vm"`. The instance object page lists only
   `default` and `performance`.
7. A `vm` instance runs no listener of its own other than the root-owned SSH
   server. Otherwise the listener guard refuses all work on `vm` profiles.
8. An embed link host has the form `{id}-{port}-{40 hex}`, is bound to its
   port, and needs no other credential.
9. A template `description` comes back exactly, a failed snapshot reads
   `failed`, and a new name starts at revision 1.
10. `mount_path` at `/workspace` works on a deployment template, and a
    restore accepts and keeps it.
11. After the one-shot deadline, a request that the edge refuses, or that
    reaches no listener, does not count as activity.
12. An ended `background: true` command does not stay a zombie process.
13. Agent37 keeps no exec command text or output other than the five-minute
    result of a named exec.
