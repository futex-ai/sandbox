# Boat process results wait for their cleanup

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  review round 2, a problem outside the scope that the finding check of
  finding 6 found.
- **Location:**
  - Code: `crates/sandbox-boat/src/process/stream.rs:26-58` (the worker of
    `events`), `crates/sandbox-boat/src/process/cleanup.rs:12-67`
    (`Reader::run` and `stop_outer`),
    `crates/sandbox-boat/src/process/launch.rs:63-72`
    (`LaunchLease::cleanup`),
    `crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`
    (`Attempt::cleanup`), and
    `crates/sandbox-boat/src/backend/screens.rs:137-174` (`resize`).
  - Tests that A changes, under `crates/sandbox-boat/tests/boat_control/`
    unless the path says otherwise: `screen_resize_tests.rs`,
    `runtime_fault_tests.rs`, `runtime_tests.rs`, `image_scrub_tests.rs`,
    and `crates/sandbox-boat/src/process/_tests_/timing_tests.rs`.
- **Reason:** The Boat process path is outside the InstaBox screens change
  whose review found the gap.

- **Terms:**
  - **`deadline_at`:** the original deadline that a caller sends with a
    resize during screen initialization. It covers the credential lookup and
    the execution (`crates/sandbox-interface/src/screen_stack.rs:117`).
  - **`release`:** the trusted runner action that lets the waiting runner
    start the workload. The Boat reader sends it right after the `attached`
    frame of the first attach (`crates/sandbox-boat/src/process/reader.rs:147-165`).
  - **Cleanup request:** one action after the run: the trusted `terminate`,
    `ack`, or `clean` through `Attempt::cleanup`, or the stop of the outer
    provider command through `stop_outer`. Each has its own 2-second limit
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`,
    `cleanup.rs:57-67`).
  - **Staging sender:** the sender of the queue of up to 32 events between
    the reader and the worker of the stream (`staged`, `stream.rs:22` and
    `:33`). The worker passes the staged events to the consumer until the
    reader drops this sender (`:43-48`).
  - **Prefix:** the bounded part of the output event that overflowed its
    limit. The reader keeps it apart (`reader.rs:135-137`), and the stream
    sends it just before the final outcome (`stream.rs:105-111`).
- **Background:**
  - The worker of the Boat process stream spawns `Reader::run`
    (`stream.rs:42`), passes the staged events on, and sends the final
    outcome only after `Reader::run` returns (`:49-56`).
  - `Reader::run` reads the run and then runs the cleanup before it returns
    the outcome (`cleanup.rs:12-55`):
    - Before `release`, it runs `LaunchLease::cleanup`, which sends
      `terminate` when the launch was opening, and then `clean`
      (`launch.rs:63-72`). It then stops the outer provider command when the
      consumer is still open and no process end was seen (`cleanup.rs:14-23`).
    - After `release`, it sends nothing for a dropped call with no PID
      (`cleanup.rs:24-30`). Otherwise it sends `terminate` and stops the
      outer command when no process end was seen, or it sends `ack`
      (`:31-47`). It then sends `clean` after a `Completed` outcome or a
      confirmed action (`:48-50`).
    So the outcome can come up to about 6 seconds after the end of the run:
    three cleanup requests of 2 seconds each.
  - Every Boat process call uses this stream: the streaming call, the
    collected run, and read-only exec
    (`crates/sandbox-boat/src/process/collected.rs:43` and `:91`).
  - A Boat resize with `deadline_at` has at most 18 seconds in total
    (`crates/sandbox-boat/src/backend/screens.rs:141-147`), so its result can
    arrive up to about 6 seconds after `deadline_at`. The preparation does
    not add to that: it runs inside the deadline of the call
    (`crates/sandbox-boat/src/process/execution.rs:76-79`).
  - A decision in force rejects this order. The first entry of
    `plans/follow-ups/docs-miss-decisions-in-force.md` gives its text for the
    docs, which do not hold it yet: "A stalled kill cannot delay the outcome.
    [...] Holding the terminal outcome until cleanup ends was rejected,
    because a stalled kill could then delay the outcome past the absolute
    deadline."
  - E2B follows that rule. Its stream stores the outcome before it waits for
    the kill (`crates/sandbox-e2b/src/process/stream_run.rs:111-119`), and
    the test `deadline_outcome_and_eof_precede_stalled_kill_cleanup`
    (`crates/sandbox-e2b/src/process/_tests_/stream_run/cleanup_tests.rs:86`)
    pins it. The InstaBox stream copies this Boat stream, and
    `plans/follow-ups/instabox-process-result-waits-for-cleanup.md` records
    the same order there, with paused-clock probes that got the result of an
    18-second resize at 19.002 and 20.004 seconds.
  - These tests read the cleanup actions, or the staging that `clean`
    removes, right after the result. The Boat fake server removes the
    staging of an attempt on `clean`
    (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:129-133`).
    - `crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs`:
      `screen_resize_keeps_its_fence_when_cleanup_cannot_be_confirmed`
      (`:255-270`, the check at `:267-269`)
    - `crates/sandbox-boat/tests/boat_control/runtime_fault_tests.rs`:
      `malformed_completion_and_offsets_never_report_completed` (`:13-72`,
      the check at `:62-70`) and
      `independent_overflow_keeps_only_the_prefix_and_observed_end_prevents_kill`
      (`:108-137`, the check at `:128-136`)
    - `crates/sandbox-boat/tests/boat_control/runtime_tests.rs`:
      `streaming_delivers_exact_binary_channels_before_exit_and_keeps_child_pid`
      (`:53-129`, the check at `:128`) and
      `collected_accepts_output_above_sync_limits_and_stateless_keeps_combined_order`
      (`:131-192`, the staging check at `:191`)
    - `crates/sandbox-boat/tests/boat_control/image_scrub_tests.rs`:
      `image_preparation_measures_after_verification_and_gates_every_helper`
      (`:21-112`), which checks the order of the `supervise` and `clean` of
      each image phase (`:37-44`)
    - `crates/sandbox-boat/src/process/_tests_/timing_tests.rs`:
      `silence_before_start_expires_idle_and_stops_the_outer_launcher`
      (`:13-40`, the check at `:29-39`) and
      `expiry_after_decoded_child_exit_is_transport_failure_without_a_child_kill`
      (`:42-71`, the check at `:63-70`)
    - Some of these checks expect that no `terminate` ran: the checks at
      `runtime_fault_tests.rs:69` and `:128-136`, at `runtime_tests.rs:128`,
      and at `timing_tests.rs:63-70`.
    - Each new test of that kind adds work to A.
- **Problem:** The Boat stream sends its final outcome only after up to three
  cleanup requests of 2 seconds each. So a Boat resize with `deadline_at` can
  return up to about 6 seconds after that deadline.
- **Impact if no action:** A caller that enforces the initialization
  deadline can time out before it learns whether the resize may still run.
  The same delay reaches every Boat process call.
- **Root question:** How does each bounded Boat process call return its
  result by its absolute deadline when its cleanup requests are slow?
- **Options:**
  - **A.** Publish the outcome before any cleanup, as option D of
    `plans/follow-ups/instabox-process-result-waits-for-cleanup.md` does for
    InstaBox. Effort: Medium.
    - In `Reader::run`, first drop the staging sender, and send the outcome
      and the prefix. Then run the cleanup in the reader task.
    - Today the worker gets the outcome only from `reader_task.await`
      (`stream.rs:49-56`). So A also changes the worker. The reader sends the
      outcome and the prefix to it through a channel, for example a oneshot,
      before its cleanup. The worker sends them on when the staged events
      end.
    - Add a paused-clock test with a held `terminate` reply after `release`
      and before `release`. Each expects the result by the deadline.
    - Change each test of **Background** that reads the cleanup right after
      the result, so that it first waits for the `cleaned` or `terminated`
      signal of the fixture. A check that no `terminate` ran passes whether
      or not a later cleanup runs. So it must first wait for the end of the
      cleanup, for example for the `cleaned` signal after `ack` and `clean`.
    - Cost: each Boat process call returns before its cleanup ends, so that
      cleanup can overlap the next call of the caller, and a caller that
      stops its runtime right after the result can cut it.
  - **B.** Give each bounded attempt one completion deadline for the run and
    the delivery of the result, and pass the unfinished cleanup to a worker
    that owns the attempt. Effort: Medium.
    - Cost: a stalled cleanup request can still hold a failure result until
      that deadline.
  - **C.** Enforce the deadline at the screen API only. On expiry, return
    the result that the resize has, and let the worker finish the cleanup.
    Effort: Small.
    - Cost: every other Boat process call keeps the late result.
- **Left out:**
  - Shorten the limit of each cleanup request. Even a short request extends
    a call that has already expired.
  - A cleanup reserve inside the 18-second total. A is better on every
    point, because it needs no reserve.
- **Wider fix:** A. No result then waits for a cleanup request, in every Boat
  process call.
- **Previous examples:** `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`
  records the same order in the InstaBox copy of this stream.
- **Related:**
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: the same
    cause in the InstaBox copy of this stream. Option D there is A here.
    Neither item waits for the other.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: the same cause. Its
    first entry records the stream rule that this order breaks. A here makes
    the Boat stream follow it. Neither item waits for the other.
  - `plans/follow-ups/e2b-collected-run-waits-for-kill.md`: the same class in
    the E2B collected run, which waits for its kill after the deadline.
    Neither item waits for the other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: the same reader.
    Its option B changes the release wait, its option D changes the drop
    path of `Reader::run`, and A here changes the order of `Reader::run`.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    function, `Reader::run`. Its option A passes a launch result through
    `Terminal`, and A here sends `Terminal` before the cleanup. The reader
    knows the launch result before the cleanup, so the changes do not
    conflict. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    cleanup in `Reader::run` (`cleanup.rs:32-39`), the same `LaunchLease`,
    and the same Boat `resize`. Its options B and D change what the
    `terminate` of that cleanup stops, and its option D must keep
    `terminate` inside the 2-second `Attempt::cleanup` (`attempt.rs:148-157`).
    A here sends the result before that cleanup, so a longer stop no longer
    delays the result. Whichever item lands second keeps the change of the
    other. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same function,
    `Attempt::cleanup` of Boat (`attempt.rs:148-157`), which both
    **Location** lines cite. Its options give reconciliation a longer limit
    and keep 2 seconds for `clean`. A here runs the cleanup requests of a
    process call after the result, so their limits no longer delay it.
    Neither item waits for the other.
- **Recommendation:** A. It follows the recorded stream rule and the E2B
  design, and it removes every wait for cleanup after the result is known.
- **Action:** fix after merge, apply A, because the Boat process path is
  outside the InstaBox screens change whose review found the gap.
