# Input-limit tests take the limit from the constant

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 3
  finding 404 and its finding check of 2026-11-30. The review split the
  finding: A before the merge and B after it. The check confirmed the finding,
  added options C and D, and recommended B with A in one change.
- **Location:** `crates/sandbox-boat/tests/boat_control/terminal_input_tests.rs:242-258`,
  `crates/sandbox-e2b/src/backend/_tests_/terminal_exit_operations_tests.rs:25-59`,
  `crates/sandbox-boat/src/backend/terminal_operations.rs:27-31`,
  `crates/sandbox-e2b/src/backend/terminal_operations.rs:52-56`,
  `crates/sandbox-interface/src/constants.rs:31-32`.
- **Reason:** The source branch used both review fix rounds, so even the
  direct fix could not land before the merge.

- **Terms:**
  - **Provider access:** the first provider request of a call. Each adapter
    must refuse an oversized input before it.
  - **Fake Boat server:** the local TLS server under
    `crates/sandbox-boat/tests/boat_control/support/` that answers Boat API
    and trusted-runtime requests in tests.
  - **Terminal conformance probe:** the shared test code that adapter suites
    run against a backend. It is `exercise_terminals`
    (`crates/sandbox-interface/src/conformance_terminals.rs`) and the
    terminal steps of `exercise_backend`
    (`crates/sandbox-interface/src/conformance.rs:210-259`).
- **Background:**
  - The terminal contract says: "Terminal input is at most 4 MiB per write.
    Adapters refuse larger input with `InputTooLarge { limit }` before
    provider access. The refusal delivers nothing."
    (`docs/sandbox-terminal-screen-contract.md:12-13`).
  - The terminal input limit decision of 30 November 2026 chose one shared
    constant. `sandbox-interface` exports the 4 MiB limit. Both adapters
    refuse larger input before provider access, as they refuse an oversized
    argv, and E2B started to refuse it with that decision.
  - The reason of that decision: one code-owned bound stops a transfer chunk
    from becoming a public limit that differs by provider.
  - The constant is `TERMINAL_INPUT_MAX_BYTES = 4 * 1024 * 1024`
    (`crates/sandbox-interface/src/constants.rs:31-32`).
  - Boat checks `request.input.len() > TERMINAL_INPUT_MAX_BYTES`
    (`crates/sandbox-boat/src/backend/terminal_operations.rs:27-31`). E2B has
    its own copy of the check
    (`crates/sandbox-e2b/src/backend/terminal_operations.rs:52-56`). Both
    return `InputTooLarge { limit: TERMINAL_INPUT_MAX_BYTES }`.
  - Boat also has a compile-time check that the limit fits one protected
    chunk (`crates/sandbox-boat/src/runtime/configured/terminals.rs:26`). Its
    runtime client refuses an upload above 4 MiB
    (`crates/sandbox-boat/src/runtime/client.rs:128`).
  - The Boat test `terminal_input_size_bound_is_checked_before_provider_access`
    (`terminal_input_tests.rs:242-258`) sends `TERMINAL_INPUT_MAX_BYTES + 1`
    bytes. It expects `limit: TERMINAL_INPUT_MAX_BYTES` and no new request to
    the fake Boat server.
  - The E2B test `oversized_terminal_input_is_rejected_before_provider_access`
    (`terminal_exit_operations_tests.rs:25-59`) does the same through a mock
    that records sandbox access.
  - Only `terminal_input_delivers_and_acknowledges_the_full_limit`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_input_tests.rs:31-39`)
    delivers exactly 4 MiB. It calls the trusted helper directly with its own
    literal `INPUT_LIMIT` (`:9`), so it bypasses the adapter check.
  - `valid_sandbox_profile_name` (`constants.rs:12-23`) is a shared validator
    beside its constant. B follows that pattern.
- **Problem:** A change of the constant to 3 MiB passes both rejection tests.
  A change of `>` to `>=` in either adapter also passes them. No test sends
  4,194,304 bytes through an adapter.
- **Impact if no action:** Both adapters could reject valid input at the
  published limit while the test suite passes.
- **Root question:** How do the tests prove that both adapters enforce the
  published boundary?
- **Options:**
  - **A.** Submit 4,194,304 bytes and 4,194,305 bytes through each adapter.
    The first must reach the test transport. The second must return
    `InputTooLarge { limit: 4194304 }` before provider access. Effort: Small.
  - **B.** Give both adapters one shared input validator. Test the literal
    boundary there, and keep the adapter tests of the provider call order.
    Effort: Small.
    - B is one public function beside the constant, two call sites, and one
      literal boundary test. The request type does not change.
    - The review graded B Medium, because it read B as an expansion of the
      shared request API. The check graded it Small, because B adds one
      function and changes no request type.
  - **C.** Add the boundary to the terminal conformance probe. Each adapter
    that runs the probe then sends 4,194,304 bytes, which succeed, and
    4,194,305 bytes, which fail with `InputTooLarge { limit: 4194304 }`.
    Effort: Medium.
    - The interface test backend accepts all input today
      (`crates/sandbox-interface/tests/backend_conformance/alternate_capabilities.rs:97-99`),
      so it must enforce the limit.
    - The E2B conformance mock needs no change. Its `send_input` accepts any
      bytes and checks only the selector
      (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance_process.rs:68-73`).
    - Two Boat fake-server runs also run the probe: `exercise_terminals` at
      `crates/sandbox-boat/tests/boat_control/terminal_lifecycle_tests.rs:249`
      and `exercise_backend` at
      `crates/sandbox-boat/tests/boat_control/complete_conformance_tests.rs:26`.
    - Under C, both runs send 4 MiB through the fake Boat server. Its upload
      check allows exactly 4 MiB
      (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:73`).
      Nobody has run them with 4 MiB.
    - The live Boat probe (`crates/sandbox-boat/tests/live_boat/terminal_tests.rs:39`)
      then sends 4 MiB into a real PTY.
    - The probe cannot see provider access, so the adapter tests of that
      order stay.
    - As a wider fix, C is a test for the class, so it needs the user's
      approval.
  - **D.** Carry the input in a type that cannot hold more than 4 MiB. Its
    constructor returns `InputTooLarge`. Effort: Medium in this repository,
    and the consumer must change too.
    - Blocked: the refusal moves from the adapters to request construction.
      That changes the contract sentence that adapters refuse larger input.
    - Every caller of `BackendInputRequest`
      (`crates/sandbox-interface/src/backend_terminal.rs:73-82`) must change.
      Its `input` field is a plain `Vec<u8>` today.
- **Left out:** A check of the constant alone. It misses an adapter that
  rejects input equal to the limit, and a test of a copied constant protects
  nothing.
- **Wider fix:** B. A shared validator prevents the adapters from applying
  different comparisons. D is stronger, but it is blocked. C is a test for the
  class and needs the user.
- **Previous examples:**
  - The Agent37 adapter already tests the literal bound. Since commit
    `9e5748d` of 2 December 2026, its terminal input test checks that
    4,194,304 bytes pass the size check and that 4,194,305 bytes return
    `InputTooLarge { limit: 4_194_304 }`, both with no provider request
    (`crates/sandbox-agent37/tests/agent37_control/terminal_access_tests.rs:107-119`).
    Use it as the pattern for the Boat and E2B tests.
  - `oversized_terminal_transcript_limit_fails_before_provider_access`
    (`crates/sandbox-e2b/src/backend/_tests_/terminal_limit_tests.rs:15-52`)
    takes the oversized transcript limit and the expected maximum from
    `FILE_TRANSFER_MAX_BYTES`.
  - The E2B argv tests of
    `plans/follow-ups/argv-limit-tests-use-the-constant.md` take their limit
    from `PROCESS_RUN_MAX_ARGV_BYTES`.
  - A test with the right pattern:
    `oversized_last_verification_command_prevents_all_provider_access`
    (`crates/sandbox-boat/tests/boat_control/image_prepare_tests.rs:9-37`)
    checks both sides of the Boat image-command limit with the literal
    129,915.
- **Related:**
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`: the same class
    for the argv limit. Its option B adds a shared argv size check in the
    same way as option B here. One branch can fix both. Neither item waits
    for the other.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: the Boat
    accept case of option A runs in that terminal harness. It adds one case
    to the check of that item's option C. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: a weaker
    link, the same function, `exercise_backend`. Option C here adds the
    input boundary to its terminal steps, and option C of that item adds a
    budget-start case. The changes do not conflict, and neither item waits
    for the other.
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: a weaker
    link, the same function, `exercise_backend`. Option C here adds the input
    boundary to its terminal steps, and options B and C there regroup it.
    Whichever change lands second keeps the cases of the other. Neither item
    waits for the other.
- **Recommendation:** B, with A in the same change.
  - The source branch used both review fix rounds, so A no longer lands
    before B.
  - B is Small, and it stays in the files that already hold the limit and
    its tests. A Small wider fix in those files goes in with the direct fix.
  - Keep the accept case of A in each adapter. It is the only test that
    sends the full limit through each real input path, such as the separate
    Boat upload bound.
- **Action:** fix after merge, apply B with A, because the source branch used
  both review fix rounds.
