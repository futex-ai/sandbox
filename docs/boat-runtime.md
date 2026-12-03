# Boat Runtime Contract

These requirements apply to Boat processes, files, port ingress, stop and
resume, terminals, image preparation, and screens. They are part of the
[Boat adapter contract](boat-adapter.md). That page states the configuration,
creation, lifetimes, and secret boundary that these capabilities use.

## Processes And Files

The adapter preserves the shared direct-argv, execution-context, output-bound,
deadline, idle-timeout, process-identity, completion, and cleanup guarantees.
It must preserve stdout and stderr independently. File transfers preserve
regular-file confinement, digest verification, atomic replacement, trusted
fences, and uncertain-write handling.

Boat's exec API accepts shell strings. Its direct streaming start frame does
not supply an operating-system PID. Detached start supplies both `processId`
and `pid`. Detached attach supports byte offsets and reconnection.
The exec request does not document stdin input. The adapter must not promise
stdin support based on that API.
See [command execution](https://docs.boat.dev/api/reference/agent/execute-sandbox-command.md) and
[detached attach](https://docs.boat.dev/api/reference/agent/attach-command.md).

The implemented transport uses only the configured HTTPS origin. Caller argv,
cwd, and environment travel in a private typed manifest. Trusted launchers do
not interpolate that data into a shell command. Binary output travels in
bounded authenticated-identity base64 frames. Public start events identify the
actual workload child. Boat launcher PID and command identity stay separate.
A release handshake keeps short commands available for their first live attach.
A final acknowledgment keeps the supervisor available until completion can be
validated. Completion requires child exit, trusted success, a normal supervisor
exit, Boat's final exit, and transport EOF. Reconnect retains exact offsets and
partial inner frames. Heartbeats and reconnect do not extend idle time.

Native file calls transfer only protected chunks of at most 4 MiB. They never
read or write a caller's final workload path. The public file bound remains
256 MiB. Upload and download acknowledgments must name the requested file after
path normalization. Relative acknowledgment paths resolve against Boat's
documented `/home/user` directory. Repeated separators and `.` parts do not
change file identity. Any `..` part, path outside that home, or different file
must fail acknowledgment validation. Success, encoding, and byte-count checks
still apply.
See [file writes](https://docs.boat.dev/api/reference/agent/write-sandbox-file.md)
and [file reads](https://docs.boat.dev/api/reference/agent/read-sandbox-file.md).

Trusted reads use one no-follow descriptor traversal and preserve the
full original size. Trusted writes verify the full caller-computed digest
before atomic replacement. Uncertain writes retain their trusted fence and
return `FileWriteUnconfirmed` unless exact commit or revocation is proven.
Resolved transient staging is removed with bounded trusted cleanup.

## Port Ingress

Port ingress publishes one sandbox port with `POST /sandboxes/{id}/host`. It
returns a call-local HTTPS upstream with a cookie credential.

- Port 0 and Boat's own ports 22, 6080, 8090, 8911, and 47984 to 48010 fail
  with `InvalidPort` before any provider request. Boat says that apps must not
  use these ports, and `POST /host` publishes them without a refusal. So the
  adapter refuses them instead of accepting every port or only configured ports.
- A one-shot sandbox fails with `BackendUnavailable`, as on E2B, because
  `POST /host` registers a route and one-shot access must not mutate.
- The request never sends `public: true`, because a public URL has no token.
  It sends the configured `localhost` value.
- The upstream host is `<subdomain>-<port>.<routing domain>`. The routing
  domain comes from configuration. The `subdomain` label comes from
  `GET /sandboxes/{id}` and must match Boat's documented subdomain format. A
  null or invalid label fails.
- The answer of `POST /host` only confirms the route. It must report a
  protected private route for the requested port. Its URL must name the built
  host over HTTPS and carry exactly one nonempty `_token`. Any mismatch fails
  closed.
- A registration that Boat refuses with HTTP 400 fails with `InvalidPort`.
- The credential is the cookie `_port_auth` with the port token. The
  [shared contract](sandbox-contract.md#port-ingress) says how a consumer
  forwards it.
- The upstream URL and the token stay out of `Debug` and errors.

A repeat call for one port returns the same token. Each port has its own token.
A request without the token gets 404 with no redirect. Boat forwards the
`_port_auth` cookie to the hosted app, so the app can read the token.
`POST /host` does not move the auto-stop deadline. Boat hosts at most 50 ports
for each sandbox. Its API has no call that removes a route, so a route stays
until the sandbox is deleted.
See [public URLs](https://docs.boat.dev/hosting.md) and
[expose a port](https://docs.boat.dev/api/reference/agent/expose-a-port.md).

## Stop And Resume

Pause stops an `IdleAutoPause` sandbox with `POST /sandboxes/{id}/stop`.
Resume uses `POST /sandboxes/{id}/resume`. A stop keeps the disk. A resume can
get the same machine with its memory and processes. It can also get a new
machine that starts from the disk, like a reboot. Memory and processes are not
sure to survive. The adapter uses stop and resume instead of one-shot-only
support or a typed resume fidelity in the interface, because Boat supports a
resume that keeps the disk and the contract does not promise memory.

Pause requires the `IdleAutoPause` label, `snapshots: true`, and data that has
not expired. Pause fails on a one-shot sandbox before any mutation. Pause never
sends `force`, because a forced stop loses all data written after the last good
snapshot. Pause waits, with a bound, until the stop completes. Boat reports the
stopped state as `archived`.

Pause confirms the stop that it identifies. The stop reply's operation, or a
pending or failing stop summary with an ID, identifies that stop. A completed
summary with an ID identifies it only when the sandbox is `archived`. A
superseded summary never identifies a stop. Once pause identifies a stop, only
that stop's completed and unforced record or summary confirms the pause. A
different stop ID never confirms it. A stop route that answers 404 means that
the record is not visible yet, and pause polls again. Only a sandbox read can
report a missing sandbox. When pause identifies no stop, for example after a
deadline stop, the archived state of the sandbox confirms the pause.

Resume sends `noEnv: true` and a numeric `ttlSeconds`. It uses the idle timeout
for a stopped sandbox, and a stop ends the reservations that this process
held for it. It waits, with a bound, until the sandbox is ready.
Resume maps `sandbox_stopping`, `snapshot_data_expired`, and Boat's start
refusals to typed errors. On a one-shot sandbox, resume only verifies a
running sandbox. A stopped one-shot sandbox does not resume.

Every process, file, terminal, port-ingress, image, and screen call reads the
sandbox before its runtime request. Such a call on a stopped sandbox returns a
typed state error and sends no runtime request. Access to a running
`IdleAutoPause` sandbox can only extend its stop deadline. Each
`PATCH ttlSeconds` reserves at least the idle timeout, the remaining time
reserved by this process, and the remaining time from Boat's `archiveAfter`,
capped at Boat's maximum TTL of 30 days.
Streaming access also reserves the full stream duration. Trusted maintenance,
including image scrub and restored terminal cleanup, also reserves the helper's
remaining time. Round the largest duration up to whole seconds. Resume of a
running sandbox uses the same rule.

The opening read runs without the deadline lock. This process orders only
resumable deadline writes for the same sandbox. A write continues after its
caller leaves. Later writes in this process wait for its reply or transport
failure. Access time, including this wait, counts in the call budget. Sandbox
inspection and inventory do not move the deadline.

Inspection maps every Boat state, stop status, expired data, and `snapshots`
value to a shared state. A stopped `IdleAutoPause` sandbox that can resume is
`Paused`. A state conflict, such as a lifetime label that disagrees with
`snapshots`, is `Failed`. Inspection adds no new failure.

With snapshots on, Boat keeps copies of the disk outside the machine. Boat
keeps the disk of a stopped sandbox for at least 14 days. After that, Boat can
delete it, and a resume then fails with `snapshot_data_expired`. The account
setting "Snapshots off" gives every new sandbox snapshots off. It makes
`IdleAutoPause` unusable on that account, because the check after create fails.
See [stop a sandbox](https://docs.boat.dev/snapshots/stop.md),
[resume](https://docs.boat.dev/api/reference/sandboxes/resume-sandbox.md), and
[snapshots off](https://docs.boat.dev/data-retention/snapshots-and-monitoring-off.md#snapshots-off).

## Terminals

Terminals use a trusted supervisor over the HTTPS transport. The adapter does
not run the supervisor over SSH, because HTTPS meets the whole terminal
contract over the transport in force. The supervisor starts as root with an
empty inherited environment and isolated interpreter startup. The shell gets
the workload privilege drop: no supplementary groups, Linux no-new-privileges,
closed private descriptors, and a fresh environment with no `ASCII_TOKEN` and
no `SUDO_*` name. The PTY is 120 by 40 with fixed `LANG`, `LC_ALL`, and `TERM`.

Every terminal needs its versioned identity record. Boat has no legacy
terminals, so the selector-only fallback does not apply. The record holds the
boot ID, so a resume on a new machine cannot match an old PID. Input selects
the terminal by its record, its start time, and its boot ID. Input accepts up to
the shared limit of 4 MiB in one call. Larger input fails with `InputTooLarge`
before provider access. Input succeeds only after the exact acknowledgment of
the trusted input helper. The input helper removes the input bytes after
delivery and after a failure that it detects. When the helper never runs, for
example because the sandbox stops after the upload, the bytes stay in private
controller staging. Today only sandbox deletion removes them. The image scrub
removes only completed staging, so a saved snapshot of that sandbox can contain
those bytes. Output reads keep the 3-second termination reserve. Identity reads
keep the 10-second limit.

The supervisor creates a root-owned, pending capture entry before it publishes
the identity record. The entry binds to the record's PID, start time, boot ID,
tag, and operation ID. After a natural shell exit, time blocked on the
transcript pipe does not count toward the 1.25-second drain window. A close
uses wall time for the full window. The recorder sends TERM when the shell
exits or a close starts. If the drain is still active, the recorder sends
KILL after 0.5 seconds of wall time.

The recorder sends a private completion result after it drains the PTY to
EIO and the shell session ends. At the end of the drain window, it can also
confirm capture if all session members have exited and the PTY has no unread
bytes. In both cases, the recorder must have sent every byte it read to the
transcript pipe. A close before the shell starts also confirms capture.
The supervisor marks the entry complete only after the recorder confirms
capture and the final transcript sync succeeds. It syncs a complete entry,
atomically replaces the pending entry, and syncs the directory. A `SIGKILL`
that stops the supervisor before capture completes leaves the entry pending.
On the same boot, a terminal reports `Failed` if its supervisor exits with a
pending, missing, or mismatched entry. Output reads still return the stored
transcript bytes.

After a resume, a live terminal on the same boot reports `Ready`. A record
from another boot reports `Exited` with its retained transcript. Restored
cleanup removes terminal storage, including the capture entries. It also
stops `sandbox-drive-*` helpers, unmounts `/drives/me`, and removes
`/tmp/sandbox-drive`, as on E2B. The
[terminal contract](sandbox-terminal-screen-contract.md) applies in full.

## Image Preparation

Image sources are `IdleAutoPause` sandboxes, because their snapshots are on.
The adapter has no caller-only source, profile flag, or typed capture field for
image sources, because the resumable lifetime already gives a capture-enabled
source.

Preparation requires a platform owner, as on E2B. It validates every staged
file before provider access. It refuses a source with snapshots off and a
source for which Boat reports `holdsCreatorLogins: true`. A source whose
`holdsCreatorLogins` value is missing or null is refused too, because missing
safety evidence never passes a check. Every image command is validated before
provider access. Setup and ordered
verification run as the workload through non-login shells. Setup and
verification errors follow the E2B rules for the retained source.

The scrub runs every E2B scrub step. It stops the processes with the configured
image process names, with bounded escalation. It also removes `ASCII_TOKEN`
from the controller's startup files as root. It stops workload processes
before the measurement, because Boat captures a running source and a later
write can land in the save. It removes only completed adapter staging. Cache
cleanup follows no symlink. The size measurement runs as root and never returns
a partial total. The [image contract](sandbox-image-contract.md) applies in
full.

## Screens

Screens use the E2B design. The sandbox starts from a screen-capable saved
snapshot. A template helper at the configured screen-helper path runs as the
workload. Consumers reach the screen through port ingress. A Boat screen
template must put its bridges on ports that port ingress does not refuse. Every
resize runs under the trusted supervisor. It accepts only the three proven
outcomes that the
[E2B contract](e2b-adapter.md#files-processes-terminals-and-screens) defines.
Boat's built-in desktop runs as the controller account, so the adapter does not
use it. The workload must not reach that desktop without a credential. Boat
meets this rule: its display is a root X server that requires X
authorization, and its Sunshine stream server answers its control API only
with credentials and pairs a client only with a PIN from that API. The
workload cannot read the controller home, which holds the Sunshine key and
pairing state. A Boat image that changes these settings breaks this rule.
