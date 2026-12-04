# InstaBox TLS tests run on wall time

- **Severity:** Low. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1, finding 6.
  This item holds the wider fix of the finding check, a virtual clock in the
  shared TLS fixture, which the final call split off. It is option C here.
- **Location:** `crates/sandbox-instabox/tests/instabox_control/support/fixture.rs:80-103`
  (`Fixture::transport` and `Fixture::backend`),
  `crates/sandbox-instabox/tests/instabox_control/runtime_timing_tests.rs:14-32`
  (`ManualClock`),
  `crates/sandbox-instabox/tests/instabox_control/image_prepare_tests.rs`
  (`image_preparation_writes_files_before_running_ordered_capture_wrappers`),
  `crates/sandbox-instabox/tests/instabox_control/runtime_transport_tests.rs:192`,
  `crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:39-57`
  (`with_virtual_time` and `with_virtual_time_and_idle_timeout`), and
  `crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:77-111`
  (`FixedClockTransport` and `hold_time`).
- **Reason:** The direct fix already pauses the clock in the one test that
  needed it, and this wider fix changes the shared fixture of every InstaBox
  TLS test.

- **Terms:**
  - **TLS fixture:** `Fixture` in
    `crates/sandbox-instabox/tests/instabox_control/support/fixture.rs`. It
    runs a fake InstaBox server on a local TLS socket. `Fixture::backend`
    builds the backend over the production HTTPS client.
  - **Paused clock:** tokio's virtual time, from `tokio::time::pause` or
    `#[tokio::test(start_paused = true)]`. It jumps to the next timer when
    every task waits.
  - **`ManualClock`:** a test helper in `runtime_timing_tests.rs:14-32`. It
    pauses the clock and keeps one task yielding, so the clock does not jump
    while the test waits on a socket. Time moves only when the test calls
    `tokio::time::advance`.
  - **Clock keeper:** Boat's `FixedClockTransport` in
    `crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:77-101`.
    It wraps the HTTPS transport and holds the paused clock with
    `hold_time` (`:103-111`) while a request uses the socket.
- **Background:**
  - The InstaBox integration tests under
    `crates/sandbox-instabox/tests/instabox_control/` use the TLS fixture:
    196 `#[tokio::test]` tests in 42 files. They run on real time. A test
    that checks a budget must pause the clock itself.
  - A process budget starts before the machine read and the bootstrap
    (`prepare` in `crates/sandbox-instabox/src/process/execution.rs:56-60`).
    A streaming request sends the remaining budget in whole seconds, rounded
    up (`crates/sandbox-instabox/src/transport/runtime.rs:171-173`).
  - Review round 1 of the image-preparation branch found that
    `image_preparation_writes_files_before_running_ordered_capture_wrappers`
    ran on real time and expected every streaming request to send exactly
    300 seconds. A delay of just over one second before the attach makes a
    correct request send 299 seconds. So the test could fail on a loaded CI
    runner while preparation works.
  - The direct fix of 4 December 2026 pauses the clock with
    `ManualClock::pause()` before the preparation in that test. It keeps the
    exact assertions.
  - Other InstaBox TLS tests also pause the clock inside the test.
    `ManualClock::pause()` runs in `image_phase_failure_tests.rs:153`,
    `runtime_http_timing_tests.rs:40` and `:132`, and the tests of
    `runtime_timing_tests.rs`, after a fixture event.
    `runtime_transport_tests.rs:192` pauses the clock with its own inline
    keeper. Nothing makes a new test do the same.
  - Boat uses its clock keeper in two helpers of `resumable_fixture.rs`.
    `with_virtual_time` (`:39-43`) wraps only the control transport, and
    every Boat test with `start_paused = true` uses it.
    `with_virtual_time_and_idle_timeout` (`:45-57`) also wraps the runtime
    transport.
  - The only callers of `with_virtual_time_and_idle_timeout` are the three
    tests of `crates/sandbox-boat/tests/boat_control/access_gate_ordering_tests.rs`
    (`:29`, `:42`, `:76`). They run under plain `#[tokio::test]`, and they
    call `time::pause()` and `time::resume()` around one step (`:64-70`,
    `:101-118`).
  - The keeper holds the clock only while a request runs or a stream opens.
    `FixedClockTransport::attach` drops it when the stream is open
    (`resumable_fixture.rs:94-100`), so it does not hold time while a test
    reads an open stream. Boat reads its streams after `time::resume()`.
  - `InstaboxSandboxBackend::with_runtime_transport`
    (`crates/sandbox-instabox/src/backend/configured.rs:42-46`) takes the
    control API and the runtime transport as injected values.
    `Fixture::backend` gives one `ReqwestInstaboxHttpTransport` to both: to
    `ReqwestInstaboxControlApi::with_transport` and as the runtime transport.
  - So a clock keeper can wrap that one transport. It must implement
    `InstaboxHttpTransport` (`crates/sandbox-instabox/src/transport/http.rs:42`)
    and `InstaboxRuntimeTransport`
    (`crates/sandbox-instabox/src/transport/runtime.rs:129`).
- **Problem:** The InstaBox TLS tests run on real time. A budget check passes
  reliably only when its test pauses the clock itself, and nothing makes a
  new test do so. The image order test missed this until review round 1 of
  the image-preparation branch.
- **Impact if no action:** A future budget test can flake on a slow CI host,
  or pass while its budget logic is wrong.
- **Root question:** On which clock must the InstaBox TLS integration tests
  run, so that no result depends on host speed?
- **Options:**
  - **A.** Keep the fixture on real time. Each test that checks a budget
    pauses the clock with `ManualClock`, as the direct fix does. Effort:
    Small.
    - Cost: nothing stops a new budget check on real time.
  - **B.** Add an opt-in paused-clock variant of the fixture for the tests
    that need it. It uses a clock keeper and `start_paused`. Effort: Medium.
    - Cost: the other tests keep real time, so their budgets still count
      real TLS time. The stream risk of C applies to the tests of the
      variant too.
  - **C.** Make virtual time the default of the TLS fixture. Effort: Large.
    - Wrap the fixture's HTTPS transport in a clock keeper, as Boat's
      `FixedClockTransport` does, for both the control API and the runtime
      transport.
    - Run every TLS test with `#[tokio::test(start_paused = true)]`.
    - Keep `ManualClock` only where a test must hold time while it waits on
      a fixture event. Otherwise use `tokio::time::advance` under the keeper.
    - Convert the tests that pause the clock today, including the inline
      keeper of `runtime_transport_tests.rs:192`.
    - Cost: a check of all 196 tests in the 42 files under
      `crates/sandbox-instabox/tests/instabox_control/`. Each new test adds
      to that check.
    - Risk: the InstaBox process and image tests read SSE streams while the
      clock is paused. A keeper like Boat's drops its hold when the stream
      opens, so timers can then fire early while a test waits on the open
      stream. C needs a keeper that lives as long as each stream, or those
      tests must resume the clock before they read, as Boat's tests do.
- **Left out:**
  - Accept a range of timeouts. It loosens an assertion, which a test fix
    must not do, and it keeps the wall-time dependence.
  - `start_paused` without a clock keeper. Timers fire early while the
    runtime waits on the fixture sockets.
  - An in-memory transport instead of TLS sockets. The fixture exists to
    test the production HTTPS client. The process unit tests already use a
    mocked transport
    (`crates/sandbox-instabox/src/process/_tests_/timing_support.rs`).
- **Wider fix:** C. With virtual time as the default of the fixture, no
  InstaBox TLS test can put real time into a budget.
- **Previous examples:**
  - Boat commit `0481d53` of 29 November 2026 replaced two timing-sensitive
    TLS tests with paused-clock unit tests.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md` records the
    same cause in the Boat terminal harness.
  - `plans/follow-ups/e2b-wire-test-short-poll-deadlines.md` records polling
    deadlines on real time in the E2B wire tests.
- **Related:**
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: the same
    cause in the Boat terminal harness. Its option C makes virtual time the
    default there with the same clock keeper. The fixes stay separate,
    because the two adapters have separate test fixtures. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: the same
    finding check of 4 December 2026 found both. That item adds a unit test
    in the paused-clock process fixture. Under option C here, a TLS test can
    also check the budget start. Neither item waits for the other.
  - `plans/follow-ups/e2b-wire-test-short-poll-deadlines.md`: the same
    cause in the E2B wire tests, deadlines on real time. The fixes stay
    separate, because the two adapters have separate test fixtures. Neither
    item waits for the other.
  - `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: a weaker
    link, the same kind of cause, real time that decides a test result.
    That item covers the real-UID recorder fixture, so the fixes stay
    separate. Neither item waits for the other.
  - `plans/follow-ups/instabox-quiet-stream-needs-provider-keepalive.md`: its
    option B needs a test of a quiet stream past 35 seconds on virtual time,
    with a keeper that lives as long as the stream. Option C here must provide
    that keeper. Neither item waits for the other.
  - `plans/follow-ups/manual-clock-boundary-checks-never-fail.md`: the same
    helper, `ManualClock`. Its option B adds pending-check methods to
    `ManualClock`, so that a check that a call is still pending can fail. If
    C here lands first, those methods move to the clock helper that C keeps.
    Neither item waits for the other.
- **Recommendation:** C. It removes wall time from every InstaBox TLS test,
  so the class cannot recur. Boat's clock keeper shows the design for
  requests, and C must extend it to open streams.
- **Action:** fix after merge, apply C, because the direct fix already covers
  the one test that failed, and C changes the shared fixture of every
  InstaBox TLS test.
