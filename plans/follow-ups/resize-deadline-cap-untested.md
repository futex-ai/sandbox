# Resize deadline cap untested in Boat and E2B

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  review round 1, a problem outside the scope that the check of finding 5
  found for Boat. The E2B part was found the same day, when this item was
  written. Corrected the same day after a fresh check of the item: E2B caps
  only its resize process, not its whole call.
- **Location:** `crates/sandbox-boat/src/backend/screens.rs:141-152`,
  `crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs:29-67`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:110-128`, `:152-158`, and
  `:170-186`,
  `crates/sandbox-e2b/src/backend/_tests_/screen_stack/deadline_tests.rs:35-70`
  and `:171-177`, `crates/sandbox-instabox/src/backend/screens.rs:98-111`,
  and `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs`.
- **Reason:** The tests and the fix are in Boat, E2B, and the shared crate,
  outside the InstaBox screens change that found the gap.

- **Terms:**
  - **Helper budget:** the time that the resize supervisor gives the
    template helper. The adapter sends it in milliseconds as an argument of
    the supervisor.
  - **Process deadline:** the transport deadline of the resize process. It
    is the helper budget plus the 3-second termination allowance, which the
    adapter keeps for the stop of the helper.
  - **Deadline cap:** the rule that a resize whose `deadline_at` is more
    than 18 seconds away gets an 18-second process deadline, with a
    15-second helper budget.
  - **Shared resize module:**
    `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs`. It
    holds the capability decoder, the supervisor arguments, and the outcome
    rule of a resize, but no budget.
- **Background:**
  - Boat, E2B, and InstaBox each keep their own copy of the same cap at the
    resize process. With `deadline_at`, the process deadline is the time
    left, at most 18 seconds, and the helper budget is that deadline less
    the 3-second allowance. When less than 1 ms is left for the helper at
    the start of the call, the adapter returns `BackendUnavailable` before
    any provider request.
  - The adapters measure the time left at different points:
    - Boat and InstaBox measure it once, at the start of the call. Their
      process deadline is also the deadline of the whole call, with the
      access read and the staging. So that deadline is at most 18 seconds
      away. Only the cleanup after it adds time.
    - E2B bounds its credential read only by the time left less the
      allowance (`crates/sandbox-e2b/src/backend/screen_resize.rs:110-121`).
      It then measures the time left again (`:125-128`), and only the
      process gets the cap. So with a deadline 60 seconds away, an E2B resize
      can take almost 60 seconds in total. The interface lets the deadline
      cover both the credential lookup and the execution
      (`crates/sandbox-interface/src/screen_stack.rs:117`), so this
      difference breaks no requirement.
  - Boat: `resize` caps the time left at `COMMAND_TIMEOUT` plus
    `TERMINATION_ALLOWANCE`
    (`crates/sandbox-boat/src/backend/screens.rs:143`), which are 15 and
    3 seconds (`:24-25`). It subtracts the allowance to get the helper
    budget (`:148-152`).
  - E2B: `remaining` subtracts the 3-second allowance from the time left
    (`crates/sandbox-e2b/src/backend/screen_resize.rs:152-158`). `command`
    caps the result at `MAX_EXECUTION`, 15 seconds (`:15`, `:171`), and sets
    the process deadline to that budget plus the allowance (`:182`).
  - InstaBox: `resize` uses the rule of Boat
    (`crates/sandbox-instabox/src/backend/screens.rs:98-111`). The same
    `match` also chooses the access policy: `ReadyOnly` with a deadline, and
    `WakeOnUse` without one (`:98-107`). Fix round 1 of the InstaBox screens
    on 4 December 2026 added the test
    `screen_resize_caps_a_later_deadline_at_eighteen_seconds`
    (`crates/sandbox-instabox/tests/instabox_control/screen_resize_deadline_tests.rs:57-75`).
    It sends a deadline 60 seconds away. It expects a `timeout_ms` of 18,000
    and a helper budget of `15000` in the process manifest that the fake
    server records. With the cap removed in that fix round, the adapter sent
    a `timeout_ms` of 59,999, and the test failed.
  - Boat tests send a resize deadline only twice: 13 seconds away in
    `screen_resize_uses_the_exact_viewport_and_supervises_both_deadline_modes`
    (`crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs:29-67`,
    the deadline at `:43`), and 1 second in the past (`:72`). That test
    accepts any process deadline up to 13,000 ms (`:66`).
  - E2B tests send a resize deadline 18 seconds away
    (`crates/sandbox-e2b/src/backend/_tests_/screen_stack/deadline_tests.rs:175`),
    4 seconds away
    (`crates/sandbox-e2b/tests/support/resize_supervisor.rs:206`), and
    1 second in the past (`deadline_tests.rs:27`). The budget test
    `initialization_uses_read_only_credentials_and_reserves_termination_time`
    (`deadline_tests.rs:35-70`) accepts any helper budget from 1 to 15,000 ms
    (`:47`). At 18 seconds, the time left less the allowance is already
    below 15 seconds, so the cap does not change the budget.
  - The shared screen probe sends no deadline
    (`crates/sandbox-interface/src/conformance_screens.rs:46`).
- **Problem:** No Boat or E2B test sends a resize deadline later than 18
  seconds. So a change that removes the cap of either adapter passes every
  test of that adapter.
- **Impact if no action:** A change can let the resize helper of Boat or
  E2B run until a late deadline, far beyond its 15-second budget, and no
  test shows it.
- **Root question:** How does the default gate fail when a Boat or E2B
  resize stops capping a later deadline at 18 seconds?
- **Options:**
  - **A.** Add a test like the InstaBox one to each adapter. Send a deadline
    60 seconds away, and expect a process deadline of exactly 18 seconds and
    a helper budget of exactly 15,000 ms. Effort: Small.
    - Boat: `screen_resize_tests.rs` has 284 of the 300 lines that
      `cargo xtask rust-file-length-lint` allows. So add the case as a third
      resize of the test at `screen_resize_tests.rs:29-67`, which already
      reads each manifest, or put the test in a new file.
    - E2B: add the test to `deadline_tests.rs`, which has 189 lines.
    - Cost: the three adapters keep their own copies of the rule.
  - **B.** Move the cap into the shared resize module, with unit tests of a
    deadline below the cap, a deadline above the cap, and an expired
    deadline. Effort: Medium.
    - One function takes the time left and gives the helper budget and the
      process deadline, or nothing when less than 1 ms is left for the
      helper. It also gives the budget without a deadline that Boat and
      InstaBox use: a 15-second process deadline with a 12-second helper
      budget.
    - Each adapter calls the function where it measures the time left
      today, so no result changes. Boat and InstaBox call it at the start of
      the call, and E2B calls it after its credential read
      (`crates/sandbox-e2b/src/backend/screen_resize.rs:125-128`). The
      function gives only the process budget, so the E2B credential read
      keeps its own bound.
    - In InstaBox, the `match` at `screens.rs:98-107` also chooses the access
      policy. B keeps that choice in the `match` and takes only the budget
      from the shared function.
    - E2B uses the function only for a resize with a deadline. Its resize
      without a deadline runs the helper directly with a 15-second transport
      deadline (`crates/sandbox-e2b/src/backend/screen_resize.rs:185`), as
      `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`
      describes.
    - Add the adapter tests of A, so that each call site keeps a check.
    - Cost: a new public item of the shared crate, and a change of three
      adapters with the same results.
- **Left out:**
  - A case in the shared screen probe. The probe cannot see the budget that
    an adapter sends, and a check of elapsed time would be slow and
    unstable.
  - Change nothing. It fails the goal.
  Only two approaches remain, because the rule either stays in each adapter
  or moves to the shared crate, and each needs a test at each call site.
- **Wider fix:** B. One rule with one unit test then serves the three
  adapters, so no copy of the rule can drift, and each call site keeps a
  test of the cap.
- **Previous examples:** Fix round 1 of the InstaBox screens added the
  InstaBox test of the cap on 4 December 2026. Commit `62ace00` of
  1 December 2026 moved the supervisor arguments, the exit classification,
  and the acknowledgment check of the Boat resize into the shared resize
  module, and kept the deadlines in Boat.
- **Related:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    Boat function, `resize`, and the same shared module. Its option B sends
    the budget that is left with `release` and changes
    `supervisor_arguments`. B here moves the cap into that module.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: the same E2B
    function, `command`, and the same shared module. Its option C moves E2B
    onto the shared supervisor and codec, and keeps the E2B deadlines in
    E2B. B here moves the E2B cap into the shared module. Whichever item
    lands second keeps the change of the other. Neither item waits for the
    other.
  - `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`: the same
    E2B budget rule. Its option C runs every E2B resize under the
    supervisor, with the 15-second total of Boat and InstaBox for a resize
    without a deadline. Then E2B can take the shared function of B here in
    both modes. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`: a weaker
    link, the same E2B function, `command`
    (`crates/sandbox-e2b/src/backend/screen_resize.rs:170-183`). Its option C
    sends the helper budget after the start, and B here computes that
    budget in the shared module. The changes do not conflict, and neither
    item waits for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    Boat function, `resize`, and the same test file. Its option A changes
    the process entry that `resize` calls, and B here changes its budget
    lines. Both items add Boat resize tests, and
    `crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs` has 16
    lines left under the file-length lint. Whichever item lands second keeps
    the change of the other and checks that count. Neither item waits for
    the other.
- **Recommendation:** B. It removes the three copies of the cap and tests it
  once, and the adapter tests of A still cover each call.
- **Action:** fix after merge, apply B, because the tests and the change are
  in Boat, E2B, and the shared crate, outside the InstaBox screens change
  that found the gap.
