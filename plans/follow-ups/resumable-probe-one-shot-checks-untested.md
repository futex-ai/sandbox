# One-shot checks of the resumable probe lack tests

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, PR #19, a problem
  outside the scope that the finding check of review finding 11 of round 2
  found on 2026-11-28. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-interface/src/conformance_resumable.rs:41-67`,
  `crates/sandbox-interface/src/_tests_/conformance_resumable_tests.rs:17-30`.
- **Reason:** The diff of that round 2 review did not change the one-shot part
  of the probe, so the branch left its missing tests for a later change. The
  probe is not on `origin/main`: commit `3818546` added it on the lane
  branch. So "Outside the scope" means only outside the scope of that review.

- **Terms:**
  - **Resumable probe:** `exercise_resumable_lifecycle` in
    `crates/sandbox-interface/src/conformance_resumable.rs`. It is a shared
    conformance check that each backend with the resumable capability runs.
  - **One-shot sandbox:** a sandbox with `SandboxLifetime::OneShot`. It runs
    to its original deadline and cannot pause. A resume of a running one-shot
    sandbox only verifies it, and no access may extend its deadline. A
    stopped one-shot sandbox does not resume (`docs/sandbox-contract.md:109-111`).
- **Background:**
  - The probe first creates an `IdleAutoPause` sandbox. It pauses and resumes
    it, and checks each reply and a separate inspection
    (`conformance_resumable.rs:35-39`).
  - Then it creates a one-shot sandbox with a 60-second lifetime
    (`conformance_resumable.rs:41-54`). It requires three things:
    - `resume_sandbox` returns `Ready` for the same ID (lines 55-56).
    - `pause_sandbox` fails with `BackendUnavailable` or
      `SandboxStateConflict`. Any other error is returned, and `Ok(_)` fails
      with "backend allowed pausing a one-shot sandbox" (lines 57-65).
    - A later inspection reports `Ready` (lines 66-67).
  - The only unit test, `backend_reporting_unverified_transition_fails_the_probe`
    (`conformance_resumable_tests.rs:17-30`), makes the idle sandbox's
    inspection report a wrong state. So the probe fails before it reaches
    the one-shot part.
  - The Boat fake-server tests in
    `crates/sandbox-boat/tests/boat_control/resumable_probe_tests.rs` run the
    probe against a conforming backend, and once with a fault that breaks no
    one-shot rule. `shared_resumable_probe_cleans_up_both_sandboxes_on_verification_failure`
    (`resumable_probe_tests.rs:41-64`) returns 404 for the read of the
    one-shot sandbox. The probe then fails with `NotFound` at the one-shot
    resume (`conformance_resumable.rs:55`).
- **Problem:** No test fails when a one-shot check of the probe is removed or
  loosened. For example, if the `Ok(_)` arm of the one-shot pause stops
  returning an error, every current test still passes. The finding check of
  2026-11-28 traced each caller of the probe and found no test that reaches
  lines 55-67 with a backend that breaks a one-shot rule.
- **Impact if no action:** A change can weaken the one-shot rules of the
  shared probe without a failing test. A backend that lets a one-shot sandbox
  pause would then pass conformance.
- **Root question:** How do the tests prove that the resumable probe rejects
  a backend that breaks each one-shot rule?
- **Options:**
  - **A.** Add rows to the existing unit test, with a mock whose idle sandbox
    behaves correctly and whose one-shot sandbox breaks one rule per row:
    the pause returns `Ok`, the pause returns another error, the resume
    returns a wrong state, and the final inspection reports a wrong state.
    Assert the exact error of each row. Remove each check once and see its
    row fail. Effort: Small.
  - **B.** Add a misbehaving one-shot route to the Boat fake server and run
    the probe against it. Effort: Medium.
    - Boat pause first reads the sandbox and decides by its lifetime label
      (`crates/sandbox-boat/src/backend/resumable_stop.rs:39-44`).
      `docs/boat-runtime.md:99` says that pause fails on a one-shot sandbox
      "before any mutation". So a fake that reports an `IdleAutoPause` label
      and `snapshots: true` for the one-shot sandbox can make pause return
      `Ok`. B can cover that row and the inspection rows.
    - Cost: each row then tests how the adapter reads a fake label, not only
      the probe.
- **Left out:** A call-order test (pause called after resume) stays out: it
  checks the mechanism and passes when the probe ignores the result. Fewer
  than three approaches is correct: the gap is missing failing cases for
  existing checks, and the only real choice is the test level.
- **Wider fix:** None. The `testing` skill already asks for a failing case
  for each check. This item applies that rule.
- **Previous examples:** Commit `1ac4837` fixed the same gap for the
  post-resume inspection of the idle sandbox. It added the `resume` row of
  `backend_reporting_unverified_transition_fails_the_probe`.
- **Recommendation:** A. It is the lowest level that fails without each
  check, and it reuses the existing test and its mocks.
- **Action:** fix after merge, apply A, because the one-shot checks are older
  than the diff of that review, and the fix needs no product change.
