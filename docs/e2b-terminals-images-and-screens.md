# E2B Terminals, Images, And Screens

These requirements apply to E2B terminals, image preparation, and screens.
They are part of the [E2B adapter guarantees](e2b-adapter.md). That page
states the configuration, network policies, lifetimes, transport, and snapshot
recovery that these capabilities use. The
[E2B files and processes contract](e2b-files-and-processes.md) states the
rules for files, processes, and the startup of trusted helpers.

## Terminals

Terminal recovery first lists processes by the configured stable tag and never
starts a replacement. A live terminal remains compatible with older sandboxes
that have no durable identity record. New terminals also store
`<terminal-id>.identity.json` beside the transcript. The strict JSON record has
schema `sandbox-e2b-terminal-identity-v1` plus the nonzero PID, terminal ID,
operation ID, and exact process tag. Unknown schemas, extra fields, malformed
content, request mismatches, and tag conflicts fail closed. When only a valid
record remains, recovery and inspection reconstruct the same `e2b-pty-v1`
provider reference and report `Exited`; an exited legacy terminal without a
record remains unrecoverable.

Create and recover run the same root-authenticated, ownership- and
symlink-validating directory initializer before they list or read terminal
identity state. This makes a missing directory on a fresh sandbox an
idempotent initialization case while unsafe existing storage still fails
closed.

Inspection and output reads share one record-aware resolver that validates any
present record and binds its stored PID to the exact tag, even while that
process is live. Selector-only lookup remains available only for live legacy
terminals without a record. If an unrelated process reuses the numeric PID, the
durable record classifies the original terminal as `Exited` and output can
still ingest its retained transcript; reuse of the expected tag by another PID
fails closed. Only `NotFound(File)` enables record-free legacy lookup;
provider-level terminal absence propagates instead of masquerading as a missing
record. Output polling passes an earlier absolute completion deadline to the
identity helper. The process transport reserves its three-second termination
window before choosing an execution cutoff, and a final return reserve keeps
cleanup ahead of the outer deadline. Recovery and inspection retain their
explicit ten-second identity-read limit. Input first rejects an absent process,
then selects the tag inside the provider mutation; close uses the same atomic
selector, so PID reuse cannot target an unrelated process. Close is idempotent
and retains the identity record for final transcript reads. Restored-terminal
cleanup kills by tag and removes every transcript and identity record, then
requires its maintenance command to exit normally.
Terminal log-directory
creation and restored cleanup open every path component relative to a directory
descriptor with symlink following disabled. An intermediate symlink fails the
operation without creating or deleting content through its target. The
root-authenticated transcript wrapper traverses
`/var/lib/sandbox-e2b/terminals` through non-following directory descriptors,
creates a root-owned `0600` identity record and transcript below the root-owned
`0700` directory. It writes and fsyncs the identity JSON through a private
temporary name, atomically hard-links the final name without replacement,
fsyncs the directory, removes the temporary name, and syncs the directory
again before it forks the shell recorder. Recovery therefore cannot observe an
empty or partial final record. The supervisor gives the transcript descriptor
only to the tagged root process. The identity record lasts until restored
cleanup or sandbox destruction; explicit close retains it with the transcript
for final ingestion. The root recorder writes through a private pipe,
which the supervisor clips to the exact remaining byte count while continuing
to drain overflow. The recorder's child closes all private descriptors,
initializes supplementary groups, and drops its UID and GID to the configured
workload account before starting Bash. Root-authenticated reads first require
the exact terminal-derived log path, then open and read the leaf through one
descriptor-relative helper. Terminal discovery, input, and shutdown use the
same root-authenticated supervisor identity. Durable reads share one absolute
provider deadline and coherent cursor/size reporting. The supervisor waits for
the recorder before exiting, so completed transcripts are fully drained.
Terminal creation and recovery reject a provider log limit above the shared
256 MiB regular-file ceiling before acquiring sandbox access, so a transcript
cannot grow beyond what that reader accepts.

## Image Preparation

Image preparation accepts the caller's durably stored source provider
reference. It stages files, runs setup and ordered verification, scrubs the
runtime, and returns the measured size, but never lists or creates a sandbox or
snapshot and never destroys the source. It validates every staged file's path
and size before connecting to the source, so one invalid later file cannot
leave earlier files written. The caller separately records each create intent,
dispatches it once, and uses the adapter's recover-only methods after dispatch
starts. When recovery finds no snapshot with the alias of its operation, it
remains `InProgress` and sends no connect for the source. So an
eventual-consistency gap cannot replay build commands, allocate a second paid
sandbox, or create a second image. More than one such snapshot, or one that
the earlier inventory lists, likewise needs reconciliation and sends no
connect. The earlier inventory is the snapshot inventory that the caller read
before dispatch. E2B resumes the source when its checkpoint ends, so the
source runs during recovery; the
[E2B adapter guarantees](e2b-adapter.md#transport-and-reconciliation) give the
source state after each capture outcome.
Image scrub sends TERM to both configured process names, waits for bounded
disappearance, escalates to KILL, and fails unless both names are gone before
size measurement. Both image scrub and restored-terminal cleanup also stop
inherited `sandbox-drive-*` credential helpers with bounded TERM/KILL polling
and fail unless their exit is confirmed.
Cache removal opens every parent and child through non-following directory
descriptors. A setup-created symlink in the home or cache-parent path fails the
scrub, while a symlink at or below a cache leaf is unlinked without deleting
its target.
Setup, verification, scrub, and size measurement run through non-login shells,
so staged files or setup commands cannot install a login profile that skips a
later safety phase or fabricates the measured size. Setup and verification keep
the configured workload identity. The size-measurement command authenticates
as root so `du` can traverse private adapter state such as write fences, and it
propagates filesystem traversal and I/O failures rather than accepting a
partial total.

## Screens

Screen ensure and capability discovery invoke the configured helper with
bounded streams. Resize accepts only the exact version, width, and height
object with no extra fields and requires a normal helper exit before reporting
success. Port zero is rejected before connecting to a sandbox. A custom
screen-capable template is built and
published by the separate template release project;
`E2B_SCREEN_TEMPLATE_ID` selects one only for the ignored live smoke test.

A resize that fails before the adapter tries to send the resize command returns
the typed error of that failure and needs no cleanup, because no resize process
exists. For example, a deadline that leaves no time to run the helper returns
`BackendUnavailable`. After that attempt, a resize with a deadline accepts only
three outcomes as proof that the helper ended: the adapter saw the helper end
successfully before its time budget ended, the adapter saw the helper end with
an error or a signal before then, or the adapter stopped the helper and every
process in its group. The adapter stops the group when the budget ends or a
termination request arrives before it sees the helper end. A helper end that
the adapter sees only at or after the end of the budget also counts as a stop
of the group. Success requires the first outcome and the exact acknowledgment.
Every other proven outcome returns `BackendUnavailable`. Every result without
that proof returns `ScreenViewportResizeUnconfirmed`, including a transport
error, a helper that cannot start, and a signal end of the process that runs
the helper. A signal end is not proof, because an outside kill gives the same
report while the helper can keep running. When the adapter sees the helper end
before its budget ends, it does not stop the other processes in the helper's
group, because that would also stop a process that the template helper leaves
running on purpose. A process that must outlive every resize cannot rely on
this, because a late helper end or a termination request stops the group.
