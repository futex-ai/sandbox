# Agent37 Adapter Contract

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

The runtime capabilities run through Agent37 exec and trusted helpers.
Rejected alternatives: an adapter for the control plane only, which leaves
out the capabilities that exec can support, and plain exec without trusted
helpers, which cannot meet the process and file contracts. For account
capacity, a rounded hourly price is rejected, because it invents a price. A
price table of the deployment is rejected too, because it still cannot hold
the exact rate.

## Authentication And Transport

The control plane is `https://api.agent37.com/v1`, with the key in
`Authorization: Bearer`. Exec runs on `https://sandbox.agent37.app`, with the
raw key in `X-Agent37-Key`. Each configured origin is an exact HTTPS origin
with no path, query, or fragment. Credentialed requests never follow
redirects. The adapter adds the key only after it checks the host and every
route identifier. See
[two planes, one key](https://www.agent37.com/docs/agents-api/concepts.md#two-planes-one-key).

An instance ID must have exactly 10 characters, each a lowercase letter or a
digit. The create timeout defaults to 900 seconds, and configuration accepts
1 to 1,800 seconds. A sleep or a start times out after 120 seconds, and any
other control request after 60 seconds. The instance list answer can hold at
most 16 MiB, and any other control answer at most 1 MiB.

The adapter calls instance create, list, read, delete, sleep, and start. It
also calls exec, signed URLs, snapshots, and template read and delete. It
never sends an update, restart, resize, restore, stop, or fork.

The control plane answers an error as
`{"error": {"code", "message", "detail"}}`, and the exec host can answer a
flat `{"error": "<code>"}`. The adapter branches on the code. It never copies
`message` or `detail`, because `detail` holds the tail of the container
console. See
[errors](https://www.agent37.com/docs/agents-api/errors.md).

Each control and exec answer that the adapter decodes as JSON, error objects
included, must have a JSON object at its top level. So must each JSON reply
of a trusted helper, except the event lines of a process supervisor and the
status of an image command, which the copied helpers define. The adapter
reads no field of such an answer by its position, so any other shape, such
as a JSON array, is a malformed answer. Each operation then applies its own
rule for a malformed answer. Rejected alternative: an object check only for
deletion answers, which leaves the same gap in the error and exec answers.

The adapter takes one API key, with no key kinds and no map from key scope to
capability. Agent37 said that one key covers the whole workspace and that
scoped keys are on its roadmap. It also said that the dashboard can lock a key
to server IP addresses.

The key is root on every instance: "any path the key can reach on the
instance's filesystem is fair game". So the key never leaves the adapter. No
sandbox, consumer result, `Debug` output, or error holds it. Each SSH key of
the workspace also logs in as root on every instance, and the adapter
registers none. See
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
  name can end with an `@<revision>` pin of a positive whole number. A name
  with the reserved `agent37-` prefix also fails, so no profile names a
  system template or another workspace's template.
- The `default` type outside region `us`, because Agent37 runs it only there.
- A shape or a disk that the type does not offer, as [Sizes](#sizes) says.
- A `mount_path` that is not absolute, or that has an empty, `.`, or `..`
  part. So `/` fails too.
- A `mount_path` that is `/tmp` or `/var/tmp`, or a direct child of either.
  The image scrub removes each workload-owned entry at the top of those
  directories, so it would delete the workspace. Rejected alternative: a
  scrub that skips the workspace, which needs an Agent37 copy of the shared
  cleanup loop.

The neutral defaults are type `default`, region `us`, and `mount_path`
`/workspace`. So caller data lives on the billed disk, not on the shared
10 GB operating-system layer. Agent37 gives a fresh data disk to the default
user, the controller. The root preflight takes the mount root back to root,
and a later root bootstrap step makes the workload account own it. The
change touches only the mount root. A live run on 21 December 2026 showed the
controller as the owner of a fresh `/workspace` on `default`.

`default` is a gVisor container with its own user-space kernel, so caller
code does not reach the host kernel. `vm` is a KVM machine at 2.5 times the
compute rate. A profile that needs a kernel feature that gVisor lacks uses
`vm`. `performance` is a `vm` with dedicated cores at 4 times the rate. On
every type, caller code can use only rootless Docker, because bootstrap
refuses a workload account in the `docker` group.

A screen profile can use any type. A live check on 15 December 2026 ran a
screen stack on `default`, as a non-root account, from `agent37-base`:

- Xvfb started with the `MIT-SHM` and `RANDR` extensions, and a root window
  capture worked.
- x11vnc served the display on a loopback port, answered `RFB 003.008`, and
  stayed up across two connections.
- Xtigervnc changed its screen size with `xrandr --fb` to a larger and a
  smaller size. Xvfb keeps the size that it started with, so a helper that
  reports dynamic resize needs an X server such as Xtigervnc.

`default` shares CPU with other instances, so Agent37 recommends `vm` for long
or CPU-heavy desktop sessions. The live screen test, with a deployment screen
helper, has not run on any type yet.

The template belongs to the deployment and meets these requirements:

- Its default user is the configured controller account, which is not root.
- No non-root account, the controller included, can use `sudo`.
- It has `/bin/sh`, `/usr/bin/python3` 3.10 or later, `/usr/sbin/useradd`,
  and `/usr/bin/sudo` with the standard rule that lets root run any command.
  Each copied helper command starts with `sudo -n env -i`, which works when
  root runs it.
- It has the GNU coreutils `/usr/bin/env`, `/usr/bin/du`, and
  `/usr/bin/timeout`. Image preparation measures with `du` and bounds each
  maintenance step with `timeout`.
- It has `/bin/bash`, which the workload account can start, for terminal
  shells. It has `/usr/bin/pkill` and `/usr/bin/pgrep` for restored terminal
  cleanup. Each of these is a root-owned executable that no group and no
  other account can write.
- Its first process runs for the life of the instance, as Agent37 requires
  for an image that serves no port.
- No process of the template listens on a TCP or UDP port or holds a
  listening or datagram Unix socket, also a socket that the workload cannot
  reach. The platform processes are the only exceptions: the root SSH server
  on TCP port 22022, and the root `/.agent37/bin/agent37-init` on the
  abstract Unix socket `@agent37-init`.
- A screen template also has the screen helper at the configured path.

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
- The controller or the workload can use `sudo`. The workload also fails
  when it shares its user ID or its group with root, the controller, or
  another account. It fails when it has a supplementary or privileged group.
- The `mount_path` is not a mount point, or it overlaps the controller home
  or the trusted state. It also fails when an account other than root and
  the workload owns it. A directory above it that another account owns, or
  in which another account can rename entries, fails too.
- The root listener guard finds a foreign socket: a TCP or UDP listener, or
  a listening or datagram Unix socket, abstract or pathname, that a process
  of another account holds. It refuses such a socket also when the workload
  cannot reach it. It has three exceptions. One is the root SSH server on TCP
  port 22022, from `/usr/sbin/sshd`, `/usr/bin/sshd` or
  `/.agent37/bin/sshd`. One is the abstract Unix socket `@agent37-init`
  when every holder is a root `/.agent37/bin/agent37-init`. Agent37 serves
  exec on it. A live run on 21 December 2026 showed that the workload can
  connect to it, and that `agent37-init run` from the workload runs the
  command as the workload, not as root. The last is an adapter terminal
  socket: every holder is root,
  the bind path names a descriptor of the holder, that descriptor of each
  holder is the private terminal directory of the trusted state, and that
  directory holds the socket as a root socket with one link.
- A self-check fails. The self-checks cover the system calls that the helpers
  need under gVisor, the `/proc` permissions, and the socket owner map. They
  also check the managed-token override in the exec environments of the
  controller and of root, and in the first process. The socket owner map
  fails when a socket table is ambiguous, and when a socket opens or changes
  during the check. It also fails when a socket that is still there at the
  end of the check has no holder. A socket that closes during the check does
  not count.

A refusal returns an internal error with a typed cause: the default account,
the account privileges, a listener, or a self-check. After the one-shot
deadline, a bootstrap returns
`SandboxStateConflict { state: Destroying }` instead. The guard runs at each
bootstrap and before each embed link mint. Before the workload account
exists, it treats every socket as foreign, and a socket that closes during
the check also fails the self-check. Each bootstrap creates or validates the
account before its checks, so this stricter rule applies only at a mint. A
service that starts between two checks can serve workload processes that
already run, with the rights of its account. Every later check refuses work.
This residual risk stays.

Rejected alternative: accept a foreign pathname socket that the workload
cannot reach. A path is only one name of a socket, so a renamed socket, a
bind mount, or a bind through `/proc/self/fd` can hide a reachable socket. A
second check of the resolved path closes only some of these forms, and a
forged row of the socket table defeats a proof of privacy from the socket
file and its directory. Another rejected alternative is a refusal of every
table change also when the workload account exists, which refuses work when
a listener closes during the check.

The docs say that the entrypoint is PID 1 and that no init system runs. This
is true on `default`. A live run on 21 December 2026 showed that a `vm`
instance runs the root Agent37 init `/.agent37/bin/agent37-vm-guest` as PID 1,
with no token values in its environment. The entrypoint is its oldest child
outside `/.agent37/`, and it holds the instance environment. So the token check
of the first process reads PID 1 on every type except `vm`, and on `vm` it
reads that child. It fails when a `vm` instance has no such child.
Agent37 said that systemd runs today on a `vm` instance with the entrypoint
`unshare --pid --fork --mount-proc /lib/systemd/systemd`. Agent37 also said
that until native boot ships, `systemctl` runs over exec with the prefix
`nsenter -t $(pgrep -o -x systemd) -p -m systemctl ...`. The adapter needs no
init system. A template that runs systemd fails the listener guard, because
systemd holds Unix sockets as root.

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
and Agent37 refuses paid managed calls.

Trusted helpers and caller processes inherit no environment. The instance
still holds platform values, so the adapter must not describe a sandbox as
free of credentials. See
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
`env` values and the lifetime settings of [Lifetimes](#lifetimes). The body
holds no `budget`, `network`, or `public_ports`, and no `name` with caller
data. Create has no idempotency key.

The create `metadata` holds the deployment, profile, owner, consumer,
lifetime, size, network policy, snapshot selection, operation, sandbox, and
correlation values under the configured prefix. It also holds a version 1
digest of the create settings, so that a later read finds drift without the
current profile. Agent37 answers `201` once the instance is `running`. The
create timeout covers a `vm` boot, so that fewer creates become ambiguous.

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

After a `201`, the instance must be `running`. It must have a usable ID and
the requested template, `type`, `region`, `mount_path`, resources, lifetime
settings, and metadata. Its `network` must read `allow-all`, and it must have
no public port. A mismatch is delivery-ambiguous, never success.

Recovery never sends a create, and it reads no profile. It validates the
original request as create does, except that it checks only the form of the
profile name and checks a size against the published shapes. The instance
list has no filter and no documented paging, so recovery reads all of it.
Each instance whose operation, correlation, or sandbox value matches the
request is a candidate. Recovery adopts one candidate only when its metadata
holds exactly the request values and one version 1 settings digest. A later
change of the idle timeout or of a profile changes no request value. So
recovery still finds the original instance, also after the deployment
removes its profile. Zero candidates stay in progress. Several candidates or
a conflicting identity fail closed. Rejected alternatives: a recovery that
reads the current profile, which fails after a deployment change or a
profile removal, and resolved settings passed back through the shared
request, which changes the shared interface.

A fork copies the metadata of its source. Recovery fails closed while the
source and a fork both match. When the source is gone, a fork can be the only
match, and recovery adopts it. So an operator who forks an adapter instance
must give the fork metadata with no key under the configured metadata prefix.
A fork that keeps the deployment key also shows in managed inventory.

When the live settings of the one match differ from its settings digest,
recovery adopts it as `Failed`, so that the caller destroys it. A different
network policy returns `SandboxNetworkPolicyMismatch` instead. A
`502 provisioning_failed` create can leave a `failed` instance, which
recovery adopts as `Failed`. An invalid row, a repeated instance ID, or a
list above 16 MiB is retryable `BackendUnavailable`, never zero matches.

Managed inventory lists the instances that have the requested deployment in
their metadata. It returns the recognized sandbox ID, operation ID, consumer,
and lifetime, and it leaves each missing or malformed value unknown. The
owner and correlation values serve recovery only, because the shared
inventory has no field for them. Inspection maps the Agent37 status as
follows:

- `running` is `Ready`. `provisioning`, `starting`, `restarting`, and
  `updating` are `Creating`.
- For `IdleAutoPause`, `sleeping`, `waking`, `stopping`, and `stopped` are
  `Paused`. [Lifetimes](#lifetimes) gives the one-shot states.
- `failed` is `Failed`, `deleting` is `Destroying`, and `deleted` is
  `Destroyed`. An instance whose live settings differ from its settings
  digest is `Failed`.
- A `404` returns `NotFound`, because Agent37 gives the same answer for a
  deleted, an unknown, and a foreign instance.

## Lifetimes

An `IdleAutoPause` create sends `auto_sleep: true`, the configured idle
timeout, and `auto_delete_seconds: null`. Agent37 counts only exec calls and
data on the instance URLs as activity. A `background: true` command and an
API read do not count. So background work does not keep a sandbox awake. A
sleep freezes it, and a wake that boots fresh ends it. Each successful resume
of an `IdleAutoPause` instance restarts the idle timer, as
[Pause, Resume, And Wakes](#pause-resume-and-wakes) says. So a consumer keeps
a sandbox awake with a resume before each idle timeout ends, as on E2B, whose
resume sets a new timeout.

`OneShot` accepts at most 86,400 seconds, Agent37's largest idle timeout. A
longer lifetime fails before dispatch with `InvalidSeconds`. The deadline is
the instance's `created` time plus the lifetime in its metadata, so a slow
`vm` create uses part of a short lifetime. A one-shot create sends
`auto_sleep: true`, `idle_timeout_seconds` equal to the larger of 300 and the
lifetime, and `auto_delete_seconds: 3600`. So the instance cannot sleep for
idleness before its deadline.

Agent37 never deletes a running instance, so the adapter builds the deadline
from these parts:

- Each trusted bootstrap of a one-shot sandbox starts a root watchdog when
  none runs. The watchdog ends every workload process at the deadline, and
  it keeps ending them after the deadline.
- A runtime call reads the instance first, and a snapshot capture reads the
  template name and then the source. After the deadline, the adapter sends
  no exec, link request, or capture request after those reads. It returns
  `SandboxStateConflict { state: Destroying }`, and a failed read returns its
  own error. Inspection and inventory report `Destroying`.
- API reads do not count as activity, so nothing that the adapter sends
  after the deadline keeps the instance awake. Every embed link of the
  sandbox expires by the deadline, because an open link could keep an
  abandoned instance awake.
- Agent37 then sleeps the abandoned instance within one idle timeout of its
  last activity, and it deletes the instance one to two hours later.

This differs from the shared contract, in which the provider deadline ends the
sandbox. After the deadline, an abandoned instance can bill compute for up to
its idle timeout. That timeout is the larger of 300 seconds and one more
lifetime. The instance bills its disk until the deletion. So consumers must
destroy completed work explicitly.

One rejected alternative is to refuse `OneShot`, which also blocks the shared
resumable probe. Another is a deadline without the provider net, which bills
an abandoned sandbox without limit.

Before its deadline, a one-shot sandbox that Agent37 reports as `sleeping`,
`waking`, `stopping`, or `stopped` is `Failed`. The adapter sends no sleep
or start to a one-shot sandbox, and its calls must not wake it, as
[Pause, Resume, And Wakes](#pause-resume-and-wakes) says. No access moves
the deadline, because the adapter derives it from `created`. See
[auto-sleep](https://www.agent37.com/docs/agents-api/instance-auto-sleep.md)
and [auto-delete](https://www.agent37.com/docs/agents-api/instance-auto-delete.md).

## Pause, Resume, And Wakes

The adapter sleeps or wakes only an instance whose metadata proves the
`IdleAutoPause` lifetime. Pause and resume read the instance first, and they
follow one rule:

- Pause sends `POST /v1/instances/{id}/sleep` to a `running` instance. It
  succeeds on `sleeping` or `stopped`, also when its own sleep put the
  instance there. It waits through `waking` and `stopping`.
- Resume sends `POST /v1/instances/{id}/start` to a `sleeping` or `stopped`
  instance, and it succeeds on `running`. It waits through `waking`,
  `stopping`, and the create states.
- Every other state returns `SandboxStateConflict`.
- Pause refuses a one-shot sandbox, or a lifetime that the adapter cannot
  read, with `BackendUnavailable` before any mutation, as on Boat.
- After a resume of an `IdleAutoPause` instance settles on `running`, also
  when the first read already showed `running`, the adapter reads the
  instance again and sends one exec of `true` as the default user. The exec
  is the activity that restarts the idle timer, because a start or a read
  does not count. The read must show `running`, so this exec never wakes the
  instance. The step has a budget of 60 seconds. A failed read, a refused
  exec, or an exec that does not exit 0 with empty output returns its error
  or `BackendUnavailable`. The caller can resume again.
- Resume only reads a one-shot sandbox. A running one succeeds, and any other
  state is a conflict. Resume and runtime calls refuse a lifetime that the
  adapter cannot read with `SandboxStateConflict { state: Failed }`.
- A lost answer, a `400`, or a `409 try_again` leads to a new read. The
  adapter sends the mutation again only when that read shows the source
  state, and never after Agent37 accepted it.
- Each sleep or start request times out after 120 seconds. Pause and resume
  read every 2 seconds and return `BackendUnavailable` after 300 seconds. A
  sleep or start sent before then can still take effect.

A `502 memory_not_saved` answer confirms a pause. The instance then sleeps
without its memory, and the shared contract promises no memory. The adapter
never stops an instance, because a stop always loses memory and a sleep
usually keeps it.

Resume maps `402 insufficient_balance` to a billing refusal. It maps
`409 instance_limit_reached` and `409 capacity_unavailable` to temporary
refusals with the supplied `Retry-After` timing. A wake that rebuilds the
instance boots it fresh, with its files but without its processes. See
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
  read-only execution targets a live sandbox.
- Image preparation and a screen resize with a caller deadline need a
  `running` instance. They refuse a sleeping or waking instance with
  `SandboxStateConflict { state: Paused }`, and they never wait for a wake.
- On a `stopping`, `stopped`, or `failed` instance, the call fails with
  `SandboxStateConflict` before any exec.

A sleep can still start after the read, before any exec of the call. That
exec then wakes the instance, because Agent37 has no exec that refuses a
sleeping instance. Some calls must not wake the instance: a read-only exec,
image preparation, a screen resize with a caller deadline, and every call on
a one-shot sandbox. Such a call stops on an exec answer that shows that the
instance is not running: `503 wake_failed`, `503 wake_timeout`, or
`400 invalid_request`. It does not send that exec again, and these rules
apply:

- The call reads the instance once, within the time that the exec had left.
  A read does not wake the instance.
- The read maps the status, the lifetime, the one-shot deadline, and the
  settings digest as the first read of the call does. A `deleted` instance
  and a `404` return `NotFound`. A `running` instance returns
  `BackendUnavailable`, because the answer then proves no state. Every other
  state returns `SandboxStateConflict` with that state, for example `Paused`
  for a sleeping `IdleAutoPause` instance and `Destroying` for a `deleting`
  instance. A failed read returns its own error.
- When an earlier send of the exec may have run, the exec stays uncertain,
  as after a lost answer, whatever the read shows.
- After such an answer, each later exec of the call, cleanup included, goes
  out only after a new read shows `running`. Otherwise the call sends no
  more execs.

Rejected alternatives: a state guessed from the lifetime, which the answer
cannot prove, and a stop of every later exec of the call, which leaves
staging behind also when the instance runs again.

## Processes And Files

Agent37 exec runs one `sh -c` string as the default user or as root. It has
no stdin, PTY, or streaming. It cuts the middle of a `stdout` or `stderr`
above 512 KB and sets `truncated`. It caps the body at 1 MB, waits at most
900 seconds, and runs at most 48 commands at a time on one instance.

Exit codes 125 to 127 can come from the container runtime. Agent37 keeps a
`name` while its command runs and for five minutes after the command ends.
In that window, a resend with the same name returns the first run. See
[exec](https://www.agent37.com/docs/agents-api/exec.md).

The adapter meets the [process contract](sandbox-process-contract.md) and the
[file contract](sandbox-file-safety.md) within these limits:

- A detached trusted supervisor, started with `background: true`, runs each
  process. It writes bounded framed output to root-owned storage. Collected,
  streaming, and read-only runs read that output through long-poll execs, and
  each long poll ends well within the 900-second wait.
- The workload process enters the caller's working directory only after it
  drops root. A directory that the workload cannot enter ends the run with
  exit code 126. A run without a working directory starts in `mount_path`.
- The `stdout` and `stderr` of each answer stay below 512,000 bytes after
  base64 and framing. An answer with `truncated: true` fails closed.
- Each `command` string is at most 96 KiB, encoded input included, because
  Linux caps one argument at 128 KiB.
- One backend value runs at most 12 exec requests and 8 detached
  supervisors at once on one instance, fewer than Agent37's 48 commands.
- When the workload of a run may have started and the adapter cannot
  confirm the end of the run, the supervisor removes its own staging after
  its deadline. The same applies when the wake rule of
  [Pause, Resume, And Wakes](#pause-resume-and-wakes) blocks the cleanup of
  a supervisor that started or may have started. In both cases, the run
  keeps its place among the 8 detached supervisors until 3 seconds after the
  process deadline.
- Every exec has a unique `name`. A resend after an uncertain answer repeats
  the same name and body, and only within five minutes of the first send.
  That time is always inside Agent37's window. After it, the adapter settles
  the step through its trusted state, never through a resend. It settles an
  uncertain launch through the trusted output of the run.
- The adapter retries `503 try_again` within the call budget, because the
  command never started. A call that may wake the instance also retries
  `503 wake_failed` and `503 wake_timeout`, for the same reason. After a
  `400 invalid_request`, such a call reads the instance and resends only
  after it sees a wake. Otherwise it returns the state of that read, which
  the adapter maps as for a call that must not wake the instance. Such a
  call stops on these answers, as
  [Pause, Resume, And Wakes](#pause-resume-and-wakes) says.
- When the read after `503 wake_failed`, `503 wake_timeout`, or
  `400 invalid_request` stops an open process stream, the stream ends with
  `TransportFailure`. A `deleting` or `deleted` instance gives the same
  outcome.
- An exec answer `402 instance_suspended` returns a billing refusal. The
  write step of a file write and the input action of a terminal input return
  it only when no earlier send of that step may have run.
- Completion needs the trusted framing and a normal supervisor exit. An exec
  exit code alone never proves completion.
- Caller argv, working directory, and environment travel in a staged
  manifest in private staging, never in shell syntax. A read-only exec uses
  the same private staging, and the adapter removes it after the run. When
  the wake rule blocks the cleanup of a run whose supervisor never started,
  the staging of the run stays. A later snapshot can then contain it.
- Exec command text carries caller data in base64: the staged manifest of
  each process and the chunks of each file write. Unless `/proc` hides the
  processes of other accounts, any process in the instance can read that
  text while the upload runs. Terminal input travels masked instead, as
  [the terminal rules](#image-preparation-terminals-and-screens) say.
- Exec command text stays out of `Debug`, errors, and diagnostics.

Uploads travel in exec commands into private staging. Each whole upload
command, wrapper and base64 included, stays within 96 KiB. Downloads read
slices of at most 256 KiB, so each base64 answer stays below the output cap.
A read returns the requested byte range of one regular file, and a write
replaces one file. Both accept at most the shared bound of 256 MiB.

The trusted atomic writer and its reconciler replace the file after they
verify the caller's SHA-256 digest. A file read and a terminal output read
accept only a trusted export header that is a JSON object. They return the
selected bytes only when their length and SHA-256 digest match that export.
Each trusted file step returns a receipt that names its attempt and its
step, from a helper that exited normally. A step without that receipt is
unconfirmed.

A write that the writer rejects returns its typed file error. When no send
of the write step may have run, the write returns the error of that step,
such as the billing refusal. A write that may have run goes to the trusted
reconciler, never to a second write:

- A proven commit returns success.
- A proven revocation returns `BackendUnavailable`, and a trusted fence keeps
  a late write out.
- Any other result returns `FileWriteUnconfirmed`, and the adapter keeps the
  trusted state of the attempt.

The transfer of one file call has a deadline of 30 minutes, and each trusted
file step gets at most 120 seconds. Reconciliation and the staging cleanup
each get a separate budget of 25 seconds. So a read can end up to 25 seconds,
and a write up to 50 seconds, after the transfer deadline. The adapter
does not use the `/v1/files` API, because only agent templates serve it and
it reaches every path that the key reaches. It does not use SSH, `scp`, or
SFTP, because they need a workspace SSH key, which is root on every instance.

## Saved Snapshots

A saved snapshot is a workspace template. The snapshot call saves the whole
disk while the source keeps running, so capture does not pause the source.
Agent37 accepts a `running`, `stopped`, or `sleeping` instance of a workspace
template, and it refuses an instance in cold storage.

The template name is the configured prefix plus 32 hexadecimal characters of
a SHA-256 digest. The digest covers the backend ID, the source, and the
correlation name. The backend ID stands for the deployment, because snapshot
requests carry no deployment ID. The `description` is exactly
`operation=<operation ID> source=<instance ID> correlation=<correlation name>`,
and the provider reference is `<name>@1`. The operation ID is the operation of
the capture request, in lowercase hyphenated UUID form. A correlation name has
1 to 256 bytes, with no control character and no whitespace at either end.

The operation ID in the description is the proof of creation that the
[snapshot contract](sandbox-image-contract.md#snapshot-identity-and-sources)
requires, because the capture request takes only a name and a description.
The operation comes first, because the correlation name is free text that can
hold spaces. Rejected alternative: a name derived from the operation, which
would need a template list to find a snapshot by its source and correlation.
A description without a leading operation ID proves no capture: no operation
reads it as a match.

A snapshot under a used name publishes the next revision, and the call has no
idempotency key. So these rules apply:

- Creation sends nothing and returns `SnapshotReconciliationRequired` when the
  caller's inventory is not empty.
- Creation then reads the name. When a template has that name, creation sends
  nothing more and returns delivery-ambiguous, so the caller uses recovery.
- Creation then reads the source. It refuses a browser source with
  `RuntimeConsumerRequired`. It accepts a `running`, `stopped`, or
  `sleeping` source that maps to `Ready` or `Paused`. It also accepts a
  one-shot source that is `stopped` or `sleeping` before its deadline,
  because Agent37 saves that disk without a wake. It refuses every other
  source with `SandboxStateConflict` and the mapped state. So a source past
  its one-shot deadline gets `Destroying`, and a source whose live settings
  differ from its settings digest gets `Failed`. For an accepted source, it
  dispatches once.
- Only a `201` with the exact name, workspace scope, description, and
  revision 1 is a created snapshot. The description must name the operation
  of the request. A `402 insufficient_balance` in the control-plane error
  object is a typed capture refusal with the `BillingRequired` reason, so the
  caller ends the request without recovery. Any other answer is
  delivery-ambiguous, and the adapter never sends the capture again.
- Inventory and recovery read the template by its name and never resend.
  Inventory lists it only when its description has an operation ID and the
  requested source and correlation, because an inventory request carries no
  operation ID. Recovery adopts it only when its description is exactly the
  description of the request, with the same operation, and revision 1 is its
  only revision. Recovery fails closed on a template with that name from
  another operation, on another template with that name, and when the
  caller's inventory is not empty.
- `saving` stays in progress, and only `ready` is complete. `failed` returns
  the failed capture with its identity, so that cleanup can delete it.
- Inspection checks the reference, the description, and the single revision.
  It accepts any operation ID in the description, because an inspection
  request carries no operation ID. A missing template returns `NotFound`.
- A template read whose answer names another template is retryable
  `BackendUnavailable` in every operation.
- A reference without the configured prefix, the digest, and the `@1` pin
  fails before any request.
- Deletion reads the template first. It sends `DELETE /v1/templates/{name}`
  only when the description has an operation ID, its source and correlation
  derive the same name, and revision 1 is the only revision. Otherwise it
  keeps the template and returns `SnapshotReconciliationRequired`. A missing
  template completes the deletion. The delete answer follows the rules of
  [destruction](#destruction-and-data-retention), with the template `name`
  in place of the instance `id`. Deleting the source keeps the snapshot.

Deletion keeps an unproven template, because a kept template costs only
storage and a deleted revision cannot come back. A revision published between
the read and the delete can still race the delete, because Agent37 has no
delete for one revision.

A restore creates from `<name>@1` with the profile values. Agent37 takes
`type` and `region` from the snapshot, answers `400` to other values, and
lets the disk only grow. The restore still sends the profile `type` and
`region`. So a profile restores only snapshots of its own type and region. A
snapshot of another type or region gets `400`, and no instance starts.
Rejected alternative: omit them, which creates an instance of the snapshot's
type and region that bills until the caller destroys it. A snapshot keeps no
`env`, name, or metadata, so the restore sends them again. A create from a
snapshot that is still `saving` can answer `409 try_again`, which stays
delivery-ambiguous.

A snapshot bills $0.09 per GB-month on what the source disk held, until its
template is deleted. Snapshot templates share the template names of the
workspace and stay private. A fork is not a snapshot, because it copies the
name and metadata of its source, which would confuse list recovery. Agent37
said that most customers create from templates and that a fork copies the
whole machine. A backup is not a snapshot either, because it belongs to its
instance. See
[snapshot](https://www.agent37.com/docs/agents-api/instances/snapshot.md).

## Image Preparation, Terminals, And Screens

Image sources are running `IdleAutoPause` sandboxes, as on Boat. Preparation
requires a platform owner, and it validates every staged file and command
before any request. Each step reads the source first. A one-shot source, a
source past its deadline, and a source that is not `running` fail with
`SandboxStateConflict` before any exec. Preparation must not wake the
source, as [Pause, Resume, And Wakes](#pause-resume-and-wakes) says.

Setup and each verification command run in order as the workload, each
through a non-login `/bin/sh` with 300 seconds. The scrub then runs as root.
It runs every shared scrub step and stops the configured image processes
with bounded escalation. It also stops workload processes, because capture
does not pause the source. It removes only completed adapter staging. Its
drive steps get the two absent paths of restored cleanup, so it unmounts
nothing and removes no drive directory. It still stops every process whose
name starts with, or whose command line contains, `sandbox-drive-`, as the
[image contract](sandbox-image-contract.md#preparation-safety) requires.

The scrub and the size measurement share one budget of 300 seconds. The
measurement counts the root filesystem and, when it is a separate
filesystem, the data disk at `mount_path`. Directly before it counts, it
requires a mount-table entry at exactly `mount_path`. It counts no
filesystem twice. Without that entry or a complete total, it fails with
`ImageSizeUnavailable`. A snapshot keeps no `env`, so the token overrides
need no scrub step. Agent37 reports no creator logins, so the adapter has no
check like Boat's `holdsCreatorLogins`.

Terminals use the trusted terminal supervisor, which a `background: true`
root exec starts. The shell runs as the workload with a fresh environment
that holds no Agent37 token and no `SUDO_*` name. Every terminal needs its
versioned identity record with the boot ID, so the selector-only fallback of
the shared contract does not apply. A terminal from before a fresh boot
reports `Exited`. A terminal supervisor does not count toward the limit of
8 detached supervisors, because a terminal can run without end. The adapter
does not use SSH or the port 7681 shell, because neither gives a trusted
transcript or acknowledgment.

Before a launch, a root check starts `/bin/bash` once as the workload.
Before restored cleanup, the check covers `/usr/bin/pkill` and
`/usr/bin/pgrep`. A failed check refuses the call with an internal error that
names the path. Create returns the existing terminal of its operation without
a second launch. After a launch, create waits at most 10 seconds for the
identity record. Without the record, it returns `BackendUnavailable`.

Input of up to 4 MiB is staged in exec chunks, because the trusted input
helper reads staged bytes. So one input needs several execs. For each input,
a controller exec creates a private key and returns it only in its reply.
Each chunk travels masked with that key. No exec command text holds the
input or a digest of it that the key does not protect.

Only the exact acknowledgment of the input helper is success. When no send
of the input action may have run, a failure keeps its typed result, such as
the billing refusal. A budget that ends after answers that prove that the
command never started returns `BackendUnavailable`. Any other failure after
the adapter sends the input action returns `DeliveryUnknown`. An output read
returns at most 256 KiB, also when the caller asks for more, and it checks
the trusted export as a file read does.

The root helpers of each terminal call run within a time budget. The budget
ends at least 3 seconds before the deadline of the call:

- A terminal call has 30 seconds, and an input gets 1 more second for each
  64 KiB.
- An output read has its wait plus 15 seconds.
- Restored cleanup has 300 seconds.
- Each identity read ends within 10 seconds.
- The deadline of a one-shot sandbox caps every budget.

Every terminal call except restored cleanup waits for the shared terminal
storage lock only within its budget. When the lock wait or the budget ends,
the call returns `BackendUnavailable`. An input helper that its budget stops
returns `DeliveryUnknown` instead.

Restored cleanup stops the tagged terminal supervisors and removes all
terminal state. Its drive steps get two paths below the private state root
that Agent37 never creates. So it unmounts nothing and removes no file
outside terminal storage. It still stops every process whose command line
contains `sandbox-drive-`, as E2B and Boat do.

The input helper removes the input after delivery and after a failure that
it detects. The adapter also runs a best-effort cleanup after each input
call. When the helper never runs and that cleanup fails, the input stays in
private staging until the instance is deleted. A snapshot can then contain
it. After a start error, a launch keeps its files in private staging, because
an uncertain start can still load them. These files hold the working
directory and the terminal identity, and they stay until the instance is
deleted when no supervisor loads them.

Screens use the E2B design. The profile names a screen-capable deployment
template with the helper at the configured path, and the helper runs as the
workload. Consumers reach the screen through port ingress. Ensure runs the
helper's `ensure` action within 300 seconds and then its `capabilities`
action within 15 seconds. Only the version 1 capability object with the
shared viewport bounds turns on dynamic resize, and added fields are ignored.

Each resize stages the trusted resize supervisor as a workload process. Its
outer budget is at most 35 seconds: up to 15 seconds for the helper,
15 seconds for setup, and 5 seconds for the report. A caller deadline that
leaves no helper time fails with `BackendUnavailable` before any request. The
supervisor starts only after the adapter sends a release:

- The adapter sends the release only before a cutoff that leaves the helper
  and report time. The sandbox checks the same cutoff on its own boot clock,
  so a late release never starts the supervisor.
- A resize that provably never sent the release returns
  `BackendUnavailable`, because no helper ran.
- After a release that may have arrived, the resize accepts only the three
  proven outcomes of the
  [E2B contract](e2b-terminals-images-and-screens.md#screens).
- A proven outcome returns without a wait for the staging cleanup. That
  cleanup runs within its own short budget and keeps its place among the
  8 detached supervisors until it ends.
- After the release, the adapter never kills the resize supervisor. The
  supervisor starts the helper in its own session, so only the supervisor's
  own deadline stops a late helper with that session.
- Every other result returns `ScreenViewportResizeUnconfirmed`, and the
  caller keeps its fence.

The adapter does not use the `agent37-ubuntu` desktop, because the docs do
not say which account runs it or whether its X server checks authentication.
The [image](sandbox-image-contract.md) and
[terminal and screen](sandbox-terminal-screen-contract.md) contracts apply in
full.

## Port Ingress

Port ingress mints an embed link with `POST /v1/instances/{id}/signed-url` and
`embed: true`. The token is part of the host name, so the upstream has no
header or cookie credential.

- Port 0, 22022, and 7681 fail with `InvalidPort` before any request. Port
  22022 is Agent37's SSH port, and system templates serve a shell on 7681.
- One budget of 60 seconds covers the instance read, the guard, and the mint.
- Before each mint, one root exec checks the requested port and then runs
  the listener guard. A TCP listener on the requested port must belong to the
  workload, and a foreign one fails with `InvalidPort`. A port with no
  listener passes. A TCP listener on the requested port that opens, changes,
  or closes during that check, or that has no holder, fails the self-check,
  also when the workload account exists.
- An `IdleAutoPause` sandbox gets the configured link lifetime. A one-shot
  sandbox asks for at most the time left before its deadline, less an
  allowance of 5 seconds for the mint delay and for any lag of the adapter
  clock behind Agent37's clock. Agent37 raises a shorter lifetime to
  60 seconds. So when less than 65 seconds remain before the deadline, port
  ingress fails with `BackendUnavailable`. A call that starts with less than
  65 seconds left sends no exec and no mint. A call whose time drops below
  65 seconds during the port check has already sent that exec, and it sends
  no mint. When the deadline passes during the port check, the call sends no
  mint and returns `SandboxStateConflict { state: Destroying }`, as
  [Lifetimes](#lifetimes) says. A one-shot link expires by the deadline, as
  the answer rule below requires.
- The adapter host needs a synchronized clock. When the mint delay and the
  clock lag together pass 5 seconds, a shortened one-shot link expires after
  the deadline, and port ingress fails with `BackendUnavailable`.
- The adapter builds the upstream host from the configured routing domain,
  the instance ID, the requested port, and the token. The token is the one
  host part that the returned URL supplies, and it must be exactly 40
  lowercase hexadecimal characters.
- The mint accepts a `200` or a `201`, because Agent37 does not document
  its success status. A `404` returns `NotFound`. A `401 invalid_api_key` or
  `403 ip_not_allowed` answer returns an internal error with the
  authorization cause. Every other answer fails with `BackendUnavailable`.
- The answer must echo the requested port. The built URL must equal `url` or
  a `domain_urls` entry, and every matching entry must carry the same token.
- A routing domain other than `agent37.app` must be an active custom domain
  of the workspace. Agent37 lists the links on such a domain only in
  `domain_urls`.
- `expires_at` must leave more than 5 seconds at receipt. It must be at most
  the requested lifetime plus 60 seconds after receipt, and at most the
  deadline of a one-shot sandbox. Any other answer fails with
  `BackendUnavailable`.
- The upstream URL stays out of `Debug`, errors, and diagnostics.

This differs from the rule of the
[transport contract](sandbox-transport-safety.md#credentials-and-routes) that
a returned URL never chooses a host part. Agent37 mints the token, so no
configured value can hold it, and the adapter accepts only its exact shape.

A link cannot be revoked before it expires. The host name is the credential.
It appears in DNS queries, in TLS SNI, and in the `Host` header that the app
sees. One-shot ingress works, because a link changes neither the instance nor
its deadline. E2B and Boat refuse it.

One rejected alternative is the `X-Agent37-Key` header, which is the
workspace key. Another is a default link, because the shared credential
cannot carry its query token and Agent37 does not document its cookie name.
A gateway outside the sandbox that holds the key is rejected too, because
each deployment would need to run that service. See
[embed links](https://www.agent37.com/docs/agents-api/urls.md#embed-a-preview-in-your-own-app).

## Destruction And Data Retention

Destruction sends `DELETE /v1/instances/{id}`. A `404` completes it. A `200`
completes it only when its body is a JSON object that names the requested
`id` and holds `deleted: true`. A `401 invalid_api_key` or
`403 ip_not_allowed` answer returns an internal error with the authorization
cause. Every other answer, another `200` body included, is retryable
`BackendUnavailable`. Agent37 keeps data after a deletion:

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
create, and can cost money. A live test without a required setting fails
with a configuration error and never passes silently.

## Differences From E2B And Boat

| Area | Agent37 adapter | E2B and Boat |
| --- | --- | --- |
| Create | No idempotency key. Recovery scans the whole instance list. Create answers once the instance runs. | Boat sends `Idempotency-Key` and can answer while `Creating`. E2B recovery queries by metadata. |
| Sizes | At most 4 vCPU, or 8 on `vm` and `performance`. Exact shapes, because Agent37 cuts extra vCPU without an error. | Boat rounds up to a published size of up to 16 vCPU. E2B refuses explicit sizes. |
| Type and region | Each profile sets both. `default` runs only in `us`, and `vm` costs 2.5 times the compute. | Profiles set neither. |
| API key | One workspace key, root on every instance, with no scopes. Each workspace SSH key logs in as root everywhere. | Boat keys have scopes. |
| Template | Deployment-owned, with a non-root default user, no `sudo` for any non-root account, Python 3.10 or later, and no platform service. Trusted helpers run through root exec. | Boat's controller reaches root through passwordless `sudo`. E2B uses configured templates. |
| Managed credentials | Every instance holds an Agent37 token. The create overrides it and keeps the budget at 0. | Boat keeps `ASCII_TOKEN` in the controller environment. |
| Platform services | An SSH server on port 22022 in every image, and a shell on port 7681 in system templates. A listener guard refuses foreign listeners and sockets at each bootstrap and before each link. | Boat's desktop runs as the controller, and the adapter does not use it. |
| One-shot lifetime | At most 86,400 seconds. The adapter enforces the deadline. Agent37 deletes an abandoned instance hours after the deadline. | E2B allows 3,600 seconds and Boat 30 days. Each provider ends the sandbox at its deadline. |
| Pause | A sleep that usually keeps memory. A wake can boot fresh. A URL request, a link, or an exec wakes the instance. Every exec counts as activity, and a background command does not. | E2B disables automatic resume. Boat refuses runtime calls on a stopped sandbox. |
| Exec | No stdin, PTY, or streaming. Middle-cut 512 KB streams, a 1 MB body, a 900-second wait, and 48 commands at a time. A resend window ends five minutes after the run. | E2B streams through Connect, and Boat through detached attach. |
| Files | Upload commands of at most 96 KiB and download slices of at most 256 KiB. | Boat moves native chunks of up to 4 MiB. E2B uses envd. |
| Port ingress | An embed link that expires and cannot be revoked, with no credential field. Its token shows in DNS, TLS SNI, and `Host`. It works on a one-shot sandbox. | E2B returns a traffic-token header, and Boat a `_port_auth` cookie. Both refuse one-shot ingress. |
| Snapshots | One workspace template for each snapshot, billed for storage until deleted. Capture does not pause the source and accepts a one-shot sandbox. A restore keeps the type and region of its source. | E2B pauses the source for capture. Boat captures only sources with snapshots on. |
| Image sources | No creator-login check. | Boat refuses a source that holds creator logins. |
| Terminals | Input travels masked in exec chunks, with a private key for each input. A read returns at most 256 KiB. Restored cleanup unmounts and removes no drive path. Every terminal needs its identity record. | Boat moves input and transcripts in native file chunks. E2B keeps legacy terminals without a record. Restored cleanup on both unmounts `/drives/me` and removes `/tmp/sandbox-drive`. |
| Screens | A screen-capable deployment template on a profile of any type. After the release, only the resize supervisor stops a late helper. A resize with a caller deadline must not wake the instance, as [the wake rule](#pause-resume-and-wakes) says. | E2B stops the helper's group from the adapter when the budget ends. Boat starts screens from a saved snapshot. |
| Account capacity | A gap, because Agent37 publishes monthly rates. | Boat reports exact hourly prices. E2B offers no capacity. |
| Egress | `Open` only. Agent37's `network` field stays unused. | E2B supports IP and CIDR allowlists. Boat supports `Open` only. |
| Data retention | Deleted instance data stays in backups for seven days. Named exec results, file chunks included, stay for five minutes. A negative balance force-sleeps every instance. | Boat runs with monitoring off. |

## Assumptions That Need A Live Run

The docs support each assumption or are silent on it. Only a live run can
settle it. The bootstrap checks refuse work when the token override, a
helper system call, or the data disk mount fails.

1. `GET /v1/instances` returns every instance of the workspace in one answer.
2. `metadata` keeps the adapter's string values and echoes them exactly.
3. The `env` override replaces the managed token and its two older names in
   the first process and in every exec process.
4. On every instance type, root exec can create the workload account, and
   the helpers can use `setgroups`, `setuid`, no-new-privileges, and PID file
   descriptors. The helpers can read the boot ID and the boot clock, and the
   listener guard can map each socket to its holders. `/proc/net/unix` shows
   each socket in one row, with the bind path of a terminal socket,
   `/proc/self/fd/<N>/<name>`, as the terminal supervisor gave it.
5. Exec accepts a `command` of 96 KiB, and 512 KB is at least 512,000 bytes.
6. A `vm` instance reads `type: "vm"`. The instance object page lists only
   `default` and `performance`.
7. Every instance type runs its SSH server as root from `/usr/sbin/sshd`,
   `/usr/bin/sshd` or `/.agent37/bin/sshd`, and its init as root from
   `/.agent37/bin/agent37-init` on `@agent37-init`. No instance type runs
   another listener or Unix socket of its own, also one that the workload
   cannot reach. Otherwise the listener guard refuses all work on that type.
   A live run on 21 December 2026 confirmed this on `default` only.
8. An embed link host has the form `{id}-{port}-{40 hex}`, is bound to its
   port, and needs no other credential. On each active custom domain,
   `domain_urls` holds the same host label.
9. A template `description` of up to 333 bytes is accepted and comes back
   exactly, a failed snapshot reads `failed`, and a new name starts at
   revision 1. The adapter sends at most 333 bytes: the operation ID, the
   10-character instance ID, a correlation name of up to 256 bytes, and the
   field names.
10. `mount_path` at `/workspace` works on a deployment template, and a
    restore accepts and keeps it. The data disk is a separate mount at
    `mount_path`.
11. After the one-shot deadline, a request that the edge refuses, or that
    reaches no listener, does not count as activity.
12. An ended `background: true` command does not stay a zombie process.
13. Agent37 keeps no exec command text or output other than the five-minute
    result of a named exec.
14. On every instance type, a resend of a named exec within five minutes
    returns the first run.
15. A running `background: true` command does not count toward the 48
    commands that one instance runs at a time. Each open terminal keeps its
    supervisor running as such a command.
16. A `402 insufficient_balance` answer to a snapshot request proves that
    Agent37 created no template. The snapshot page lists the answer for an
    empty wallet, but it does not say that no template exists.
