# Process budget start before connection is untested

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1, a problem
  outside the scope that the finding check of finding 6 found.
- **Location:** `crates/sandbox-instabox/src/process/execution.rs:35-86`
  (`stream`), `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:129-144`
  (`Attempt::attach`),
  `crates/sandbox-instabox/src/process/_tests_/timing_support.rs` (`Fixture`
  and `Transport::exec`),
  `crates/sandbox-instabox/tests/instabox_control/runtime_timing_tests.rs:59-81`
  (`absolute_deadline_expires_with_a_started_workload`), and
  `docs/sandbox-process-contract.md:62`.
- **Reason:** `stream` in `execution.rs` is the same on the primary branch,
  so the branch that found the gap did not cause it.

- **Terms:**
  - **Process budget:** the absolute deadline of a process call. It is the
    `deadline` of `BackendStreamProcessRequest`, counted from the start of
    the call.
  - **Bootstrap exec:** the first exec of an attempt, from
    `Attempt::prepare`. It prepares the attempt and runs the boundary helper.
    It carries a small bundle inline on its stdin. A larger bundle goes
    through a staged upload after the exec
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:74`, `:101-104`).
  - **Attach:** the exec that reads the event log of the detached supervisor
    as a stream, `Attempt::attach`.
  - **Paused-clock process fixture:** `Fixture` in
    `crates/sandbox-instabox/src/process/_tests_/timing_support.rs`. It runs
    `stream_process` over a mocked runtime transport. The tests in
    `timing_tests.rs` use it with `#[tokio::test(start_paused = true)]`.
- **Background:**
  - `docs/sandbox-process-contract.md:62` says: "The absolute budget begins
    before sandbox connection."
  - `stream` in `crates/sandbox-instabox/src/process/execution.rs` takes the
    start time and sets the deadline first (`:40-44`). It then reads the
    machine with `open_runtime` (`:49-51`) and runs the bootstrap exec with
    `Attempt::prepare` (`:72-79`). So the time of the read and the bootstrap
    shortens the budget that the attach gets.
  - `Attempt::attach` sends the remaining budget, at most 600 seconds, as the
    `timeout` of its `RuntimeRequest` (`attempt.rs:129-144`). The transport
    sends it to InstaBox as `timeoutSeconds`, rounded up to whole seconds
    (`crates/sandbox-instabox/src/transport/runtime.rs:171-173`).
  - The only test in `runtime_timing_tests.rs` that expects
    `DeadlineExpired` is `absolute_deadline_expires_with_a_started_workload`
    (`:59-81`). It pauses the clock after the `Started` event and then
    advances 10 seconds. A change that started the budget at the attach
    would still pass it.
  - No test in `crates/sandbox-instabox/src/process/_tests_/timing_tests.rs`
    holds the bootstrap exec or checks the attach timeout.
  - The image test
    `image_preparation_writes_files_before_running_ordered_capture_wrappers`
    pauses the clock before the call and expects exactly 300 seconds. No
    time passes before the attach, so it cannot show the early start either.
  - The paused-clock process fixture can already hold one exec.
    `ReleaseReply` (`timing_support.rs:44-48`) holds the reply of the
    `release` exec until the test notifies it (`Transport::exec`, `:57-68`).
  - The bundle of the fixture is small, so it goes inline, and the bootstrap
    exec is the exec with stdin. The `exec` mock reads the bundle from that
    stdin (`:111-114`). The `stream` mock receives the
    attach `RuntimeRequest` (`:126-158`). `Fixture::stream` sends a
    30-second deadline (`:200-215`).
- **Problem:** No test checks that time spent before the attach shortens the
  process budget. A change that set the deadline at the attach would pass
  every test, and the contract rule would break unseen.
- **Impact if no action:** A later change can start the budget late. A
  process call could then run longer than its deadline by the time of the
  machine read and the bootstrap.
- **Root question:** How do the InstaBox tests show that the process budget
  starts before the sandbox connection, as the process contract requires?
- **Options:**
  - **A.** In `timing_support.rs`, hold the bootstrap exec, advance a known
    time, and release it. Assert that the attach `RuntimeRequest.timeout`
    equals the deadline minus that time. Effort: Small.
    - Example: hold the bootstrap, advance 7 seconds, and release it. The
      fixture's deadline is 30 seconds, so the attach timeout must be
      23 seconds.
    - Record the `timeout` of each request in the `stream` mock.
    - Cost: a hold for the exec with stdin in the mock, beside
      `ReleaseReply`. The test covers `stream` in `execution.rs`, which all
      three process modes share. It does not cover the TLS client, which
      rounds the timeout up to whole seconds.
  - **B.** Add the same check to `runtime_timing_tests.rs` over the TLS
    fixture. Pause the clock with `ManualClock`, hold the bootstrap reply of
    the fake server, advance whole seconds, release it, and check the
    `timeoutSeconds` of the captured attach request. Effort: Medium.
    - Cost: the request rounds up to whole seconds. The TLS fixture runs on
      real time outside the paused window.
  - **C.** Add a budget-start case to the shared conformance harness,
    `exercise_backend` in `crates/sandbox-interface/src/conformance.rs`, for
    every adapter. Effort: Large.
    - Cost: the fake of each adapter must delay its connection on request.
      It is a test for the class, so it needs the user.
- **Left out:**
  - Change nothing. It fails the goal, because the contract rule stays
    untested.
- **Wider fix:** C. One shared case would catch a late budget start in every
  adapter. It needs the user, because it is a test for the class.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/instabox-tls-tests-read-wall-time.md`: the same
    finding check of 4 December 2026 found both. Option B here runs over the
    TLS fixture, which option C there moves to virtual time. If that item
    lands first, write B for virtual time. Neither item waits for the other.
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`: a weaker link,
    the same function, `exercise_backend` in
    `crates/sandbox-interface/src/conformance.rs`. Its option C adds the argv
    boundary there, and option C here adds a budget-start case there. The
    changes do not conflict, and neither item waits for the other.
  - `plans/follow-ups/terminal-input-limit-tests-use-the-constant.md`: a
    weaker link, the same function, `exercise_backend`. Its option C adds the
    terminal input boundary to the terminal steps of that function, and
    option C here adds a budget-start case. The changes do not conflict, and
    neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same kind of gap: a budget rule with no test that can fail,
    there in the image scrub. Neither item waits for the other.
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: a weaker
    link, the same function, `exercise_backend`. Option C here adds a
    budget-start case to it, and options B and C there regroup it. Whichever
    change lands second keeps the cases of the other. Neither item waits for
    the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same function, `stream` in
    `crates/sandbox-instabox/src/process/execution.rs`. Its option B sends
    the budget that is left with the InstaBox `release`, so the helper's time
    then shrinks by the launch time. This item tests where the process budget
    starts. Neither item waits for the other.
- **Recommendation:** A. It checks the rule where the timing logic runs, on a
  paused clock, with one held exec.
- **Action:** fix after merge, apply A, because the code under test is the
  same on the primary branch, and no change of the image-preparation branch
  needs the test.
