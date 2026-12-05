# Read-only calls count as InstaBox activity

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Large. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a new problem from
  the check of finding 57. The checks of findings 68 and 105 in review
  round 2 confirmed it.
- **Location:** `crates/sandbox-instabox/src/process/collected.rs`
  (`read_only`), `crates/sandbox-instabox/src/files/read.rs`,
  `crates/sandbox-instabox/src/backend/screens.rs:98-107` (the access
  policy of a resize), `crates/sandbox-instabox/src/transport/runtime.rs:90-98`
  (`ExecBody`), `crates/sandbox-interface/src/read_only.rs`
  (`SandboxReadOnly`), `crates/sandbox-interface/src/capability_processes.rs`
  (`read_only_exec`), and the Remaining Gaps table of
  `docs/instabox-adapter.md`.
- **Reason:** Cal chose option B on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **`SandboxReadOnly`:** the shared trait for "lifecycle-invisible reads
    from existing sandboxes". Its implementations "must never create or
    restore a sandbox, allocate a terminal or session, extend provider
    lifetime, or mutate durable activity state".
  - **Read-only exec:** `read_only_exec` of the backend process trait. It
    runs one bounded command "without allocating a provider terminal,
    retaining command state, or changing sandbox lifecycle".
  - **Idle suspend:** the InstaBox suspend of an `IdleAutoPause` machine
    after it reports no activity for its idle timeout.
- **Background:**
  - `SandboxReadOnly::read_only_exec` runs a command in "an owned,
    already-running sandbox without a session, persistence, resume, or
    lifetime extension". `read_only_file` reads a file "without resume or
    lifetime extension" (`crates/sandbox-interface/src/read_only.rs`).
  - No type in this repository implements `SandboxReadOnly`. A consumer
    builds it on the backend `read_only_exec` and `SandboxFiles::read_file`.
  - The InstaBox OpenAPI document of 3 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that real
    work, such as exec, files, terminal traffic, and preview requests,
    prevents an idle suspend. InstaBox checks activity about once a minute.
    Status reads and keepalives do not record activity.
  - InstaBox exec has no mode that records no activity. The `disk` route
    "never wakes a paused sandbox and does not count as activity", and the
    terminal route takes `wake=0`. Neither route can run a read-only command
    for the adapter.
  - So each read-only exec and each file read on a running `IdleAutoPause`
    machine postpones its idle suspend. A one-shot machine has no idle
    suspend, and no call changes its deletion deadline.
  - Review round 2 of the same branch made read-only exec pass the
    `ReadyOnly` policy of the access gate. So it no longer wakes a suspended
    machine. It still counts as activity when the machine runs.
  - Since fix round 1 of the InstaBox screens on 4 December 2026, a screen
    resize with an initialization deadline also passes `ReadyOnly`
    (`crates/sandbox-instabox/src/backend/screens.rs:98-107`), because
    bounded initialization must not resume a sandbox
    (`crates/sandbox-interface/src/screen_stack.rs:106`). Like read-only
    exec, it depends on the machine read before its exec. A suspend between
    that read and the exec can still let the exec wake the machine.
  - E2B read-only access reads the sandbox with `GET` only and changes no
    timeout. Boat read-only exec reserves at least the idle timeout with
    `PATCH ttlSeconds`, which
    `plans/follow-ups/boat-read-only-exec-extends-deadline.md` records.
  - No InstaBox doc names this gap. The Remaining Gaps table of
    `docs/instabox-adapter.md` lists behaviours that the adapter does not
    offer, each with an InstaBox reason.
  - Every read-only call on a running `IdleAutoPause` machine meets the gap,
    so normal use meets it.
- **Problem:** A read-only exec or a file read on a running InstaBox machine
  counts as activity, so it postpones the idle suspend of that machine.
  `SandboxReadOnly` promises no lifetime extension and no change of
  activity state.
- **Impact if no action:** A consumer that inspects sandboxes on a schedule
  keeps idle `IdleAutoPause` sandboxes running, and it pays for their
  compute. The consumer cannot see that the promise does not hold.
- **Root question:** How do read-only calls leave the idle timer of a running
  InstaBox machine unchanged, as `SandboxReadOnly` promises?
- **Options:**
  - **A.** Record the gap. Add a row to the Remaining Gaps table of
    `docs/instabox-adapter.md`: read-only exec and file reads on a running
    machine count as InstaBox activity, because InstaBox exec has no mode
    without activity. Effort: Small.
    - The `documentation` skill keeps each doc to about 250 lines, and a
      change that touches a longer doc splits it into linked pages in the
      same change. Measure the doc with `wc -l docs/instabox-adapter.md`.
    - Cost: it records that the adapter does not meet a promise of the
      shared interface, and the gap stays. The window between the gate read
      and the exec also stays for read-only exec and for a resize with an
      initialization deadline.
  - **B.** Ask InstaBox for an exec flag with two separate parts: one refuses
    a machine that is not running, and one records no activity, as the
    `disk` route already behaves. Record the gap as in A until InstaBox
    ships the flag. Effort: Large. The record of the gap is the same row as
    in A, with the same check of the doc length.
    - Send both parts on read-only exec and on file reads.
    - Send only the refusal on a screen resize with an initialization
      deadline. A resize is real work, so it keeps its activity.
    - The refusal closes the window between the gate read and the exec, in
      which a suspend can still let the exec wake the machine. It closes it
      for read-only exec, file reads, and the resize.
    - The flag goes into the exec body, `ExecBody`
      (`crates/sandbox-instabox/src/transport/runtime.rs:90-98`).
    - Cost: a provider dependency with unknown timing, and a live check
      before use. If InstaBox ships one flag with both effects, the resize
      cannot send it without also recording no activity. Then the window
      stays open for the resize.
  - **C.** Change the shared promise. State in the trait doc comment and in
    the shared contract that a read-only call can count as provider activity
    when the provider gives no other way, and name each such adapter.
    Effort: Medium.
    - Cost: a change of a shared requirement that every consumer relies on.
      Boat would need the same exception for its reservation. The window
      between the gate read and the exec stays, as in A.
- **Left out:**
  - A refusal of read-only calls on an `IdleAutoPause` machine. It breaks a
    requirement that stays: the InstaBox adapter implements the process
    capability, read-only exec included.
  - A suspend after the read-only call. It adds an adapter lifecycle change
    that the read-only trait forbids, and it can suspend a machine that
    another caller uses.
  - SSH with a `background` token. Its connections do not count as activity
    only while an operator setting holds, SSH logs in as the controller, and
    it needs an SSH client crate.
  - Change nothing and record nothing. It fails the goal, and the consumer
    cannot learn of the gap.
- **Wider fix:** B. Only a provider mode without activity removes the cause.
  It is blocked, because it needs InstaBox.
- **Previous examples:** E2B avoids this with a separate read-only access
  path that changes no timeout. Boat extends the deadline in the same case.
- **Related:**
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: the
    other read-only question of the same capability: file reads that wake a
    suspended machine. The two decisions are independent, and neither item
    waits for the other.
  - `plans/follow-ups/boat-read-only-exec-extends-deadline.md`: the same
    class in Boat. Option C here would need the same exception for Boat.
    Neither item waits for the other.
  - `plans/follow-ups/tests-miss-argv-forwarding.md`: a weaker link, the same
    function, `read_only` of `crates/sandbox-instabox/src/process/collected.rs`.
    Its option D replaces the request conversion in that function, and
    option B here adds a flag to the same request. The changes do not
    conflict.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    weaker link, the same file, `crates/sandbox-instabox/src/files/read.rs`.
    That item changes the cleanup of a dropped read, and option B here sends
    the flag on the requests of the read. The changes do not conflict.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: a
    weaker link, the same exec body, `ExecBody` in
    `crates/sandbox-instabox/src/transport/runtime.rs:90-98`. Option B here
    adds a provider flag to the exec body of read-only calls, and option B
    of that item computes the `timeoutSeconds` of the same body from a
    separate execution limit. The changes do not conflict.
  - `plans/follow-ups/instabox-snapshot-list-name-filter-request.md`:
    another request to InstaBox, for a snapshot list `name` filter. Send
    both requests together. Neither item waits for the other.
- **Recommendation:** B. It is the only option that keeps the promise, and
  its record of the gap tells consumers the truth until InstaBox ships the
  flag.
- **Decision:** Cal decided on 5 December 2026 to apply option B, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply B, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
