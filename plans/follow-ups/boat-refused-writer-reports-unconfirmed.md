# Refused Boat writer can report an unconfirmed write

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a problem outside
  the scope that the check of finding 51 found.
- **Location:** `crates/sandbox-boat/src/transport/runtime.rs:66-71` (the
  status mapping of `runtime_response`),
  `crates/sandbox-boat/src/control/refusal.rs:16-41` (`ErrorEnvelope`) and
  `:92-105` (`sandbox_error`),
  `crates/sandbox-boat/src/files/write.rs:77-118`,
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs` (`Attempt::run`, and
  `Attempt::cleanup` at `:148-157`),
  `crates/sandbox-boat/src/process/launch.rs:49` (`LaunchLease::release`),
  `crates/sandbox-boat/src/runtime/configured/terminals.rs:112` (the
  terminal start),
  `crates/sandbox-boat/tests/boat_control/support/runtime_state.rs:61-62`,
  `crates/sandbox-boat/tests/boat_control/runtime_file_tests.rs`, and
  `docs/sandbox-file-safety.md:21-25`.
- **Reason:** The Boat transport and write are outside the diff of the branch
  that found the gap, and the case needs a sandbox that stops or refuses
  commands during a write.

- **Terms:**
  - **Writer:** the shared trusted helper that replaces the destination file
    after the adapter has staged and verified its bytes.
  - **Pre-start refusal:** a provider reply that proves that a command never
    started.
  - **`FileWriteUnconfirmed`:** the shared error that tells a caller to stop
    writes on the sandbox until it is reconciled or destroyed.
- **Background:**
  - The Boat runtime transport maps 200 to success, 404 to `NotFound`, 401
    and 403 to `Unauthorized`, and every other status to `Unavailable`
    (`runtime.rs:66-71`). It does not read the body of a refusal. So the
    cause of a 409 refusal is lost.
  - The Boat control client already decodes the Boat error body.
    `ErrorEnvelope` (`crates/sandbox-boat/src/control/refusal.rs:16-41`)
    holds its fields: `ok`, `type`, `status`, `code`, `retryAfterSeconds`,
    `nextStartAt`, and an optional `error` object with `code`, `status`,
    and `details`. `sandbox_error` (`:92-105`) accepts a body only when `ok`
    is false, `type` is `sandbox.error`, `status` equals the HTTP status,
    and the `error` object, if present, has the same `code` and `status`.
    `start_refusal` (`:43-78`) and `resume_conflict` (`:81-90`) read the
    code through it. Only the runtime transport has no decoder.
  - A Boat stop refuses every command on the stopped sandbox. The live Boat
    check of 28 November 2026 saw `POST /commands` answer HTTP 409 with
    `machine_not_running`. Boat's command docs name the refusal
    `409 sandbox_not_ready` with `retryable: false`. This repository states
    no other Boat status that proves a command never started.
  - The Boat write runs the writer with `attempt.run("write")`
    (`write.rs:77-84`). An error result gives no pre-commit code, so the
    write runs `reconcile` (`write.rs:85-104`). When the stopped sandbox also
    refuses `reconcile`, the write returns `FileWriteUnconfirmed`
    (`write.rs:118`).
  - `docs/sandbox-file-safety.md:23-25` says: "If no outcome can be proven,
    the backend returns `FileWriteUnconfirmed`; the caller must not retry on
    that sandbox until it is reconciled or destroyed."
  - The InstaBox adapter had the same gap. Its fix in branch
    `calummoore/instabox-runtime-base-ip5a` carries a typed pre-start refusal,
    `Error::ExecRefused`, from the exec reply through the attempt to the
    writer. The writer then runs its resolved cleanup, `reconcile-resolved`
    and `clean`, and returns a result by the cause of the refusal
    (`crates/sandbox-instabox/src/files/write.rs:76-87`): a 404 gives
    `NotFound { resource: Sandbox }`, a 400 gives `Internal`, and every other
    refusal gives retryable `BackendUnavailable`. The test
    `provider_refusal_before_writer_start_keeps_its_error_even_when_cleanup_is_refused`
    (`crates/sandbox-instabox/tests/instabox_control/file_reconcile_tests.rs:149-194`)
    pins these results.
  - The InstaBox proof reads the status and the InstaBox error body
    (`confirmed_mutation_rejection`,
    `crates/sandbox-instabox/src/control/acknowledgment.rs:24-34`). A reply
    proves that the command never started only when its body decodes as an
    InstaBox error and its status is 400 to 404, `409` with the code
    `machine_not_running`, or `429` with the code `quota_exceeded`. Exec
    treats a 402 as ambiguous before it applies that rule (`exec_error` and
    `confirmed_rejection`,
    `crates/sandbox-instabox/src/transport/runtime_response.rs:19-27` and
    `:54-62`). Snapshot capture applies the rule with the 402 included
    (`crates/sandbox-instabox/src/control/snapshots.rs:141-156`).
  - The Boat terminal start already treats `NotFound`, `Unauthorized`, and
    `InvalidRequest` from the transport as a pre-start refusal. It cleans its
    staging, and it returns `NotFound { resource: Sandbox }` for `NotFound`
    and retryable `BackendUnavailable` for the others (`step_error`,
    `crates/sandbox-boat/src/runtime/configured/terminals.rs:112-127` and
    `:228-235`).
- **Problem:** A Boat writer that a stopped sandbox refuses with 409 never
  started, but the Boat transport hides that proof. The write then needs a
  reconciliation, and when the stopped sandbox also refuses it, the write
  returns `FileWriteUnconfirmed`.
- **Impact if no action:** A caller that follows the contract stops using the
  sandbox for writes after a refusal that changed nothing, until it destroys
  the sandbox.
- **Root question:** How does a Boat write whose writer never started end
  with a retryable or typed result instead of `FileWriteUnconfirmed`?
- **Options:**
  - **A.** Keep the proof of a refused command in the Boat transport as a
    typed pre-start refusal, and use it only in the write path. Effort:
    Medium.
    - The refusal keeps the existing transport errors `NotFound` for a 404
      and `Unauthorized` for a 401 or a 403 (`runtime.rs:68-69`). It adds a
      typed refusal for a 409 with the code `machine_not_running`, which the
      live check saw, or `sandbox_not_ready`, which the Boat docs name. Any
      other 409, or a body that does not decode, stays `Unavailable`.
    - It reads the code with the decoder of the control client,
      `sandbox_error` (`crates/sandbox-boat/src/control/refusal.rs:92-105`),
      which A makes reachable from the transport. The transport then reads
      the bounded body of a refusal before it maps the status.
    - After a refused writer, run `reconcile-resolved` and `clean`, and
      return a result by the cause, as the Boat terminal start does:
      `NotFound` gives `NotFound { resource: Sandbox }`, and every other
      refusal gives retryable `BackendUnavailable`.
    - Tests: give the Boat fake a refusal with an HTTP status for the writer
      and for cleanup. Today it fails a helper only with exit codes, through
      `write_failure` and `cleanup_failure`
      (`crates/sandbox-boat/tests/boat_control/support/runtime_state.rs:61-62`).
      In `crates/sandbox-boat/tests/boat_control/runtime_file_tests.rs`, test
      a refused writer whose cleanup is also refused, for each refusal, in
      the shape of the InstaBox test above. It expects the result by cause
      and the actions `reconcile-resolved` and `clean`.
    - Cost: each other Boat caller still loses the proof of a 409.
  - **B.** A, and carry the typed refusal through the Boat attempt to every
    helper caller. Effort: Medium.
    - The callers: the writer; the release step `LaunchLease::release`
      (`crates/sandbox-boat/src/process/launch.rs:49`), where a refused
      release proves that the workload never starts; the terminal start
      (`crates/sandbox-boat/src/runtime/configured/terminals.rs:112`), which
      then also cleans its staging after a 409; and `Attempt::cleanup`
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`), whose
      callers keep treating a refusal as a failed cleanup.
    - B goes further than the InstaBox fix. InstaBox reads its
      `ExecRefused` in the writer
      (`crates/sandbox-instabox/src/files/write.rs:76`), in
      `preparation_error`
      (`crates/sandbox-instabox/src/trusted_runtime/budget.rs:57-71`), and in
      its terminal calls (`refused` in
      `crates/sandbox-instabox/src/terminal/attempt.rs`). Its terminal start
      cleans its staging after a refused launch exec. Since 4 December 2026,
      its release poll keeps a refused `release` as a private launch result,
      which only the screen resize reads
      (`crates/sandbox-instabox/src/process/wait.rs:66-76` and
      `crates/sandbox-instabox/src/process/launch.rs:54-68`). Every other
      process caller still gets a transport failure, and after a drop the
      poll ignores the error. Its cleanup ignores the error.
    - Tests: the tests of A, and a refused release and a refused terminal
      start with the same fake refusal.
    - Cost: it changes the Boat error mapping and its callers. The proof must
      survive the deadline check of the Boat attempt.
  - **C.** Resend a writer that Boat refused before the start, a few times
    inside the write budget. Effort: Medium.
    - C needs the typed refusal of A or B. Without it, the write cannot tell
      a refusal from a lost request.
    - Cost: an adapter retry that no requirement covers, more load on a
      stopped or busy sandbox, and a longer call. It needs the user.
- **Left out:**
  - A sandbox read after a failed writer. A stop after the writer started
    looks the same, so the read proves nothing.
  - A rule that counts every status that is not 200 as proof. A status can
    also follow a start, so a false proof removes the fence of a writer that
    can still commit.
  - Change nothing. It fails the goal.
- **Wider fix:** B. The transport keeps the proof once, at the place that
  receives it, for every Boat helper caller.
- **Previous examples:** The InstaBox fix of the same gap in branch
  `calummoore/instabox-runtime-base-ip5a`: commit `246ca1c` added
  `Error::ExecRefused`, and commit `f8f7956` made the writer return a result
  by the cause of the refusal.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same
    transport cause. Its option A adds typed start refusals to the Boat
    runtime transport for terminal starts. Build one typed refusal for both.
    Neither item waits for the other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: with the typed
    refusal of B, a refused release after a drop can end the grace at once
    and clean up. Neither item waits for the other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: its resolved
    routine is the cleanup that a refused writer uses. Neither item waits for
    the other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: the resolved
    cleanup after a refused writer must not recover a commit, which that item
    fixes. Neither item waits for the other.
  - `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`:
    the same transport function. The changes do not conflict.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: a weaker link,
    the same writer step of the Boat write (`write.rs:77-118`). Its option B
    moves that step into a task, and A and B here add a refusal arm with a
    resolved cleanup to it. Whichever change lands second keeps the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    weaker link. B here gives Boat the typed pre-start refusal that it
    lacks. Option E of that item replaces the InstaBox writer check of
    `ExecRefused`, which A and B copy, with a dispatch step. If E lands
    first, copy the dispatch step instead. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: a weaker
    link, the same function, `Attempt::cleanup`. The refused-writer arm of A
    and B runs `reconcile-resolved` and `clean` under the 2-second limit
    that that item lengthens. The changes do not conflict.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: a weaker
    link. A and B here copy the results by cause of the InstaBox writer.
    Option E there moves those results into one InstaBox function for every
    exec call site. If E lands first, copy that function. Neither item waits
    for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    a weaker link, the same writer step of the Boat write (`write.rs:77-118`)
    and the same InstaBox function, `replace`. Both items report a false
    `FileWriteUnconfirmed`. There an image scrub removes the bundle of a
    committed write, and its option C adds a second reconcile call after the
    writer. The changes do not conflict, and neither item waits for the
    other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    missing typed pre-start refusal in the Boat transport. Its option A
    returns a typed error for a resize that fails before `release`. Only its
    case of a refused `release` needs the fix here. Neither item waits for
    the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    function, `LaunchLease::release`
    (`crates/sandbox-boat/src/process/launch.rs:49-61`). Its option B adds a
    budget argument to the `release` command, and B here makes a refused
    `release` a typed refusal. Whichever item lands second keeps the change
    of the other. Neither item waits for the other.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: a weaker
    link, the same transport function, `runtime_response`, under its option
    C. That option changes the public `BoatAdapterError::NotFound` variant,
    which `runtime_response` returns for a 404 (`runtime.rs:68`). A and B
    here change the same function and read a runtime `NotFound` as a
    missing sandbox. Whichever change lands second keeps the other. Neither
    item waits for the other.
- **Recommendation:** B. It keeps the proof where Boat gives it, so the write
  result no longer depends on a cleanup call that the same refusal blocks,
  and it serves every Boat helper caller.
- **Action:** fix after merge, apply B, because the Boat transport and write
  are outside the diff of the branch that found the gap.
