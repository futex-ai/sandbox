# E2B collected runs wait for their kill

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  review round 2, a problem outside the scope that the finding check of
  finding 6 found.
- **Location:** `crates/sandbox-e2b/src/process/split_run.rs:17-111`
  (`collect_split`, with the kill at `:106-108`),
  `crates/sandbox-e2b/src/process/connect_helpers.rs:149-177`
  (`kill_best_effort` and `kill_best_effort_by`),
  `crates/sandbox-e2b/src/process/helper_run.rs:17` (`KILL_DEADLINE`),
  `crates/sandbox-e2b/src/backend/screen_resize.rs:129-143` (the resize
  run), and `crates/sandbox-e2b/src/process/_tests_/split_run_tests.rs`.
- **Reason:** The E2B process transport is outside the InstaBox screens
  change whose review found the gap.

- **Terms:**
  - **Split collection:** `collect_split`, the E2B transport that runs one
    process and collects its stdout and stderr apart until the process end
    or the deadline. `run_split` calls it.
  - **`deadline_at`:** the original deadline that a caller sends with a
    resize during screen initialization. It covers the credential lookup and
    the execution (`crates/sandbox-interface/src/screen_stack.rs:117`).
  - **`SendSignal`:** the envd call that sends a signal to a process. The
    kill of `kill_best_effort_by` sends it with the PID of the process
    (`crates/sandbox-e2b/src/process/connect_helpers.rs:162-167`).
- **Background:**
  - `collect_split` sets an absolute deadline from the relative deadline of
    the command (`split_run.rs:31-33`) and reads until that deadline
    (`:53-63`). When it saw no process end, it awaits `kill_best_effort`
    before it returns (`:106-108`).
  - `kill_best_effort` passes no completion deadline
    (`connect_helpers.rs:149-151`). So `kill_best_effort_by` gives the
    `SendSignal` call a fresh 3-second limit, `KILL_DEADLINE`, from the
    moment of the kill (`connect_helpers.rs:168-174`,
    `helper_run.rs:17`). A kill that fails or times out is only logged as
    `e2b_process_kill_unconfirmed` (`connect_helpers.rs:175`), so no result
    depends on it.
  - So a collected run that reaches its deadline can return up to 3 seconds
    after it. `run_split` serves the collected process run
    (`crates/sandbox-e2b/src/backend/process_run.rs:12-41`), the helper runs
    of screen ensure and discovery
    (`crates/sandbox-e2b/src/backend/screen_stack.rs:94-119`), and the
    resize (`crates/sandbox-e2b/src/backend/screen_resize.rs:129-143`).
  - With `deadline_at`, the resize gives the split collection a deadline
    that ends at about `deadline_at` or earlier. `remaining` takes the time
    left less the 3-second allowance
    (`crates/sandbox-e2b/src/backend/screen_resize.rs:152-158`), the resize
    reads it just before the run (`:125-128`), and the deadline of the split
    collection is that budget, at most 15 seconds, plus the allowance
    (`:170-183`). So a resize with `deadline_at` can return up to 3 seconds
    after it.
  - The E2B stream already follows the decision in force on this order: it
    stores the outcome before it waits for the kill
    (`crates/sandbox-e2b/src/process/stream_run.rs:111-119`). The first
    entry of `plans/follow-ups/docs-miss-decisions-in-force.md` gives that
    rule: "A stalled kill cannot delay the outcome. [...] Holding the
    terminal outcome until cleanup ends was rejected, because a stalled kill
    could then delay the outcome past the absolute deadline."
  - The split tests answer every `SendSignal` at once
    (`crates/sandbox-e2b/src/process/_tests_/split_run_tests.rs:111-113`,
    for example), so no test holds the kill. `split_run_tests.rs` has 291 of
    the 300 lines that `cargo xtask rust-file-length-lint` allows.
  - E2B already keeps a kill inside a deadline in another collector.
    `run_helper_before` ends the execution `KILL_DEADLINE` before the
    completion deadline (`crates/sandbox-e2b/src/process/helper_run.rs:82-107`),
    and its collector then kills with that completion deadline as the limit
    of the kill (`crates/sandbox-e2b/src/process/connect_helpers.rs:141-143`).
    `kill_best_effort_by`, which takes that limit, is private to
    `connect_helpers.rs` (`:153`).
- **Problem:** After its deadline, the E2B split collection waits up to
  3 more seconds for a kill before it returns. So a bounded call, such as a
  resize with `deadline_at`, can return up to 3 seconds late.
- **Impact if no action:** A caller that enforces the initialization
  deadline can time out before it learns whether the resize may still run.
  The same delay reaches every E2B collected run.
- **Root question:** How does an E2B collected run return its result by its
  absolute deadline when the kill after that deadline is slow?
- **Options:**
  - **A.** Return the result before the kill. Spawn the kill as a task, as
    the stream sends its outcome before its kill. Effort: Small.
    - Add a test with a `SendSignal` that never replies, which expects the
      result by the deadline, as
      `deadline_outcome_and_eof_precede_stalled_kill_cleanup`
      (`crates/sandbox-e2b/src/process/_tests_/stream_run/cleanup_tests.rs:86`)
      does for the stream. Put it in a new file, because
      `split_run_tests.rs` has only 9 lines left under the lint.
    - Cost: the call returns before the kill ends, and the split tests that
      expect a `SendSignal` call must wait for the spawned kill.
  - **B.** Keep the kill inside the deadline: end the read 3 seconds before
    the deadline, and give the kill the deadline as its completion deadline
    through `kill_best_effort_by`, as `run_helper_before` and its collector
    already do. Effort: Small.
    - `kill_best_effort_by` is private to `connect_helpers.rs`, so B makes it
      visible to `split_run.rs`.
    - Cost: each collected run loses up to 3 seconds of its budget, and a
      slow kill still ends at the deadline with no confirmation.
  - **C.** Enforce `deadline_at` in the resize only. Effort: Small.
    - Cost: every other collected run keeps the late result.
- **Left out:**
  - A shorter `KILL_DEADLINE`. Even a short kill extends a call that has
    already expired.
- **Wider fix:** A. No collected result then waits for its kill, as no stream
  outcome does today.
- **Previous examples:** The E2B stream already sends its outcome before its
  kill, and `plans/follow-ups/docs-miss-decisions-in-force.md` records the
  history of that rule.
  `plans/follow-ups/instabox-process-result-waits-for-cleanup.md` and
  `plans/follow-ups/boat-process-result-waits-for-cleanup.md` record the
  same class in InstaBox and Boat.
- **Related:**
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: the same
    class in InstaBox, where the result waits for the cleanup requests.
    Neither item waits for the other.
  - `plans/follow-ups/boat-process-result-waits-for-cleanup.md`: the same
    class in Boat. Neither item waits for the other.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: the same rule. Its
    first entry records it for streams, and A here applies it to the
    collected run. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`: the same
    lines, `split_run.rs:106-108`, where the transport kills the supervisor
    at its deadline. Its option B sends `SIGTERM` first and waits a short
    time before `SIGKILL`. Under A here, that sequence runs after the result.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: a weaker link,
    the same function, `collect_split`. Its option C stores one completion
    value where the collector sets `exited` and `exit_code` today
    (`split_run.rs:84-88`), and A here moves the kill after the result. The
    changes do not conflict. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`: the same
    kill (`split_run.rs:106-108`). That item cites it as the evidence that a
    resize without a deadline that reaches its transport deadline returns
    `ScreenViewportResizeUnconfirmed`: `run_split` returns `Ok` with no exit
    code. A here sends that kill after the result, so that result stays, and
    the evidence there must then say that the kill follows the result.
    Neither item waits for the other.
- **Recommendation:** A. It follows the rule that the E2B stream already
  keeps, and it changes no result.
- **Action:** fix after merge, apply A, because the E2B process transport is
  outside the InstaBox screens change whose review found the gap.
