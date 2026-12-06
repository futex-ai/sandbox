# InstaBox process results wait for their cleanup

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  review round 2, finding 6 and its finding check. Option D comes from that
  check. The final call of fix round 2 kept D for after the merge. The
  options keep the letters of the finding and its check, so they are not in
  effort order. Corrected the same day after a fresh check of the item: the
  root question and the wider fix now name the process calls only. Updated
  2026-12-05, from branch `calummoore/instabox-terminal-budgets-8jhk`,
  review round 1. A design call of 5 December 2026 on that branch raised
  `CLEANUP_TIMEOUT` from 2 to 5 seconds. So the worst delay of a result
  after a stalled cleanup grew from up to 4 to up to 10 seconds. Review
  finding 1 of that branch, Medium and Rare, found that delay, and the
  branch deferred it to option D here. Finding 3 of the same review updated
  the values of this item. Updated 2026-12-05, from branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 58:
  the sentence on file reads and writes, after file results again waited
  for a bounded `clean` inside their budget.
- **Location:**
  - Code: `crates/sandbox-instabox/src/process/stream.rs:76-107` (the worker
    of `events`), `crates/sandbox-instabox/src/process/cleanup.rs:9-40`
    (`Reader::run` and `cleanup_released`),
    `crates/sandbox-instabox/src/process/launch.rs:79-101`
    (`LaunchLease::cleanup`),
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:113-122` (the
    abandon of a failed bootstrap in `Attempt::prepare`), `:37`
    (`CLEANUP_TIMEOUT`), `:246-252` (`bounded_cleanup`), and `:280-290`
    (`AbandonAttempt`), and
    `crates/sandbox-instabox/src/backend/screens.rs:93-138` (`resize`).
  - Docs: `crates/sandbox-instabox/README.md:276-278`, the sentence on the
    late result in the screens bullet.
  - Tests that D changes, all under
    `crates/sandbox-instabox/tests/instabox_control/` unless the path says
    otherwise: `runtime_process_tests.rs`, `runtime_fault_tests.rs`,
    `runtime_timing_tests.rs`, `runtime_transport_tests.rs`,
    `runtime_bundle_tests.rs`, `screen_resize_tests.rs`,
    `file_fault_tests.rs`, `terminal_access_tests.rs`, and
    `crates/sandbox-instabox/src/process/_tests_/timing_tests.rs`.
- **Reason:** The bug is Medium and Rare, and D changes the shared InstaBox
  stream of every process call.

- **Terms:**
  - **`deadline_at`:** the original deadline that a caller sends with a
    resize during screen initialization. It covers the credential lookup and
    the execution (`crates/sandbox-interface/src/screen_stack.rs:117`).
  - **`release`:** the trusted runner action that lets the waiting runner
    start the workload. The adapter sends it after the first attach is live
    (`crates/sandbox-instabox/src/process/reader.rs:152-159`).
  - **Launch result:** the private proof of whether the workload could have
    started (`LaunchResult`, `crates/sandbox-instabox/src/process/stream.rs:20-28`).
    The resize reads it to choose between a typed error and
    `ScreenViewportResizeUnconfirmed`.
  - **Cleanup request:** one trusted action after the run, such as
    `terminate`, `ack`, `clean`, or `abandon`. Each has its own 5-second
    limit, `CLEANUP_TIMEOUT`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37`), through
    `bounded_cleanup` (`:246-252`).
  - **Staging sender:** the sender of the queue of up to 32 events between
    the reader and the worker of the stream (`staged`, `stream.rs:72` and
    `:83`). The worker passes the staged events to the consumer until the
    reader drops this sender (`:93-98`).
  - **Prefix:** the bounded part of the output event that overflowed its
    limit. The reader keeps it apart (`reader.rs:138-141`), and the stream
    sends it just before the final event (`stream.rs:154-156`).
  - **Exec pool:** the one InstaBox pool of exec and file requests across
    every machine that the API key reaches. It holds 32 requests on Free, 64
    on Pro, and 256 on Builder and above (`docs/instabox-runtime.md:135-139`).
    Each cleanup request uses a slot of it.
- **Background:**
  - The worker of the process stream spawns `Reader::run` (`stream.rs:92`),
    passes the staged events on, and sends the final result only after
    `Reader::run` returns (`:99-106`).
  - `Reader::run` reads the run and then runs the cleanup before it returns
    the result (`cleanup.rs:9-22`):
    - Before `release`, `LaunchLease::cleanup` sends `terminate` when the
      launch was opening, and then `clean` (`launch.rs:79-83` and
      `:96-101`).
    - After `release`, `cleanup_released` sends nothing for a dropped call
      with no PID (`cleanup.rs:26-28`). Otherwise it sends `ack` when the
      process end was seen, or `terminate`, unless the reader already
      acknowledged the end. It then sends `clean` after a confirmed action
      or a `Completed` outcome (`cleanup.rs:29-39`).
  - `Attempt::prepare` also awaits the `abandon` of a failed or expired
    bootstrap before it returns its error
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:117-119`). Its
    armed guard, `AbandonAttempt`, can spawn that abandon instead
    (`:280-290`).
  - So each cleanup request can add up to 5 seconds after the end of the
    run. `Reader::run` waits for up to two cleanup requests before the final
    result, so a stalled cleanup can delay the result by up to 10 seconds.
    One `abandon` of a failed bootstrap can add up to 5 seconds. A resize
    with `deadline_at` has at most 18 seconds in total
    (`screens.rs:98-107`), but its result can arrive after `deadline_at`.
    The result of a call does not depend on the result of its cleanup.
  - The 5-second limit comes from a design call of 5 December 2026 on
    branch `calummoore/instabox-terminal-budgets-8jhk`. In the live run of
    4 December 2026, each cleanup exec took 1.86 to 2.00 seconds, and one
    cleanup was cut at the 2-second limit of that day. So a cleanup request
    takes about 2 seconds also when nothing stalls.
  - The likelihood is Rare, as review finding 1 of that branch graded it. A
    result comes after the deadline only when the run ends within a few
    seconds of its deadline, for example when a resize helper hangs. Then,
    even without a stall, `terminate` and `clean` delay the result by about
    4 seconds.
  - The finding check of 4 December 2026 ran four paused-clock probes
    against the local TLS fixture, each with an 18-second deadline, under
    the 2-second limit of that day:
    - a `terminate` held for 1 second after `release` returned
      `ScreenViewportResizeUnconfirmed` at 19.002 seconds
    - a `terminate` that got no reply returned it at 20.004 seconds
    - a `terminate` held for 1 second before `release` returned
      `BackendUnavailable` at 19.002 seconds
    - an `abandon` of an expired bootstrap held for 1 second returned
      `BackendUnavailable` at 19.002 seconds
  - Nobody ran the probes again under the 5-second limit. The code sends no
    `clean` after a `terminate` without a reply, so that probe now gives its
    result at about 23 seconds. Two slow cleanup requests, such as
    `terminate` and `clean` before `release`, can give it at about 28
    seconds.
  - The scope of this item is the calls whose request carries a deadline:
    the process calls, with a `deadline` (for example
    `crates/sandbox-interface/src/process_run.rs:107-108`) or the `timeout`
    of read-only exec (`crates/sandbox-interface/src/read_only.rs:102-104`),
    and the resize, which runs on the process stream. Two other kinds of call
    stay out of the scope:
    - File reads and writes also await a bounded `clean` before they
      return. The spawned task of `read` in
      `crates/sandbox-instabox/src/files/read.rs` and of `write` in
      `crates/sandbox-instabox/src/files/write.rs` runs it before it sends
      the result. The transfer and writer work ends `CLEANUP_TIMEOUT`,
      5 seconds, before the 300-second `FILE_BUDGET` deadline (`WORK_BUDGET`
      in `crates/sandbox-instabox/src/files/attempt.rs`). So a read, and a
      write that its writer confirms, run `clean` inside that budget. A
      write that first needs `reconcile-resolved` or `reconcile` can return
      up to 5 seconds later. A write that `reconcile` does not settle
      returns `FileWriteUnconfirmed` with no `clean`, because a later
      reconciliation needs its staging. Their requests carry no deadline
      (`crates/sandbox-interface/src/backend_files.rs:7-31`), so that wait
      breaks no deadline. A write also uses the result of its
      `reconcile-resolved` or its `reconcile` before it returns (`resolve`
      and `reconcile` in `write.rs`).
    - Terminal calls already end their `clean` at their completion deadline
      (`AbandonAttempt::clean`,
      `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs:137-147`).
    - The abandon of a failed bootstrap in `Attempt::prepare` serves file and
      terminal calls too (`crates/sandbox-instabox/src/files/attempt.rs:32`,
      `crates/sandbox-instabox/src/terminal/attempt.rs:84`). D changes it for
      every caller.
  - A decision in force rejects the order of the process stream. The first
    entry of `plans/follow-ups/docs-miss-decisions-in-force.md` gives its
    text for the docs, which do not hold it yet: "A stalled kill cannot delay
    the outcome. [...] Holding the terminal outcome until cleanup ends was
    rejected, because a stalled kill could then delay the outcome past the
    absolute deadline."
  - E2B follows that rule. Its stream stores the outcome before it waits for
    the kill (`crates/sandbox-e2b/src/process/stream_run.rs:111-119`), and
    the test `deadline_outcome_and_eof_precede_stalled_kill_cleanup`
    (`crates/sandbox-e2b/src/process/_tests_/stream_run/cleanup_tests.rs:86`)
    pins it. The InstaBox stream copies the Boat stream, which has the same
    order as InstaBox.
  - The screens bullet under "Behaviour At The Boundary" in
    `crates/sandbox-instabox/README.md:276-278` states the late result as a
    current fact: "The cleanup after the run is not part of the total: each
    cleanup request has its own 5-second limit, so the result of a resize can
    arrive after its total."
  - These tests read the cleanup actions, or the attempt state that a
    cleanup request changes, right after the result. The fake server removes
    an attempt on `clean` or `abandon`
    (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:175-190`).
    A mark "after a failed preparation" shows a test of the abandon in
    `Attempt::prepare`. Every other test reads the cleanup after a process
    result.
    - `crates/sandbox-instabox/tests/instabox_control/runtime_process_tests.rs`:
      `exercise_processes_passes_on_the_local_tls_fake` (`:46-69`), and after
      a failed preparation,
      `boundary_refusal_abandons_the_attempt_before_any_caller_work` and
      `unexpected_login_profile_output_fails_before_the_supervisor_can_start`
      (`:182-198` and `:200-221`)
    - `crates/sandbox-instabox/tests/instabox_control/runtime_fault_tests.rs`:
      the helper `failure` (`:13-33`), which five tests call (`:89-116`),
      and `stdout_and_stderr_overflow_yield_only_their_bounded_prefix_before_the_outcome`
      (`:118-157`, the check at `:156`)
    - `crates/sandbox-instabox/tests/instabox_control/runtime_timing_tests.rs`:
      `absolute_deadline_expires_with_a_started_workload` and
      `absolute_expiry_after_child_exit_requires_transport_eof_for_completion`
      (`:59-81` and `:83-106`, the checks at `:80` and `:105`)
    - `crates/sandbox-instabox/tests/instabox_control/runtime_transport_tests.rs`,
      after a failed preparation:
      `full_quota_and_machine_not_running_after_the_gate_map_to_backend_unavailability`
      (`:62-84`)
    - `crates/sandbox-instabox/tests/instabox_control/runtime_bundle_tests.rs`:
      `contract_valid_process_argv_uses_verified_staged_bundle_when_base64_exceeds_stdin`
      (`:51-78`, the check at `:76`), and after a failed preparation, the
      helper `assert_abandoned` (`:150-155`), which
      `unverified_bundle_upload_abandons_before_supervision` calls right after
      the result (`:111-121`)
    - `crates/sandbox-instabox/tests/instabox_control/screen_resize_tests.rs`:
      `screen_resize_keeps_the_fence_when_cleanup_is_refused` (`:82-103`, the
      check at `:95-102`)
    - `crates/sandbox-instabox/tests/instabox_control/file_fault_tests.rs`,
      after a failed preparation:
      `boundary_refusal_returns_internal_and_abandons_file_attempts`
      (`:15-37`)
    - `crates/sandbox-instabox/tests/instabox_control/terminal_access_tests.rs`,
      after a failed preparation:
      `terminal_create_returns_internal_when_workload_boundary_refuses`
      (`:19-31`)
    - `crates/sandbox-instabox/src/process/_tests_/timing_tests.rs`:
      `workload_output_resets_idle_while_the_release_reply_is_held`
      (`:66-103`), and the helper `idle_at_the_original_cutoff` (`:139-163`),
      which two tests call (`:105-121` and `:123-137`)
    - Some of these checks expect that no `terminate` ran: each
      `failure(.., false)` (`runtime_fault_tests.rs:107-108` and `:115`), the
      check at `runtime_fault_tests.rs:156`, and the check at
      `runtime_timing_tests.rs:105`.
    - Each new test of that kind adds work to D.
  - The InstaBox `runtime_fault_tests.rs` has 292 and
    `runtime_process_tests.rs` has 284 of the 300 lines that
    `cargo xtask rust-file-length-lint` allows.
- **Problem:** The InstaBox process stream sends its final result only after
  up to two cleanup requests of the call, each with its own 5-second limit.
  So a stalled cleanup can delay the result by up to 10 seconds. Under the
  2-second limit of 4 December 2026, a probe of a resize with an 18-second
  deadline already got its result at 20.004 seconds.
- **Impact if no action:** A caller that enforces the initialization
  deadline can time out before it learns whether the resize may still run.
  The same delay reaches every InstaBox process call.
- **Root question:** How does each InstaBox process call, the resize
  included, return its result by its absolute deadline when its cleanup
  requests are slow, so that a resize with `deadline_at` returns by that
  deadline with its launch result?
- **Options:**
  - **A.** Enforce one absolute deadline at the screen API. On expiry, use
    the latest launch result, and let the worker finish the cleanup. Effort:
    Medium.
    - A also changes the stream. The stream carries the launch result only
      in its final event (`stream.rs:47`), and the worker sends that event
      only after `Reader::run` ends its cleanup (`stream.rs:99-106`). So at
      the expiry, the screen API has no launch result. The launch lease must
      also publish its state early, for example through a watch channel that
      the resize reads at the expiry.
    - Cost: completion logic in the screen adapter and a second path for the
      launch result in the stream. Every other process call keeps the late
      result.
  - **B.** Give each bounded runtime attempt one completion deadline that
    governs preparation, execution, and the delivery of the result. Pass the
    unfinished cleanup to the worker that owns the attempt. Effort: Medium.
    - Cost: it changes the shared InstaBox process path, and a stalled
      `terminate` can still hold a failure result until that deadline.
  - **C.** Give the resize its own trusted operation that owns the stop of
    the helper, and bound its reply with the caller's deadline. Effort:
    Large.
    - Cost: it changes the remote helper protocol and the local TLS fixture.
  - **D.** Publish the result before any cleanup, as E2B does and as the
    stream rule requires. Effort: Medium.
    - In `Reader::run`, first drop the staging sender, and send the
      completion and the prefix. Then run the cleanup in the reader task.
    - Today the worker gets the result only from `reader_task.await`
      (`stream.rs:99-106`). So D also changes the worker. The reader sends
      the completion and the prefix to it through a channel, for example a
      oneshot, before its cleanup. The worker sends them on when the staged
      events end.
    - In `Attempt::prepare`, let the armed `AbandonAttempt` guard spawn the
      abandon of a failed bootstrap, instead of awaiting it. This reaches
      every caller of `Attempt::prepare`: process, file, and terminal calls.
    - The reader computes the launch result before the cleanup, so D keeps
      it.
    - Add one paused-clock test with three cases: a held `terminate` reply
      after `release`, a held `terminate` reply before `release`, and a held
      `abandon` reply of an expired bootstrap. Each expects the result by
      the deadline. Put it in a new file, because of the line counts above.
    - Change each test of **Background** that reads the cleanup right after
      the result, so that it first waits for the `cleaned` or `terminated`
      signal of the fixture
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_state.rs:83-84`,
      or the `cleaned` signal of the unit fixture,
      `crates/sandbox-instabox/src/process/_tests_/timing_support.rs:88`).
      A check that no `terminate` ran passes also when a later `terminate`
      would run. So it must first wait for the end of the cleanup, for
      example for the `cleaned` signal after `ack` and `clean`.
    - Cost: each InstaBox process call, and each failed preparation of a
      file or terminal call, returns before its cleanup ends. That cleanup
      can share the exec pool with the next call of the caller, and a caller
      that stops its runtime right after the result can cut it.
- **Left out:**
  - Shorten the limit of each cleanup request, for example back to 2
    seconds. Even a short request extends a call that has already expired.
    Also, a live cleanup exec took up to 2.00 seconds, and one was cut at
    the 2-second limit.
  - Return `ScreenViewportResizeUnconfirmed` on every timeout. It discards
    the proof that the helper never started.
  - Put the result first only after an expiry. A call whose run ended in
    time still waits for its cleanup.
  - A cleanup reserve inside the 18-second total. D is better on every
    point, because it needs no reserve.
  - A documented allowance for a late result. It breaks the deadline of
    `deadline_at` and the recorded stream rule.
  - Send the result of file reads and writes before their `clean` too. Their
    requests carry no deadline, so no deadline needs it, and a write must
    still wait for the result of its `reconcile-resolved` or its
    `reconcile`. Also, a caller can stop its Tokio runtime right after the
    result, which cancels the `clean` and leaves the private staging.
    Commit `04e502f` of 5 December 2026 sent file results first for a short
    time, and review round 2 of branch
    `calummoore/instabox-sandbox-provider-egfl` found that leftover.
- **Wider fix:** D. No result of an InstaBox process call, the resize
  included, then waits for a cleanup request, and no failed preparation
  waits for its abandon. File and terminal calls stay out of the class, as
  **Background** says: file requests carry no deadline, and terminal calls
  already end their `clean` at their completion deadline. B keeps the wait
  and only bounds it.
- **Previous examples:** Commit `384f9bc` carries one completion deadline
  through the InstaBox terminal output read.
  `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md` records
  a related deadline problem on that path.
- **Related:**
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: the same cause. Its
    first entry records the stream rule that this order breaks. Its fix adds
    that rule to the streaming paragraph, which is now in
    `docs/sandbox-process-contract.md`, section "Streaming Events And
    Completion", where it replaces the sentence at `:81-83`. D here makes
    the InstaBox stream follow it. Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    shared wider fix. Its option E folds `LaunchLease` and `AbandonAttempt`
    into one owner that runs the cleanup of an attempt in its own task, and D
    here runs the cleanup after the result. If E lands first, D runs the
    cleanup through that owner. Whichever item lands second keeps the change
    of the other. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: a weaker link, the
    same limit, `CLEANUP_TIMEOUT` of `bounded_cleanup`. Its options give
    reconciliation a longer limit and keep the present limit for `clean`,
    5 seconds on InstaBox. Reconciliation runs only for file writes, so they
    add no delay to a process result. The design call of 5 December 2026
    already raised that limit from 2 to 5 seconds. So the late result here
    grew from up to 4 to up to 10 seconds after the end of the run. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: the
    same function, `bounded_cleanup`, with its `CLEANUP_TIMEOUT`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37` and
    `:246-252`), which both **Location** lines cite,
    and the same class: a deadline that a reply wait crosses. Its option B
    gives each helper request a reply limit apart from its execution limit,
    and it keeps time before the completion deadline of a terminal read for
    the cleanup of the attempt. D here takes the process cleanup out of the
    result, so a process call needs no such reserve. Neither item waits for
    the other.
  - `plans/follow-ups/boat-process-result-waits-for-cleanup.md`: the same
    cause in the Boat stream, which InstaBox copies. Its option A is D here.
    Neither item waits for the other.
  - `plans/follow-ups/e2b-collected-run-waits-for-kill.md`: the same class in
    the E2B collected run, which waits for its kill after the deadline.
    Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    README bullet and the same file, `cleanup.rs`. Its **Done when** rewrites
    the sentence on the stop of the helper, and the **Done when** here
    removes the sentence on the late result. The fixes are separate.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: the
    source of the cleanup exec times here. Option A there prints the time of
    each request of a live run, so the next run gives the time of each
    cleanup exec. Neither item waits for the other.
  - `plans/follow-ups/manual-clock-boundary-checks-never-fail.md`: the same
    two process tests. D here changes the checks of the helper actions in
    `workload_output_resets_idle_while_the_release_reply_is_held` and in
    `idle_at_the_original_cutoff`, and that item changes their pending
    checks. Whichever change lands second keeps the other. Neither item
    waits for the other.
- **Recommendation:** D. It matches the recorded stream rule and the tested
  E2B design, and it removes every wait for cleanup after the result of a
  process call is known.
- **Action:** fix after merge, apply D, because the bug is Medium and Rare,
  and D changes the shared InstaBox stream of every process call.
- **Done when:** The fix also removes the sentence of the screens bullet
  under "Behaviour At The Boundary" in `crates/sandbox-instabox/README.md`
  (`:276-278`) that says that each cleanup request has its own 5-second
  limit, so that the result of a resize can arrive after its total. After
  the fix, that bullet says that a resize returns its result within its
  total.
