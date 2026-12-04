# Screen ensure reserves only the idle timeout

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a new problem that the
  finding check of final review round 1 finding 4 found. Options C and D
  keep the letters of that check. Its other options covered restored
  terminal cleanup, which commit `f38453e` fixed.
- **Location:** `crates/sandbox-boat/src/backend/screens.rs:23`,
  `crates/sandbox-boat/src/backend/screens.rs:62`,
  `crates/sandbox-boat/src/backend/screens.rs:108-127`,
  `crates/sandbox-boat/src/process/execution.rs:40-47`,
  `crates/sandbox-boat/src/backend/access_gate.rs:24-43`,
  `docs/boat-runtime.md:121-131`.
- **Reason:** Each option that covers screen ensure changes the documented
  rule for which calls reserve more than the idle timeout, and no user
  decision covers that change.

- **Terms:**
  - **Idle timeout:** the validated Boat convention `idle_timeout_seconds`.
    Its default is 900 seconds, and its range is 1 to 2,592,000 seconds
    (`crates/sandbox-boat/README.md:68`).
  - **Reservation:** the time that a Boat sandbox must stay running for one
    call. The access gate sends it as `PATCH ttlSeconds`. Boat then stops the
    sandbox at its apply time plus that TTL.
  - **`ReservePolicy`:** the enum at `access_gate.rs:24-43` that selects a
    reservation: `Idle`, `Stream(duration)`, or `HelperDeadline`. Each
    policy reserves at least the idle timeout.
  - **Screen ensure:** `ensure_screen_stack` of `SandboxScreens`. Boat runs
    the configured template screen helper with the argument `ensure`
    (`screens.rs:57-68`).
- **Background:**
  - Screen ensure runs the helper with a 300-second budget, `ENSURE_TIMEOUT`
    (`screens.rs:23`, `screens.rs:62`). `run_helper` sends it through the
    collected-process path (`screens.rs:108-127`,
    `crates/sandbox-boat/src/process/collected.rs:43`).
  - The collected path reserves `ReservePolicy::Idle`
    (`execution.rs:44-45`). The streaming path reserves the full stream
    duration (`execution.rs:41-42`). Trusted maintenance reserves the
    helper's remaining time with `HelperDeadline`
    (`crates/sandbox-boat/src/runtime/configured.rs:161`,
    `crates/sandbox-boat/src/backend/terminal_operations.rs:100`).
  - `docs/boat-runtime.md:121-131` states the rule. Each `PATCH ttlSeconds`
    reserves at least the idle timeout, the remaining time reserved by this
    process, and the remaining time from Boat's `archiveAfter`. Streaming
    access also reserves the full stream duration. Trusted maintenance,
    including image scrub and restored terminal cleanup, also reserves the
    helper's remaining time. Screen ensure is an ordinary screen call under
    this rule. `crates/sandbox-boat/README.md:138-145` says the same.
  - Boat's auto-stop page,
    <https://docs.boat.dev/long-running-tasks/auto-stop.md>, which
    `docs/boat-adapter.md:112` links, says: "A sandbox with a 1 hour TTL
    stops one hour after it starts, even in the middle of your own commands."
    Commands in the sandbox do not move the deadline. Only a write such as
    `PATCH ttlSeconds` or a resume sets it.
  - The E2B adapter has the same rule. A stream connects with the greater of
    its deadline and the configured sandbox timeout, and other connection
    paths use the configured timeout
    (`docs/e2b-files-and-processes.md:76-80`). E2B screen ensure also has a
    300-second budget (`crates/sandbox-e2b/src/backend/screen_stack.rs:18`).
  - With the default idle timeout of 900 seconds, ensure cannot outlast its
    reservation. Only an idle timeout below the ensure run time, which is at
    most 300 seconds, shows the problem.
  - All options share two assumptions. One write at access reserves the time
    for the whole call, because the documented rule moves the deadline before
    the call runs. The adapter never turns auto-stop off, because Boat trials
    require auto-stop, and a trial refuses a null TTL with
    `trial_auto_stop_required` (`docs/boat-adapter.md:109-110`).
- **Problem:** Screen ensure has a 300-second budget, but it reserves only the
  idle timeout. When the idle timeout is shorter than the ensure run, Boat can
  stop the sandbox while the helper still runs.
- **Impact if no action:** On a deployment with a short idle timeout, Boat
  stops the sandbox during ensure. Ensure then fails, and the caller must
  resume the sandbox and call ensure again.
- **Root question:** How does screen ensure keep its Boat sandbox running
  until the helper ends or its 300-second budget ends?
- **Options:**
  - **A.** Change nothing, and record the limit in the screen section of
    `docs/boat-runtime.md`: ensure needs an idle timeout that is longer than
    the ensure run. The default of 900 seconds meets it. Effort: Small.
    Cost: a deployment with a short idle timeout can still lose ensure.
  - **B.** Reserve the ensure budget for screen ensure only. The ensure call
    reserves the larger of the idle timeout and its remaining time, as
    trusted maintenance does. Name screen ensure in the reservation rule of
    `docs/boat-runtime.md` and the crate README. Effort: Small. Cost: it
    changes the documented rule for one ordinary call. Collected processes
    and other ordinary calls keep the gap.
  - **C.** The gate reserves the larger of the idle timeout and the call's
    own remaining time for every gated call. `ReservePolicy::Idle` goes
    away. This also covers screen ensure and collected processes. Effort:
    Medium. Costs: it changes the documented rule for ordinary calls and
    departs from E2B parity. On a deployment with a short idle timeout, the
    sandbox stays up until the deadline of each call. It is blocked, because
    it changes a requirement in a protocol doc without a recorded user
    decision.
  - **D.** Set the minimum idle timeout to the longest call budget that is
    not a stream, 300 seconds. Effort: Medium. Costs: it is stricter
    validation, and it narrows the documented range. Deployments can no
    longer use a short idle timeout. The tests that use idle timeouts of 1,
    5, and 20 seconds must change. It is blocked, because it adds stricter
    validation.
- **Left out:**
  - A heartbeat that sends `PATCH` again while the helper runs. It breaks the
    documented rule that moves the deadline before the call runs, and it adds
    a background task and more provider calls.
  - Send `ttlSeconds: null` for the call, then restore the TTL. Boat trials
    refuse a null TTL (`docs/boat-adapter.md:109-110`), and a lost second
    `PATCH` leaves the sandbox with no auto-stop.
  - Limit the ensure budget to the idle timeout. It fails the goal, because
    ensure then cannot finish on a sandbox with a short idle timeout.
  - A helper in the sandbox that moves the deadline. Commands in the sandbox
    do not move Boat's deadline, and the workload holds no Boat key.
- **Wider fix:** C. It removes the class for every gated call, so no ordinary
  call can outlive its reservation.
- **Previous examples:** Restored terminal cleanup had the same gap. It had a
  300-second budget, but it reserved only the idle timeout. Commit `f38453e`
  gave it the `HelperDeadline` reservation, because the doc already named it
  as trusted maintenance.
- **Related:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    file, `crates/sandbox-boat/src/backend/screens.rs`. The fixes do not
    conflict.
  - `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`: the
    same code, the reservation in `access_gate.rs`. Its option B gives each
    long reservation a handle that a keeper renews. If the user chooses that
    option and option C here, design the two changes together.
  - `plans/follow-ups/boat-clock-ahead-shortens-reservations.md`: the same
    file, `access_gate.rs`, and the same reservation rule,
    `docs/boat-runtime.md:121-131`. Its option B changes how the adapter
    reads `archiveAfter`. Option C here changes what each gated call
    reserves. The fixes do not conflict.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    file, `access_gate.rs`. Its option B changes the `control_result` calls
    at `access_gate.rs:76` and `access_gate.rs:180`. The changes do not
    conflict.
  - `plans/follow-ups/boat-conformance-fake-ignores-process-cwd.md`: the same
    file, `crates/sandbox-boat/src/process/execution.rs`. That item reads the
    manifest `cwd` at `execution.rs:65`, and option C here changes the
    reservation at `execution.rs:40-47`. The fixes do not conflict.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: the same
    class in the E2B adapter, a long call that reserves only the configured
    timeout. Its option A changes the E2B rule at
    `docs/e2b-files-and-processes.md:79-80`, from which option C here
    departs. Answer the two items together, so that the two adapters keep
    one rule.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same
    reservation gap. Terminal close reserves only the idle timeout
    (`crates/sandbox-boat/src/backend/terminal_operations.rs:69`), and option
    A there lets a close wait up to about 26 seconds of its 30-second
    budget. Options C and D here also cover close. Neither item waits for
    the other.
  - `plans/follow-ups/boat-read-only-exec-extends-deadline.md`: the same
    policy choice in `execution.rs:40-47`. That item gives read-only exec no
    reservation, and this item changes the reservation of screen ensure.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/tests-miss-argv-forwarding.md`: a weaker link,
    the same file, `crates/sandbox-boat/src/process/collected.rs`. Its option
    D changes the request conversions there. The changes do not conflict.
  - `plans/follow-ups/screen-discovery-fallback-not-shared.md`: a weaker
    link, the same file, `crates/sandbox-boat/src/backend/screens.rs`. That
    item moves the discovery that ensure calls, with its decoder and its
    fallback, into one shared operation, and this item changes the deadline
    reservation of ensure. The changes do not conflict. Neither item waits
    for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: a weaker
    link, the same function, `execution::stream`
    (`crates/sandbox-boat/src/process/execution.rs:30-82`). Its option A adds
    a second entry beside that function for the private stream of a resize,
    and options B and C here change the reservation that the function
    chooses (`:40-47`). The new entry must keep that reservation. Whichever
    change lands second keeps the other. Neither item waits for the other.
- **Recommendation:** C. It gives every ordinary call its own deadline, as
  trusted maintenance already has. B is the smallest change that covers
  ensure alone.
- **Action:** ask the user, because C changes the documented rule in
  `docs/boat-runtime.md:121-131` for which calls reserve more than the idle
  timeout, and no user decision covers that change.
