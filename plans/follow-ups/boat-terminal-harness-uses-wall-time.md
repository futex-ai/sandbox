# Terminal fake-server tests run on wall time

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #22, wider fix F of review
  finding 13 of round 3, from its finding check of 2026-11-29. The lane
  merged into `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-boat/tests/boat_control/support/terminal_fixture.rs:59`,
  `crates/sandbox-boat/tests/boat_control/support/terminal_fixture.rs:74`,
  `crates/sandbox-boat/tests/boat_control/support/fixture.rs:28`,
  `crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:77`,
  `crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:103`,
  `crates/sandbox-boat/tests/boat_control/terminal_state_tests.rs:113`.
- **Reason:** The direct fix already moved both budget checks to
  paused-clock unit tests, and this wider fix changes the fixture of every
  terminal integration test.

- **Terms:**
  - **Terminal harness:** the `run` function and the `terminal_test!` macro
    in `terminal_fixture.rs:59-83`. They run the Boat terminal integration
    tests against the fake Boat server over local TLS.
  - **Paused clock:** tokio's virtual time under
    `#[tokio::test(start_paused = true)]`. It jumps to the next timer when
    every task waits.
  - **Clock keeper:** `FixedClockTransport` in `resumable_fixture.rs:77-101`.
    It wraps the HTTPS transport and holds the paused clock with
    `hold_time()` (`resumable_fixture.rs:103-111`) while a request uses the
    socket.
- **Background:**
  - Boat terminal operations decide by these budgets:
    - the 30-second command budget
      (`crates/sandbox-boat/src/backend/terminals.rs:31`)
    - the 10-second identity-read limit
      (`crates/sandbox-boat/src/backend/terminal_record.rs:15`)
    - the 5-second read allowance and the 100-millisecond return reserve
      (`crates/sandbox-boat/src/backend/terminal_output.rs:20-21`)
    - the 3-second termination reserve
      (`crates/sandbox-boat/src/runtime/configured/terminals.rs:29`)
  - The review of 2026-11-29 found two HTTPS output tests whose result
    depended on machine speed. The first test advanced a fake clock by
    1,950 ms after the access had already used real time. So it still passed
    with the reserve removed, whenever the access took 50 ms of real time.
    The second test used a real 2-second poll budget.
  - Commit `0481d53` of 2026-11-29 applied the in-crate option of the
    finding check. It replaced both tests with paused-clock unit tests in
    `crates/sandbox-boat/src/backend/_tests_/terminal_output_tests.rs`.
  - Two budget checks stay in the harness:
    - The case
      `terminal_identity_checks_the_record_during_reads_and_inspection`
      (`crates/sandbox-boat/tests/boat_control/terminal_state_tests.rs:23-115`)
      asserts at `:113` that the identity helper gets a `timeoutSeconds`
      value from 1 to 7. That window is the 10-second identity limit less the
      3-second reserve, measured on real time.
    - The fake terminal route checks the input budget on every input call.
      The budget must be at most 27,000 milliseconds and less than the
      `timeoutSeconds` of the call
      (`crates/sandbox-boat/tests/boat_control/support/terminal_routes.rs:80-83`).
  - The terminal harness still runs 19 `terminal_test!` cases in five files:
    `crates/sandbox-boat/tests/boat_control/terminal_capture_tests.rs` (lines
    14, 25, and 64), `terminal_input_tests.rs`, `terminal_lifecycle_tests.rs`,
    `terminal_output_tests.rs`, and `terminal_state_tests.rs`. Each runs
    under `#[tokio::test]` with real time and a 30-second outer timeout
    (`terminal_fixture.rs:64`, `:76`). The fake server answers over real TLS
    sockets (`fixture.rs:28-60`).
  - Commit `0481d53` also added `BoatSandboxBackend::with_trusted_runtime`
    (`crates/sandbox-boat/src/backend/configured.rs:48-62`) and removed the
    child-process `SSL_CERT_FILE` re-exec. `BoatSandboxBackend::new`
    delegates to it. So a test can now build a terminal backend over an
    injected transport.
  - The resumable tests already do this: `with_virtual_time_and_idle_timeout`
    builds a terminal-capable backend over the clock keeper
    (`resumable_fixture.rs:45-57`).
- **Problem:** The terminal harness runs on real time. Its identity budget
  check accepts a 7-second window, and its input budget check reads a budget
  that real time shortens. A new budget check there can pass or fail by
  machine speed, as the two removed tests did.
- **Impact if no action:** A future terminal test can flake on a slow CI
  host, or pass while its budget logic is wrong.
- **Root question:** On which clock must the Boat terminal integration tests
  run, so that no result depends on machine speed?
- **Options:**
  - **A.** Keep the harness on real time. Put each new budget check in the
    paused-clock unit tests, where the `testing` skill puts logic and
    decisions. Nothing stops a new budget test in the harness. Effort: Small.
  - **B.** Add an opt-in paused-clock variant of the harness for the tests
    that need it. It uses the clock keeper and `start_paused`. The other
    tests keep real time, so their budgets still count real TLS time.
    Effort: Medium.
  - **C.** Make virtual time the default of the terminal harness. The
    finding check recorded it as the wider fix. Effort: Medium.
    - Move `FixedClockTransport` and `hold_time` from `resumable_fixture.rs`
      to a shared support module.
    - Build each terminal fixture with `with_trusted_runtime` over the clock
      keeper.
    - Run every `terminal_test!` case under `start_paused`.
    - Keep `BoatSandboxBackend::new` delegating to `with_trusted_runtime`, so
      that the production path keeps its terminal coverage.
    - With virtual time, the case at `terminal_state_tests.rs:113` can
      assert one exact `timeoutSeconds` value instead of a window.
    - Cost: a change to the terminal fixture and a check of each of the 19
      cases. Each new harness case adds to that check.
- **Left out:**
  - Raise the waits or the timeouts of the tests: it raises a test time
    limit, which only the user can choose. It also keeps the wall-time
    dependence.
  - A clock seam in production code: tokio's paused clock already is the
    seam. The only obstacle is real socket I/O, which the clock keeper
    handles.
  - An in-memory transport behind the fixture: C gives the same result for
    less work. The transport needs the same constructor. It also needs an
    in-memory copy of the fake server's timed reply segments, which wait for
    test events (`crates/sandbox-boat/tests/boat_control/support/wire.rs:111-121`).
- **Wider fix:** C. With virtual time as the default of the harness, no
  terminal integration test can put real time into a budget.
- **Previous examples:** The removed tests
  `terminal_output_keeps_the_termination_and_return_reserves_after_access`
  and `terminal_output_waits_for_transcript_growth`, replaced in commit
  `0481d53`. `crates/sandbox-boat/tests/boat_control/access_gate_budget_tests.rs:53`
  pauses the clock inside one test instead.
  `plans/follow-ups/e2b-wire-test-short-poll-deadlines.md` records the same
  cause in E2B tests: polling deadlines on real time.
- **Related:**
  - `plans/follow-ups/e2b-wire-test-short-poll-deadlines.md`: the same cause
    in the E2B wire tests, polling deadlines on real time. The fixes are
    separate, because the two adapters have separate test harnesses.
    Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    its fake-server regression test runs in this harness and uses the fake
    server's `runtime.files`
    (`crates/sandbox-boat/tests/boat_control/support/runtime_state.rs:44`).
    Under option C here, that test runs on virtual time. If C lands first,
    write that test for virtual time.
  - `plans/follow-ups/terminal-input-limit-tests-use-the-constant.md`: its
    option A adds a case that sends 4 MiB of input through the Boat adapter
    in `crates/sandbox-boat/tests/boat_control/terminal_input_tests.rs`. That
    case runs in this harness, so it adds one case to the check of option C
    here. Neither item waits for the other.
  - `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: the same kind
    of cause, real time that decides a test result. That item covers the
    real-UID recorder fixture, not this harness, so the fixes stay separate.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-tls-tests-read-wall-time.md`: the same cause in
    the InstaBox TLS fixture. Its option C makes virtual time the default
    there with a clock keeper like `FixedClockTransport`. The fixes stay
    separate, because the two adapters have separate test fixtures. Neither
    item waits for the other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: a weaker
    link, the same test file, `terminal_lifecycle_tests.rs`, and the same
    terminal budgets. Neither item waits for the other.
- **Recommendation:** C. It removes wall time from the whole terminal
  harness, so the class cannot recur. The constructor and the clock keeper
  that it needs already exist.
- **Action:** fix after merge, apply C, because only one wide real-time
  window stays in the harness, and C changes the whole harness.
