# Harness never checks restored terminal cleanup

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  review round 1, finding 3 and its check. Options C and D come from that
  check. The final call applied A in that branch and kept C for after the
  merge, with D as the wider fix. The options keep the letters of that
  finding and its check, so they are not in effort order.
- **Location:** `crates/sandbox-interface/src/conformance.rs:160-203`,
  `crates/sandbox-interface/tests/backend_conformance/alternate_capabilities.rs:55-57`,
  `crates/sandbox-interface/tests/backend_conformance/conformance_tests.rs:10-14`,
  `crates/sandbox-boat/tests/boat_control/support/terminal_routes.rs:232-238`,
  `crates/sandbox-instabox/tests/instabox_control/support/terminal_routes.rs:204`,
  and `docs/sandbox-conformance.md`.
- **Reason:** C changes the test backend of `crates/sandbox-interface`,
  outside the InstaBox screens change that found the gap.

- **Terms:**
  - **Complete harness:** `exercise_backend` in
    `crates/sandbox-interface/src/conformance.rs`, the shared test flow that
    checks every capability of an adapter in one run.
  - **Restored cleanup:** `clean_restored_terminals` of the terminal
    capability. It removes the terminal state that a sandbox inherits from
    its snapshot.
  - **Alternate test backend:** `AlternateBackend` under
    `crates/sandbox-interface/tests/backend_conformance/`, the in-memory
    backend that the interface tests run the harness against.
- **Background:**
  - The harness captures its snapshot (`conformance.rs:160-162`). It then
    creates two sandboxes from that snapshot and calls the restored cleanup
    on each (`:174-203`). It creates its first terminal only after that
    (`:210`). So each restored cleanup has nothing to remove, and the
    harness checks only that the call returns `Ok`.
  - The alternate test backend answers the restored cleanup with `Ok(())`
    and records nothing (`alternate_capabilities.rs:55-57`). Its harness
    test only expects `Ok` (`conformance_tests.rs:10-14`).
  - So the harness can drop one or both restored cleanup calls, and every
    harness test still passes, except one. Since fix round 1 of the InstaBox
    screens on 4 December 2026, the InstaBox harness test checks one cleanup
    request for each restored machine
    (`crates/sandbox-instabox/tests/instabox_control/complete_conformance_tests.rs:104-127`).
    The Boat test
    (`crates/sandbox-boat/tests/boat_control/complete_conformance_tests.rs:26`)
    and the E2B test
    (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs:196`)
    do not check it.
  - Each adapter still has a direct test of the restored cleanup, for
    example `crates/sandbox-instabox/tests/instabox_control/terminal_lifecycle_tests.rs:222`.
    So a dropped harness call loses only a cleanup with nothing to clean.
- **Problem:** No test of the interface crate fails when the complete
  harness skips the restored cleanup of one or both restored sandboxes.
- **Impact if no action:** A change to the harness can silently stop the
  restored cleanup check for every adapter, except InstaBox.
- **Root question:** How does the default gate fail when the shared harness
  skips the terminal cleanup of a restored sandbox?
- **Options:**
  - **A.** In the InstaBox harness test, assert one cleanup request to each
    of the two restored machines. Effort: Small.
    - Applied on 4 December 2026 in fix round 1 of the InstaBox screens.
    - Cost: it covers InstaBox only.
  - **B.** Seed inherited terminal records in the InstaBox fake server for
    each restore, and check that the cleanup removes them. Effort: Medium.
    - Cost: it shows only how the InstaBox fake reacts to the cleanup
      request, so it proves no more than A.
  - **C.** Make the alternate test backend record each sandbox that it
    creates from a snapshot and each restored cleanup call. Assert in
    `asynchronous_alternate_backend_satisfies_the_shared_conformance_harness`
    (`conformance_tests.rs:10-14`) that the harness cleaned each restored
    sandbox exactly once. Effort: Small.
    - It fails for all three adapters at the owner of the harness.
    - Cost: a test-only change of the interface crate.
  - **D.** Make the harness prove the cleanup. Create a terminal on the
    source before the snapshot, and require `NotFound` for it on each
    restore after its cleanup. Effort: Medium.
    - Make the restores of the alternate test backend inherit terminals,
      and make the E2B harness fake under
      `crates/sandbox-e2b/src/backend/_tests_/backend_conformance/` report
      the inherited terminal on each restore.
    - Change the Boat and InstaBox fake servers too. They copy no terminal
      record into a restored sandbox, because their records use the sandbox
      or the machine as key
      (`crates/sandbox-boat/tests/boat_control/support/terminal_routes.rs:232-238`,
      `crates/sandbox-instabox/tests/instabox_control/support/terminal_routes.rs:204`).
      So the `NotFound` check passes for them also without a cleanup. Each
      fake must copy the records of the source into the sandbox that it
      restores.
    - Put the restore checks in a new file, because `conformance.rs` has 293
      of the 300 lines that `cargo xtask rust-file-length-lint` allows.
    - Describe the checks in `docs/sandbox-conformance.md`.
    - Cost: it changes the call order of the shared harness for three
      adapters and for their live runs, and four test doubles: the
      alternate test backend and the fakes of E2B, Boat, and InstaBox.
- **Left out:**
  - Restore the terminal stand-ins of the InstaBox harness test. That
    removes the real adapter from this part of the test.
  - Make each adapter's restore create also clean the restored terminals.
    It breaks the split between the lifecycle and terminal capabilities in
    `docs/sandbox-contract.md:38-42`.
  - Wrap the real backend in a recorder. C catches the same skipped call at
    a lower level.
- **Wider fix:** D. The harness then proves the effect of each cleanup, not
  only the call.
- **Previous examples:** Commit `396e85b` required the two cleanup calls in
  the InstaBox stand-in test
  `crates/sandbox-instabox/tests/instabox_control/image_conformance_tests.rs`.
  Commit `c1bb037` deleted that file and added
  `crates/sandbox-instabox/tests/instabox_control/complete_conformance_tests.rs`
  with no cleanup check. Fix round 1 then added A in that file (`:104-127`).
  `plans/follow-ups/resumable-probe-one-shot-checks-untested.md` records
  another shared probe check without an assertion.
- **Related:**
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: the same
    harness code. Its options B and C turn the restore checks into a public
    probe, which must carry the guard of C here. D here fits into that
    change. Whichever item lands second keeps the change of the other.
    Neither item waits for the other.
- **Recommendation:** C. It puts one assertion at the owner of the harness,
  so it fails for every adapter. D best protects the codebase, because the
  harness then proves the cleanup itself.
- **Action:** fix after merge, apply C, because it changes the test backend
  of `crates/sandbox-interface`, outside the InstaBox screens change that
  found the gap.
