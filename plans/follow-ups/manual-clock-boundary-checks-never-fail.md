# Pending checks after a clock advance never fail

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 2, finding 7. It
  holds the wider fix of that finding, its option E, which the branch split
  off, and four problems outside the scope that the review found in other
  tests. The branch fixed the check of finding 7 with option A of the
  finding.
- **Location:** `crates/sandbox-instabox/tests/instabox_control/runtime_timing_tests.rs:14-37`
  (`ManualClock`),
  `crates/sandbox-instabox/tests/instabox_control/ingress_timing_tests.rs:40-42`
  and `:115-116`,
  `crates/sandbox-instabox/src/process/_tests_/timing_tests.rs:85-86` and
  `:143-147`, `crates/sandbox-instabox/src/process/_tests_/timing_support.rs`
  (the paused-clock process fixture), and
  `crates/sandbox-instabox/tests/instabox_control/terminal_budget_tests.rs`
  (`terminal_inspect_succeeds_and_abandons_staging_when_cleanup_times_out`,
  the fixed check).
- **Reason:** The four checks are older than the branch that found them, and
  that branch did not change them.

- **Terms:**
  - **Paused clock:** the virtual time of Tokio, from `tokio::time::pause`
    or `#[tokio::test(start_paused = true)]`. Time moves only through
    `tokio::time::advance`, or by auto-advance to the next timer when no
    task can run.
  - **`ManualClock`:** a test helper in `runtime_timing_tests.rs`. It pauses
    the clock and keeps one task yielding, so that the clock does not
    auto-advance while a test waits on a TLS socket. Its method
    `allow_auto_advance` stops that task, so the clock can auto-advance
    again.
  - **Pending check:** a check that a timed call is still pending after the
    test moved the clock forward, for example to just before a deadline. A
    boundary check pairs a pending check just before a deadline with a check
    that the call finished just after it.
- **Background:**
  - The workspace uses Tokio 1.54.1 (`Cargo.lock`). `tokio::time::advance`
    moves the clock and fires each timer that expired. The task that such a
    timer wakes goes into the run queue. `advance` then yields once, and the
    scheduler polls the test body again before that task.
  - So a check of `!task.is_finished()` directly after `advance` runs before
    the woken task can finish. It passes also when a timer under test fired
    during that advance and ended the call. It cannot show that a timer
    fires too early.
  - Review finding 7 of 5 December 2026 found this check in
    `terminal_inspect_succeeds_and_abandons_staging_when_cleanup_times_out`
    (`crates/sandbox-instabox/tests/instabox_control/terminal_budget_tests.rs`).
    The test advanced the clock by 4,999 milliseconds and then checked
    `!caller.is_finished()`.
  - The branch fixed that test with auto-advanced paused time:
    - It added `ManualClock::allow_auto_advance` and calls it after the fake
      server holds the cleanup request.
    - A `tokio::select!` with `biased` fails the test when the call returns
      before a `sleep` of 4,999 milliseconds ends.
    - A `timeout` of 2 milliseconds then requires the result just after the
      5-second limit.
    - The test now polls the call in the test task, not in a spawned task.
      Its comment says that this lets the clock resume before the abandon
      task that the call spawns can run.
  - The same pattern stays in four pending checks:
    - `ingress_timing_tests.rs:40-42`, in
      `ingress_waits_for_a_foreign_lease_then_reads_its_record`: `advance` of
      999 milliseconds, then `!pending.is_finished()`, 1 millisecond before
      the next poll of the lease. It is a boundary check.
    - `ingress_timing_tests.rs:115-116`, in
      `ingress_does_not_publish_after_its_lease_window`: `advance` of
      31 seconds while the fake server holds a reply, then
      `!pending.is_finished()` with the message "reply escaped the hold".
    - `crates/sandbox-instabox/src/process/_tests_/timing_tests.rs:85-86`,
      in `workload_output_resets_idle_while_the_release_reply_is_held`:
      `advance` of 1 second after output reset the 3-second idle timer, then
      `!pending.is_finished()`, 2 seconds before the idle cutoff.
    - `timing_tests.rs:143-147`, in `idle_at_the_original_cutoff`: `advance`
      of 3,999 milliseconds, then `!pending.is_finished()` with the message
      "the stream must remain pending just before the idle cutoff". It is a
      boundary check.
  - The two ingress tests use `ManualClock` over the TLS fixture. The
    process tests run with `#[tokio::test(start_paused = true)]`, so they
    already auto-advance. They are a unit test module of the library, so
    they cannot use `ManualClock`, which is in the integration test target.
  - Under auto-advance, the clock jumps to the next timer while a task waits
    on a socket. So the fixed test allows auto-advance only after the fake
    server holds the request under test.
- **Problem:** Four pending checks in the InstaBox tests check
  `!task.is_finished()` directly after `tokio::time::advance`. Each passes
  also when a timer under test ends the call during that advance, so none
  of them can find a timer that fires too early.
- **Impact if no action:** A change that makes one of these timers fire too
  early passes the tests. New tests can copy the pattern.
- **Root question:** How do the InstaBox timing tests prove that a call is
  still pending at a given time on a paused clock?
- **Options:**
  - **A.** Fix each check in place, as the branch fixed the check of
    finding 7. Effort: Small.
    - Race the call against a `sleep` until the checked time, under
      auto-advanced paused time, with `tokio::select!` and `biased`. For a
      boundary check, then require the result with a short `timeout` after
      the deadline.
    - In the ingress tests, call `ManualClock::allow_auto_advance` first, at
      a point where no socket read is pending. Decide for each test whether
      the call must run in the test task, as in the fixed test.
    - Cost: four copies of the same pattern, and a new test can still use
      the old one.
  - **B.** Add one pending-check method to `ManualClock`
    (`runtime_timing_tests.rs:14`) that moves the clock by a given time and
    fails when the call finishes before that time. Add one method that
    requires the call to finish within a given time. Use them in every
    pending check and boundary check. Effort: Small.
    - The methods can wrap the pattern of A.
    - The process unit tests cannot reach `ManualClock`, so they need a copy
      of the methods in `crates/sandbox-instabox/src/process/_tests_/timing_support.rs`.
    - Move the fixed check of `terminal_budget_tests.rs` onto the methods
      too.
    - Cost: one pair of helpers in each of the two test targets.
- **Left out:**
  - A lint or a test that fails on `is_finished()` directly after
    `advance`. It is a new check, which only the user can add. It also
    finds the pattern without giving the right one, which B gives.
  - Remove the four checks. It weakens tests, and each test needs its
    pending check to show its timer.
- **Wider fix:** B. Shared methods make the pending check that can fail the
  usual way to write it.
- **Previous examples:**
  - Review finding 7 of branch `calummoore/instabox-terminal-budgets-8jhk`,
    5 December 2026: the check in
    `terminal_inspect_succeeds_and_abandons_staging_when_cleanup_times_out`,
    which that branch fixed.
- **Related:**
  - `plans/follow-ups/instabox-tls-tests-read-wall-time.md`: the same
    helper, `ManualClock`. Its option C moves the TLS fixture to virtual
    time and keeps `ManualClock` only where a test must hold time while it
    waits on a fixture event. If C lands first, put the methods of B here on
    the clock helper that C keeps. Neither item waits for the other.
  - `plans/follow-ups/instabox-ingress-publish-window-not-carried.md`: the
    same test. That item counts on
    `ingress_does_not_publish_after_its_lease_window` to guard the publish
    window, and the pending check of that test at
    `ingress_timing_tests.rs:115-116` cannot fail. A or B here makes it
    able to fail. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: the same
    two process tests. Its option D changes the checks of the helper actions
    in `workload_output_resets_idle_while_the_release_reply_is_held` and in
    `idle_at_the_original_cutoff`, and A or B here changes their pending
    checks. Whichever change lands second keeps the other. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: a weaker
    link, the same test fixtures. Its option A adds a test to the
    paused-clock process fixture, and its option B pauses the TLS fixture
    with `ManualClock`. A new pending check there should use the methods of
    B here. Neither item waits for the other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: a weaker link,
    the same test. Its option B copies
    `workload_output_resets_idle_while_the_release_reply_is_held` into Boat,
    with the pending check at `timing_tests.rs:85-86`. Copy the fixed form.
    Neither item waits for the other.
- **Recommendation:** B. Shared methods give every pending check the form
  that can fail, so new tests do not copy the old one.
- **Action:** fix after merge, apply B, because the four checks are older
  than the branch that found them, and that branch did not change them.
