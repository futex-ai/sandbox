# E2B Files And Processes

These requirements apply to E2B file reads and writes, processes, and the
trusted helpers that serve them. They are part of the
[E2B adapter guarantees](e2b-adapter.md). That page states the configuration,
network policies, lifetimes, and transport rules that these capabilities use.
The [E2B terminals, images, and screens contract](e2b-terminals-images-and-screens.md)
states the other runtime requirements.

## Files

Regular-file reads use a descriptor-relative helper with non-following opens
and `fstat` on the opened leaf. Replacement writes stage the bounded payload,
record its caller-computed SHA-256 digest, then traverse the trusted root
through non-following directory descriptors and atomically replace the leaf.
The writer and bounded cleanup helper race for one atomic digest-bearing
commit-or-revoke marker. A revocation winner prevents every later rename; a
commit winner lets cleanup finish only after the temporary bytes match the
requested size and digest. If cleanup instead finds the exact replacement
already visible behind a revocation marker, it resolves the configured
non-root workload account, preserves the opened target's mode, reapplies that
owner, and syncs both the file and containing directory before success. Without
a usable workload identity, that recovery remains unconfirmed. Writer exits
that could follow a commit claim use this same reconciliation path;
definitive pre-commit rejections retain their typed errors. If neither outcome
can be confirmed, `FileWriteUnconfirmed`
requires the caller to keep the sandbox fenced rather than retry. After a
durable replacement, a normally completing writer removes its commit marker.
Upload failures and definitive writer rejections also remove and sync their
marker after cleanup succeeds, because no writer can act afterward. An
uncertain writer leaves its atomic fence available for cleanup reconciliation,
even when cleanup proves that the replacement committed. Cleanup failure never
discards the fence. Both helpers run as root and create the marker below
`/var/lib/sandbox-e2b/write-fences`, whose descriptor-relative parent creation
requires root ownership and denies group or other access. A workload process
therefore cannot remove a revocation and let an older writer commit later. The
root writer creates a root-owned `0700` temporary directory beside the target,
verifies its descriptor, ownership, mode, device, and visible inode, and writes
the prepared payload below that descriptor. This keeps the payload on the
destination filesystem for atomic replacement without exposing its directory
entry to the workload. Both the writer and reconciler rename from a held private
directory descriptor, so moving or replacing the directory's visible name
cannot substitute a different inode. They remove the private directory when
its stable name remains available. The writer then assigns the replacement to
the configured workload account. Its commit marker records the expected
ownership and mode so reconciliation can finish that handoff after an
interrupted commit without exposing the temporary bytes to workload tampering.

## Processes

Process execution is direct-argv and keeps stdout, stderr, deadlines, and
overflow outcomes separate. Streaming start events and process inventory rows
must decode a nonzero operating-system PID before the adapter exposes them.
Each decoded process-data event must contain
exactly one of PTY, stdout, or stderr; multiple populated channels fail as
malformed instead of silently dropping output. Before acquiring sandbox
access, both direct and stateless commands reject an empty executable and more
than 128 KiB across the executable and arguments. Direct stdout and stderr
limits and the combined stateless output limit are each capped at 64 MiB.
Public Connect waits, combined-output commands, collected split-stream
commands, regular-file reads, and stateless read-only execution retain the same
300-second ceiling; terminal output long polls retain a 30-second ceiling. Only
incremental `stream_process` accepts a deadline up to 3,600 seconds. Its idle
timeout must be nonzero and no greater than its absolute deadline. The absolute
budget starts before sandbox connection; `StreamProcessCommand::requested_at`
preserves that origin through envd setup. Connection is bounded by the same
deadline and returns a single `DeadlineExpired` without starting a process if
setup exhausts it. The idle timer starts before the envd stream is opened;
only a nonempty stdout or stderr data frame resets idle time. The independent
provider reader decodes frames as they arrive and updates idle time even when
consumer delivery is blocked. Decoded events use bounded 32-slot staging;
full staging produces `ConsumerBackpressure` and starts best-effort cleanup
without waiting for the consumer. Coalesced frames share their HTTP fragment's
receipt time rather than using delayed delivery time. Start, keep-alive, PTY,
process-end, and Connect trailer frames do not reset it. Before provider access, the adapter rounds a fractional
stream deadline up to whole seconds and connects with the greater of that value
and the configured sandbox timeout. Connection latency consumes the requested
budget rather than requiring a larger sandbox timeout, including at the
3,600-second ceiling. The call-specific control operation rejects
zero, and existing connection paths continue using the configured timeout.
Caller-controlled bounds are checked before provider access, and every absolute
Tokio deadline uses checked arithmetic. File and maintenance helpers require a
normal process exit; a default zero exit code on a signal event is not success.
A one-shot process whose collection times out, overflows, or fails decoding is
killed with a bounded cleanup call once its PID has been observed; persistent
terminal connections are left running intentionally.

Incremental execution emits the decoded start, bounded stdout and stderr, and
process-end events in provider order. Its exit event preserves both the exit
code and envd's normal-exit flag, so signal termination cannot resemble a
successful zero exit. A process end does not become `Completed` until the
success trailer and HTTP EOF follow; that outcome confirms stream completion,
not command success. Before process end, including before a start event, idle
or absolute expiry produces its matching timeout outcome. EOF without a trailer
still produces `TransportFailure`. After process end, either timer expiring before HTTP EOF,
including while a queued exit event is blocked, produces `TransportFailure`
because provider completion remains unverified. Overflow, timeout, malformed or
failed transport, and consumer drop stop the worker. Streams that remain owned
receive their one typed `Outcome` through a terminal slot independent of the
bounded data queue, along with any final bounded prefix from an overflowing
frame. The producer closes and cleanup starts without waiting for
consumer capacity; the returned stream preserves ordering by draining queued
data before the optional final prefix, outcome, and EOF. When no process end was
decoded, the detached worker makes the same bounded PID-scoped kill attempt,
even for a start event decoded but not delivered. After a consumer drop during
a polled start request or while awaiting the first start frame, the worker
retains the pending open and provider reader for up to three seconds after
the drop, never past the absolute deadline or cut short by ordinary idle
expiry. It kills if it learns a PID; otherwise it logs a debug event and
releases the stream. A drop before the open is polled never contacts envd;
a decoded process end prevents a kill, even if its event was still staged.
Before staging or yielding, the reader records the first PID and any subsequent
process end from each decoded batch, even when overflow or a drop interrupts
delivery. It stages a failed frame but ignores subsequent frames in that batch,
so an end after a failure does not prevent cleanup.
Envd's HTTP client keeps its fixed 310-second timeout for existing paths. The
new path alone applies a per-request timeout equal to the remaining absolute budget plus a
10-second transport allowance, so the client cannot truncate a valid one-hour
stream.

Collected and streaming direct-process requests pass their validated optional
`cwd` and `envs` to envd's `Start` request. `StreamProcessCommand` carries both
fields after `args`. Absent context omits `process.cwd` and sends
`process.envs: {}`, preserving the existing Start body.
The working directory must be absolute, no longer than
4,096 UTF-8 bytes, and free of NUL and control characters. Environment names
use `[A-Za-z_][A-Za-z0-9_]*`; values reject NUL. At most 256 entries and 64 KiB
across every name and value are accepted. The adapter rejects `PATH`, `HOME`,
all `LD_*`, and all `DYLD_*` names so the template remains responsible for
executable and loader resolution. Validation happens before the control API is
asked for sandbox access. Streaming validates context first, then argv, output
limits, deadline, and idle timeout. Direct `ConnectProcessTransport::stream_process` callers
retain timer-only validation, matching collected transport behavior.
Process and terminal `Debug` contain only selected metadata;
`StreamProcessCommand` shows `arg_count`, `has_cwd`, `env_count`,
`stdout_limit`, `stderr_limit`, `requested_at`, `deadline`, and `idle_timeout`,
while streamed stdout and stderr events show only their byte counts.
Diagnostics omit command text, paths, environment entries, input, and captured output.
Validation errors report typed reasons without echoing names
or values. Raw process results, PTY output, and saved transcripts remain
unmasked, including credentials deliberately printed by a command. The
stateless read-only path still supplies only its existing explicit `cwd` and an empty environment map. PTY startup remains
separate and keeps its fixed `LANG`, `LC_ALL`, and `TERM` values plus its
existing optional `cwd`.
The private streaming settings contain the encoded Start body and must never
implement `Debug`; tracing must never record that body or context contents.

## Trusted Helpers And Paths

The adapter starts every trusted Python file and terminal helper with isolated
module lookup and without Python site initialization. Sandbox files in the
working directory, `PYTHONPATH`, user-site packages, and startup customization
therefore cannot run before descriptor checks, digest verification, cleanup,
or transcript setup.

Before any read, write, or staged image input acquires sandbox access, the
adapter rejects a root that is not an absolute normalized path and a target
that is not a normalized relative path. Both fields are byte-bounded and
reject empty components, dot components, parent traversal, and NUL bytes.
Oversized replacement writes fail before acquiring mutating sandbox access.

## Conformance Process Runs

The public backend conformance process runs use `/bin/sh` with self-contained
scripts: the collected run verifies `/workspace`, one environment entry, and
an independent stderr token. The streaming run selects `/workspace` and
`SANDBOX_PROBE=stream-environment-map`, requiring stdout
`/workspace\nstream-environment-map`, stderr `stream-stderr`, and ordered events
through the completed outcome. Its value differs from the collected probe's
`environment-map` so context must be forwarded for each run.
A normal E2B image needs no test-only executable. The lifetime probe creates
and destroys a bounded one-shot sandbox without pausing or resuming it.
