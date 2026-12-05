# Argv-limit tests take the limit from the constant

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope that the finding check of final review round 3 finding 404 found.
  The writer of this item found the missing Boat test with a search at
  commit `bc8e492`.
- **Location:** `crates/sandbox-e2b/src/backend/_tests_/process_run_tests.rs:32-45`,
  `crates/sandbox-e2b/src/backend/_tests_/read_only_exec_tests.rs:154-167`,
  `crates/sandbox-e2b/src/backend/_tests_/process_stream_tests.rs:117-124`,
  `crates/sandbox-e2b/src/backend/process_run.rs:51-69`,
  `crates/sandbox-boat/src/process/settings.rs:13-24`.
- **Reason:** The three E2B tests and the untested Boat check are the same on
  `origin/main`, so the source branch did not cause the gap.

- **Terms:**
  - **Provider access:** the first provider request of a call. Each adapter
    must refuse an oversized argv before it.
  - **Argv size:** the total UTF-8 bytes of the command and every argument
    of one process request.
- **Background:**
  - The process contract says: "Direct, streaming, and stateless process
    commands must not be empty. Their executable and arguments total at most
    128 KiB." (`docs/sandbox-process-contract.md:8-9`). It also says to
    validate these bounds before provider access (`:16-17`).
  - The interface says that backends must reject combined command and
    argument bytes above `PROCESS_RUN_MAX_ARGV_BYTES` before they contact
    their provider (`crates/sandbox-interface/src/process_run.rs:85-90`).
  - The constant is `PROCESS_RUN_MAX_ARGV_BYTES = 128 * 1024`
    (`crates/sandbox-interface/src/process_run.rs:10-11`).
  - E2B checks the argv size in `validate_argv`
    (`crates/sandbox-e2b/src/backend/process_run.rs:51-69`). Direct runs
    (`:45`), read-only exec (`read_only_exec.rs:13`), and streams
    (`process_stream.rs:66`) call it. It refuses a larger total with
    `CommandTooLarge { limit: PROCESS_RUN_MAX_ARGV_BYTES }`.
  - Boat has its own copy of the check in `validate_common`
    (`crates/sandbox-boat/src/process/settings.rs:13-24`). Collected runs
    (`collected.rs:35`), read-only exec (`collected.rs:83`), and streams
    (`execution.rs:36`, through `settings::validate`) call it.
  - Three E2B tests set one argument of `PROCESS_RUN_MAX_ARGV_BYTES` bytes
    beside a short command. Each expects
    `CommandTooLarge { limit: PROCESS_RUN_MAX_ARGV_BYTES }`:
    - `oversized_combined_argv_is_rejected_before_provider_dispatch`
      (`process_run_tests.rs:32-45`)
    - `read_only_exec_rejects_oversized_argv_before_provider_access`
      (`read_only_exec_tests.rs:154-167`)
    - the argv case of
      `stream_process_rejects_argv_and_output_bounds_before_provider_access`
      (`process_stream_tests.rs:117-124`)
  - No Boat test sends an oversized argv through the process API. A search
    of the Boat crate for `PROCESS_RUN_MAX_ARGV_BYTES` and `CommandTooLarge`
    in tests finds only the image-command test.
  - The Boat image path has its own reduced limit: the constant less the
    bytes of its wrapper (`crates/sandbox-boat/src/backend/image_phase.rs:66-71`).
    Its test `oversized_last_verification_command_prevents_all_provider_access`
    (`crates/sandbox-boat/tests/boat_control/image_prepare_tests.rs:9-37`)
    checks both sides of that limit with the literal 129,915.
- **Problem:** The three E2B tests compute the expected value with the code
  under test, so a change of the constant passes them. A change of `>` to
  `>=` also passes them, because each request exceeds the limit by the
  command bytes. No test sends exactly 131,072 bytes, and no test checks the
  Boat process check.
- **Impact if no action:** An adapter could refuse a valid argv at the
  published limit, or Boat could lose its check, while the test suite passes.
- **Root question:** How do the tests prove that each adapter enforces the
  published 128 KiB argv boundary?
- **Options:**
  - **A.** Use literal values, and test both sides of the boundary on each
    process path of each adapter. An argv of exactly 131,072 bytes must reach
    the test transport. One more byte must return
    `CommandTooLarge { limit: 131072 }` before provider access. Effort:
    Medium.
    - That is an accept case and a refusal case on six process paths, in two
      test harnesses.
    - For E2B, change the three tests named in **Background** to literal
      values, and add an accept case beside each.
    - This adds the first oversized-argv tests of the Boat process API, so
      they have no argv test to copy. Put them in a new fake-server test file
      beside `crates/sandbox-boat/tests/boat_control/access_gate_tests.rs`.
      That file has 220 lines, and the file-length lint allows 300.
    - Build each request from `runtime_tests::request`
      (`crates/sandbox-boat/tests/boat_control/runtime_tests.rs:14-26`). The
      `Call::execute` helper (`access_gate_tests.rs:172-219`) shows how the
      run, stream, and read-only exec requests come from it.
    - Prove "before provider access" by counting `fixture.captured()` before
      and after the call, as `access_gate_tests.rs:35-37` does.
  - **B.** Move the argv size check into one public function of
    `sandbox-interface`, beside `PROCESS_RUN_MAX_ARGV_BYTES`. E2B
    `validate_argv` and Boat `validate_common` call it. Test the literal
    boundary there, and keep one adapter test for each path that checks the
    order before provider access. Effort: Small.
    - Both copies count the same bytes and refuse the same totals today, so
      B changes no behaviour.
    - The Boat image path keeps its reduced limit, because it reports the
      limit that is left after its wrapper.
  - **C.** Add the argv boundary to the shared backend conformance harness,
    `exercise_backend` in `crates/sandbox-interface/src/conformance.rs`.
    Effort: Medium.
    - Three suites run it:
      `crates/sandbox-interface/tests/backend_conformance/conformance_tests.rs:11`,
      `crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs:196`,
      and `crates/sandbox-boat/tests/boat_control/complete_conformance_tests.rs:26`.
    - The interface test backend has no argv size check. It panics on any
      run script that it does not expect, and its stream accepts only exact
      arguments
      (`crates/sandbox-interface/tests/backend_conformance/alternate_process.rs:11-41`,
      `:51-59`). So C must change it.
    - The E2B harness mock also panics on an unexpected split-run script,
      and it allows one stream call with exact arguments
      (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance_process.rs:110-145`,
      `backend_conformance_support.rs:10-18`). So C must change it too.
    - The fake Boat server caps each upload at 4 MiB
      (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:68-73`),
      so a 128 KiB argv fits in the process bundle. Nobody has run it.
    - The harness cannot see provider access, so the adapter tests of that
      order stay.
    - As a wider fix, C is a test for the class, so it needs the user's
      approval.
  - **D.** Carry the argv in a checked type that cannot exceed 128 KiB.
    Effort: Medium in this repository, and the consumer must change too.
    - Blocked: the refusal moves from the backends to request construction.
      That changes the backend duty that `process_run.rs:85-90` states, and
      every caller of the process requests must change.
- **Left out:** A check of the constant alone. It misses an adapter that
  refuses an argv equal to the limit, and a test of a copied constant protects
  nothing.
- **Wider fix:** B. One shared size check prevents the adapters from applying
  different comparisons. D is stronger, but it is blocked. C is a test for the
  class and needs the user.
- **Previous examples:**
  - The terminal input tests of
    `plans/follow-ups/terminal-input-limit-tests-use-the-constant.md` take
    their limit from `TERMINAL_INPUT_MAX_BYTES`.
  - `oversized_terminal_transcript_limit_fails_before_provider_access`
    (`crates/sandbox-e2b/src/backend/_tests_/terminal_limit_tests.rs:15-52`)
    takes its limit from `FILE_TRANSFER_MAX_BYTES`.
- **Related:**
  - `plans/follow-ups/terminal-input-limit-tests-use-the-constant.md`: the
    same class for the terminal input limit. Its option B adds a shared
    input validator in the same way as option B here. One branch can fix
    both. Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: the same
    code. Its **Background** lists one interface-owned argument validator
    with a NUL rule as a choice for the user. Option B here builds that
    function for the size rule only, so it adds no refusal. A later NUL rule
    can join it. Neither item waits for the other.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    check. Its option B checks the 128 KiB bound on the E2B image path. That
    check can call the shared function of option B here. Neither item waits
    for the other.
  - `plans/follow-ups/tests-miss-argv-forwarding.md`: the same Boat file,
    `crates/sandbox-boat/src/process/collected.rs`, and the same kind of fix.
    This item cites its calls of `validate_common` (`collected.rs:35` and
    `:83`), and option D of that item replaces its request conversions
    (`:24-34` and `:72-82`) with shared ones in `sandbox-interface`, beside
    the shared size check of option B here. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: a weaker
    link, the same function, `exercise_backend`. Option C here adds the argv
    boundary there, and its option C adds a budget-start case there. The
    changes do not conflict, and neither item waits for the other.
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: a weaker
    link, the same function, `exercise_backend`. Option C here adds the argv
    boundary to it, and options B and C there regroup it. Whichever change
    lands second keeps the cases of the other. Neither item waits for the
    other.
- **Recommendation:** B, with A in the same change. B puts the comparison in
  one place with one literal boundary test. A keeps an accept case and a
  refusal case on each adapter path, also on the Boat process path that has
  no test today.
  - The effort of B with A is Medium. B alone is Small. But A covers twelve
    cases on six paths in two test harnesses: nine new cases and three
    changed tests. The three Boat paths have no argv test to copy.
- **Action:** fix after merge, apply B with A, because the gap is already on
  `origin/main`, and only tests miss the boundary.
