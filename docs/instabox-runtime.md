# InstaBox Runtime Contract

Status: These parts are not built yet:
[screens](../plans/instabox-adapter.md#milestone-13-screens)
and [the result of a failed resume operation for a call that joins another call's resume](../plans/follow-ups/instabox-joined-resume-loses-retry-timing.md).

These requirements apply to InstaBox suspend and resume, processes, files,
terminals, port ingress, image preparation, and screens. They are part of the
[InstaBox adapter contract](instabox-adapter.md). That page states the
configuration, creation, lifetimes, and snapshots that these capabilities use.
The [InstaBox capacity and refusal contract](instabox-capacity-and-refusals.md)
states the refusals.

## Workload Boundary

Each running machine holds a port-agent credential in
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
Every exec sends `noHistory: true`, so InstaBox keeps no command text or
output in its history.

Trusted state lives in a root-owned `0700` directory on `/data`. It stays off
the root disk, because any `images:read` key can read the root-disk files of a
snapshot. The login user owns `/data`. So the trusted helpers accept a
login-user directory above the trusted state only when no group and no other
user can write it. These rules also hold on restored machines.

## Built-In Desktop

A runtime call fails before caller work starts while the built-in desktop runs
or a VNC server listens on loopback. Never start the built-in desktop on an
adapter sandbox. Its VNC server has no password and runs as the controller, so
a workload could use it to act as the controller. The adapter refuses instead
of only documenting this rule, because one desktop start from the dashboard
would otherwise break the boundary silently. See [desktop](https://instabox.sh/docs/access/desktop.md).

Before caller work, each runtime call also disables the desktop as root. The
disable keeps the desktop units stopped and masked. It holds display `:1` with
root-owned X lock files, so the desktop `start` of the InstaBox API fails. A
desktop `install` does not undo the block. A runtime call fails when the
disable does not hold. A call that finds the desktop running fails and does
not stop it. A workload may already have used the desktop, and a stop would
let later calls pass. So a desktop start cannot reach workload processes that
already run. The adapter disables the desktop instead of refusing templates
that have it, which also refuses imported custom images. It also does not use
a kernel fence at each workload start, because that fence needs kernel
features that no check has shown on InstaBox. One workload namespace for each
sandbox stays the wider fix, because it also closes other controller services.

## Suspend And Resume

Pause suspends a running `IdleAutoPause` machine with
`POST /v1/machines/{id}/suspend`. Resume uses `POST /v1/machines/{id}/resume`.
A suspend keeps memory and processes. A resume that cannot restore them boots
the machine fresh with its files and reports `processesPreserved: false`. That
resume still succeeds, because the shared contract does not promise memory.
Pause fails on a one-shot sandbox before any mutation. Resume never sends
`resume` or `wake` to a one-shot sandbox.

A resume that InstaBox refuses before it runs gives a typed start refusal that
keeps any supplied retry timing, as the
[refusal rules](instabox-capacity-and-refusals.md#start-refusals) say. A
`409 machine_cooldown` gives a temporary refusal with the `RateLimited`
reason. With an `abuse_` reason, it gives the shared reason for a provider
abuse lock instead, because the lock is a security signal about the
workload. Both keep the supplied retry timing.

When an accepted resume operation fails, its error gets the same mapping as an
immediate refusal, so the same refusal gives the same result and timing. An
operation error has no HTTP status, so the mapping uses the status that the
InstaBox OpenAPI document gives its code. The adapter checks for
`restore_failed` first. That error gives a state conflict with the `Failed`
state, and the machine keeps its files. It is not a start refusal, because
that resume ran and lost the processes, and InstaBox gives it no retry timing.
The adapter does not start the machine again after it, because the caller did
not ask for that mutation.

Inspection maps every machine state to a shared state, and a suspended
`IdleAutoPause` machine is `Paused`. InstaBox can also suspend a one-shot
machine when its host runs low on memory. It keeps the processes and the
`deleteAt` deadline, and the next use wakes it, as the
[shared lifetime rule](sandbox-contract.md#sandbox-lifetimes) allows.
Inspection reports such a machine as `Paused`. Inspection reports `Failed` for
a one-shot machine that InstaBox suspended or stopped for another reason, such
as a spend cap or an abuse check. Such a suspend does not wake on use.

Every runtime call reads the machine first. A call on a manually suspended
machine fails with a typed state error and sends no runtime request. InstaBox
answers exec on such a machine with `409 machine_not_running` and does not
wake it. A call on a one-shot machine that InstaBox suspended or stopped for
another reason than low host memory fails in the same way. InstaBox wakes a
machine that it suspended for idleness, and a one-shot machine that it
suspended for low host memory, when a runtime call uses it. A read-only exec
on a suspended machine fails with a typed state error and sends no runtime
request, because read-only execution must not change the lifecycle. The adapter
never sends `wake` or `resume` by itself.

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
and above. A stream or a terminal output poll holds one slot for its whole
run. The adapter reports the `429 quota_exceeded` of a full pool as retryable
provider unavailability.

## Terminals

Terminal shells run as the workload, and the
[terminal contract](sandbox-terminal-screen-contract.md) applies in full. Each
terminal has one detached trusted root supervisor, which the adapter starts
through exec. The adapter does not use the InstaBox terminal WebSocket, SSH,
or mosh, because each logs in as the controller and gives no input
acknowledgment. It does not use a resident root agent, because it uses the
trusted helpers that it shares with Boat instead of a resident root service.

Exec stdin takes at most 1 MiB. So input of at most 786,432 bytes (768 KiB)
travels inline as base64 on the stdin of the trusted input helper. That is the
largest input whose base64 form fits the 1 MiB stdin limit. Such input never
waits on disk before delivery. Larger input, up to the shared 4 MiB, travels
through private controller staging. The adapter does not stage every input,
because InstaBox stdin removes the reason to stage, and typed input can hold
passwords. It keeps the shared 4 MiB limit instead of a lower InstaBox limit,
so that consumers meet the same limit as on E2B and Boat.

In one exec, an output read checks the terminal record, opens the transcript
under the same storage lock, and exports the requested range. So the state,
the size, and the bytes of one read come from one check of the terminal. A
read with a wait waits for new output inside that exec. The exec holds one
slot of the shared pool for up to the wait, at most 30 seconds. The adapter
does not poll with a series of short execs, because each poll sends several
requests to the shared pool.

Every InstaBox terminal has its identity record, so the selector-only fallback
of the terminal contract does not apply. A read whose transcript is gone fails
with `NotFound` for the terminal, in every terminal state.

The input helper removes staged input after delivery and after a failure that
it detects. When neither the input helper nor the adapter's cleanup can run,
for example because the machine is suspended after the upload, the bytes stay
in private controller staging. Today only machine deletion removes them, and a
saved snapshot of that machine can contain them. The same is true for a
transcript range that the adapter exported and could not clean up.

After a resume that boots fresh, an old terminal reports `Exited` with its
retained transcript, and no new process can match its identity.

Restored cleanup stops the terminal supervisors and removes all terminal
storage. It also stops `sandbox-drive-*` helpers, unmounts `/drives/me`, and
removes `/tmp/sandbox-drive`, as on E2B and Boat.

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

InstaBox returns the `ibp_` token of a private port only in the publish that
creates or rotates it. A rotation closes every connection that used the old
token. The adapter publishes with its own API key. A record in trusted state
keeps the token and the publication ID of each port, and the workload cannot
read it. A call returns the stored token while the record names the
publication ID that InstaBox lists for the port. A call publishes, or rotates
the token, only when the record is missing or names another publication. A
30-second lease on the record locks each publish, so no other call publishes
or rotates that port while the lease holds. A snapshot of the sandbox carries
the record, and the image scrub removes it.

A call starts a publish or a rotation only while its own lease is sure to
hold. So it starts none more than 30 seconds after it asks for the lease. A
change of the wall clock of the machine does not shorten a lease. A lease that
another call took before a restart of the machine lasts 30 more seconds after
the first call that finds it.

A call that finds the active lease of another call waits for it within its own
call budget. Then it reads the stored record. A call returns a stored token
only when no other call holds an active lease. A port listing after its read
of the record must also still name the publication ID of that record. A call
that cannot get the record within its budget fails with retryable
`BackendUnavailable`.

The token store is the directory `/data/.sandbox-instabox/ports` in trusted
state. It belongs to root and has mode `0700`. It holds one record for each
port. Each record belongs to root and has mode `0600`. The token never travels
in a command line, because the workload can read command lines.

The token store keeps the call-local contract and needs no sandbox egress.
The adapter uses it instead of a rotation on every call, which closes the
connections of other callers. The other rejected choices are a sealed machine
label, an interface change, a trusted proxy behind a public port, and a
publish from inside the sandbox.

The adapter uses the cookie instead of the `Authorization: Bearer` header that
InstaBox also accepts. The proxy strips its own cookie and keeps the other
cookies and the app's own `Authorization` header. A header credential would
replace that app header. The app must listen on a non-loopback address. A
machine hosts at most 16 ports. See [ports](https://instabox.sh/docs/access/ports.md).

## Image Preparation

Preparation requires a platform owner and validates every staged file and
command before provider access. Image sources are `IdleAutoPause` machines.
The first provider request reads the source. A browser-session source fails
first, with the same typed error that snapshot capture gives,
`RuntimeConsumerRequired`, whatever its lifetime. Another source whose labels
do not give the `IdleAutoPause` lifetime fails with a state conflict and the
`Failed` state. Preparation sends no runtime request to a refused source.
Setup and verification run as the workload in non-login shells.

The scrub runs every shared scrub step and stops the processes with the
configured image process names. It stops every workload process before the
measurement, because a live InstaBox snapshot does not pause the source and a
later write can land in the snapshot. It removes every port-token record, so a
prepared image holds no private-port token. The scrub fails when the workload
can read or owns the port-agent credential. It removes only completed adapter
staging.

The scrub zeroes every byte of `/data/swapfile`, because a snapshot carries
that file and it can hold paged-out secrets. When the file is active swap, the
scrub turns it off before it zeroes the file, so that no later page-out writes
memory into it. Preparation fails when the file stays active swap or when the
scrub cannot zero it. A missing swapfile passes only when it is not active
swap.

The size measurement runs as root and never returns a partial total. It
measures the root filesystem and `/data`, because a snapshot carries both. When
`/data` is on the root filesystem, the measurement does not count it twice.

## Screens

Screens use the E2B design. The sandbox starts from a screen-capable snapshot.
A template helper at the configured screen-helper path runs as the workload.
Consumers reach the screen through port ingress, so a template must put its
bridges on ports that port ingress does not refuse. Every resize runs under
the trusted supervisor and accepts only the three proven outcomes of the
[E2B contract](e2b-terminals-images-and-screens.md#screens).

The adapter never uses the built-in desktop for screens. Its VNC server has no
password and runs as the controller. Its sizes of 800 to 2,560 by 600 to 1,600
pixels are also narrower than the shared viewport range.
