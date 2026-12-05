# A joined InstaBox resume loses retry timing

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 2
  finding 77.
- **Location:** `crates/sandbox-instabox/src/backend/resumable.rs:72-98`
  (`resume`, with the join at `:94`) and `:127-147` (`read_until_ready`,
  with the state conflict at `:139-144`),
  `crates/sandbox-instabox/src/control/transition.rs:71-106` (`dispatch`)
  and `:108-123` (`completed`), and
  `crates/sandbox-instabox/src/control/machine.rs:13-43` (`Machine`).
- **Reason:** The case needs a call that joins a resume that later fails,
  and its wait belongs in the backend loop that the open pause item builds.

- **Terms:**
  - **Joined resume:** a resume call that finds the machine already
    `resuming`, from another call or an earlier lost reply, and waits
    instead of sending a resume.
  - **Resume operation:** the InstaBox record of one resume, which ends
    `succeeded`, or `failed` with an error code.
  - **`operationId`:** the machine field that names its active operation,
    or null.
- **Background:**
  - `docs/instabox-runtime.md:77-93` says: a resume that InstaBox refuses
    before it runs gives a typed start refusal that keeps any supplied retry
    timing. When an accepted resume operation fails, its error gets the same
    mapping, so the same refusal gives the same result and timing.
    `restore_failed` gives a state conflict with the `Failed` state.
  - The call that sends the resume waits for its operation, and `completed`
    maps a failed one (`crates/sandbox-instabox/src/control/transition.rs:108-123`):
    `restore_failed` gives the `Failed` state conflict, a refusal code gives
    a typed start refusal with its retry timing, and any other error gives
    retryable `BackendUnavailable`.
  - A call that finds the machine `resuming`, the shared state `Creating`,
    sends no resume and waits only for the machine state
    (`crates/sandbox-instabox/src/backend/resumable.rs:94`, `:127-147`). If
    the machine returns to `suspended`, the shared state `Paused`, the wait
    returns `SandboxStateConflict` with `Paused`, because only a call that
    started the resume accepts a paused read (`:139-144`). If the machine
    stays `resuming`, the wait runs until the resume budget of 180 seconds
    ends (`resumable.rs:21`, `:35-39`) and returns `BackendUnavailable`.
  - The OpenAPI document does not say which state a failed resume leaves.
    The fake server keeps the machine `resuming` after a failed resume
    other than `restore_failed`, which leaves it `stopped`
    (`crates/sandbox-instabox/tests/instabox_control/support/resumable.rs:95-116`).
    So each join test of a fix sets the machine state that it needs.
  - The adapter does not decode the machine's `operationId` today
    (`crates/sandbox-instabox/src/control/machine.rs:13-43`). The InstaBox
    OpenAPI document (`https://instabox.sh/docs/api-reference/openapi.yaml`)
    describes it as "The active operation, if any." The control client can
    read an operation by its ID with `GET /v1/operations/{id}?wait=30`
    (`crates/sandbox-instabox/src/control/client.rs:78`).
  - The tests of failed resume operations start with a `suspended` machine,
    so the call under test always sends the resume
    (`crates/sandbox-instabox/tests/instabox_control/resumable_error_tests.rs:208-210`).
- **Problem:** A caller that finds the machine already `resuming` waits only
  for the machine state, so it never sees the error of a failed operation.
  If the operation fails with `no_capacity`, that caller gets a state
  conflict with `Paused` when the machine returns to `suspended`, or
  `BackendUnavailable` at the end of its budget when the machine stays
  `resuming`. The caller that sent the resume gets the capacity refusal and
  its retry delay.
- **Impact if no action:** An overlapping call, or a retry after a lost
  reply, can miss the provider's backoff and retry too early.
- **Root question:** How does each caller that waits for the same resume get
  its failure and retry timing?
- **Options:**
  - **A.** After a readiness conflict, look up the observed `operationId` in
    the recent operations of the machine, which `machine_logs` reads
    (`crates/sandbox-instabox/src/control/client.rs:74-76`), and classify its
    failure. The wake rule in `crates/sandbox-instabox/src/backend/wake.rs`
    already reads this log: it holds the last 20 operations, oldest first.
    Each entry decodes only the machine ID, the type, the state, and the
    trigger (`crates/sandbox-instabox/src/control/logs.rs:20-30`), so A must
    also decode the machine's `operationId`, and the `id` and the `error` of
    each entry, with its code and `retryAfterSeconds`. Cost: a read on the
    failure path, which depends on retained history. Effort: Medium.
  - **B.** Poll the exact active resume operation by its ID. Check its
    machine and its operation type, then use the completion mapping of a
    newly accepted resume. Add a regression case for a machine that is
    already resuming. Cost: a second wait loop next to the one that the
    pause item plans. Effort: Medium.
  - **C.** Build B as the named-operation wait inside the backend loop of
    option C of `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`.
    The control client returns each `409 operation_conflict` as a typed
    conflict. The backend waits for each named operation, from the conflict
    reply or the machine's `operationId`. It checks the machine ID and the
    operation type, maps a resume result through the shared completion
    mapping, and otherwise reads the machine and decides again. A `resuming`
    read whose `operationId` is null or names another type keeps the state
    wait of today. Tests: the join cases, `no_capacity` with
    `retryAfterSeconds`, `restore_failed`, success, and a null
    `operationId`, and the cases of the pause item. Cost: it changes the
    public control API and two conflict tests. Effort: Large.
- **Left out:**
  - A second resume: it can start another attempt when the first ends
    before the dispatch.
  - Another source of the failure: the operation detail and the recent
    operations are the two documented reads that identify the failure of
    the observed operation.
- **Wider fix:** C. One backend wait checks every named operation that a
  resume call did not start.
- **Previous examples:** Commit `33dd020` of 1 December 2026 recorded the
  loss of retry timing for accepted resumes as a follow-up item. Commit
  `d363135` of 3 December 2026 fixed it for the call that sends the resume.
- **Related:**
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: the
    same code, and a shared wider fix, one backend wait for named
    operations. The options conflict: its option C must not send the resume
    again after a named resume operation fails. Build both together.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: the same
    `resume` function. This fix keeps the `Failed` result of a machine
    without a usable lifetime. The changes do not conflict.
  - `plans/follow-ups/instabox-refusals-ignore-reason.md`: it changes the
    refusal mapping that a failed resume operation uses. C maps the
    operation that it joins through the same mapping, so C keeps that
    change.
  - `plans/follow-ups/instabox-failed-resume-unchecked-live.md`: it finds
    the live machine state after a failed resume. The join tests of this fix
    set that state, so its facts can change them.
  - `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`: it
    covers the log read of `resume` and its budget of 180 seconds. The
    waits of C fit in that budget.
- **Recommendation:** C. The fix rule ranks the structural wider fix first,
  and C makes the change that the pause item plans for the same wait in one
  pass.
- **Action:** fix after merge, apply C, because it needs a call that joins a
  resume that later fails, and it shares one backend wait with the open
  pause item.
- **Done when:** A call that joins a resume that later fails gets the same
  typed refusal and retry timing, or the same `Failed` state conflict, as
  the call that sent the resume, and a test pins each join case. The commit
  removes the joined resume from the status line of
  `docs/instabox-runtime.md`.
