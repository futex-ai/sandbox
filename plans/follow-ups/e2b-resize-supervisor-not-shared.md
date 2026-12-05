# E2B resize supervisor is not shared

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, review round 2
  finding 12. Commit `62ace00` moved Boat onto the shared resize module, and
  the final call kept the move of E2B for after the merge.
- **Location:** `crates/sandbox-e2b/src/backend/screen_resize.rs:33`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:38`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:50-96`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:98-104`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:198-216`.
- **Reason:** The InstaBox adapter change left the E2B adapter unchanged, so
  the move of E2B is separate E2B work. Nothing blocks it now.

- **Terms:**
  - **Resize supervisor:** the trusted Python script that starts the screen
    helper in its own process group and reports one proven outcome: exit 0
    or 3 when the helper ends before the cutoff, or exit 124 after it stops
    the group.
  - **Acknowledgment:** the JSON object `{"version":1,"width":W,"height":H}`
    that the screen helper prints after a resize.
  - **Shared resize module:**
    `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs`. It
    builds the supervisor arguments (`supervisor_arguments`, `:68-85`) and
    classifies the exit and the acknowledgment (`classify`, `:102-112`, with
    the decoder at `:114-133`).
- **Background:**
  - Boat runs the shared script
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py`
    since commit `a0aabd9` moved it into the shared crate. Since commit
    `62ace00` of 1 December 2026, Boat also uses the shared codec of the
    resize module (`crates/sandbox-boat/src/backend/screens.rs:15`). Boat
    keeps its transport, its deadlines, and its error mapping.
  - E2B keeps its own copy in
    `crates/sandbox-e2b/src/backend/screen_resize.rs`: the exit constants
    `SUPERVISOR_HELPER_FAILURE` (`:33`) and `SUPERVISOR_TIMEOUT_CLEANUP`
    (`:38`), the script `RESIZE_SUPERVISOR` (`:50-96`), the decoder
    `ResizeAcknowledgment` (`:98-104`), and `acknowledge` (`:198-216`).
  - E2B's `ResizeAcknowledgment` is a plain struct with
    `deny_unknown_fields`. `serde_json` also decodes a struct from a JSON
    array, so `acknowledge` accepts `[1,1280,800]` for a resize to 1280 by
    800 (`:206-215`).
  - `docs/e2b-terminals-images-and-screens.md:110-112` says: "Resize accepts only the exact
    version, width, and height object with no extra fields and requires a
    normal helper exit before reporting success."
  - The shared decoder rejects the array. The test
    `resize_outcome_requires_a_proven_exit_and_exact_acknowledgment`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_resize_tests.rs:28`)
    expects `Outcome::InvalidAcknowledgment` for it (`:33`).
  - The two scripts differ in these points, which a move must keep or
    decide:
    - The shared script runs its logic in `supervise()` and turns any
      `Exception` into exit 1 (`screen_resize_supervisor.py:47-51`). The E2B
      script has no handler. An uncaught exception also exits 1 there, but
      Python then prints a traceback to stderr.
    - The E2B script has a comment that ties its exit codes to the Rust
      constants (`screen_resize.rs:51-52`). The shared module keeps the codes
      in `classify` (`screen_resize.rs:108-109` of the shared module).
    - The other logic is the same: the watched signals, the cutoff from the
      budget in milliseconds, the helper start in a new session with the
      signal mask reset, the 0.05-second poll, and the exits 0, 3, and 124.
      Both run as `/usr/bin/python3 -I -S -c` with the budget, the helper
      path, `resize`, the width, and the height
      (`crates/sandbox-e2b/src/trusted_python.rs:3-17`,
      `screen_resize.rs:172-181` of E2B).
  - The E2B code around the script also differs:
    - Without a deadline, E2B runs the helper directly, with no supervisor
      (`screen_resize.rs:184-186`). It maps every reported exit except a
      normal exit 0 to `BackendUnavailable` (`:147`). This includes a signal
      end with code 0, which is the case of
      `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`. The
      shared module has no such path.
    - E2B refuses an acknowledgment when stdout or stderr overflowed
      (`:203-205`). The shared `classify` takes the exit, the viewport, and
      the stdout bytes (`screen_resize.rs:104` of the shared module), but not
      the overflow flags. So E2B must keep that check before it calls
      `classify`.
    - E2B maps exit 0 with a bad acknowledgment, exit 3, and exit 124 to
      `BackendUnavailable`, and every other result to
      `ScreenViewportResizeUnconfirmed` (`:144-149`, `:198-216`). The shared
      `Outcome` has the same five cases, so E2B can keep its mapping.
- **Problem:** E2B keeps a second copy of the resize supervisor and its
  decoder. The copies can drift, and they already differ: E2B accepts an
  array acknowledgment that its doc forbids and that the shared decoder
  rejects.
- **Impact if no action:** E2B can report a successful resize for a helper
  reply that is not the exact object. Each later change to the supervisor or
  its decoder must be made twice.
- **Root question:** How do E2B and Boat resize with one supervisor and one
  acknowledgment rule?
- **Options:**
  - **A.** Fix only the E2B decoder, so that it accepts only the object form,
    as the shared decoder does. Effort: Small.
    - Cost: E2B keeps its own script and decoder, so the copies can drift
      again.
  - **B.** Share only the codec. E2B calls the shared `classify`, but it keeps
    its own script. Effort: Small.
    - Cost: two scripts stay, so a fix of the script must still be made
      twice.
  - **C.** Move E2B onto the shared supervisor and the shared codec, and keep
    its transport, its deadlines, and its error mapping. Effort: Medium.
    - Keep or decide each difference above: the exception handler, the path
      without a deadline, and the overflow check.
    - The E2B tests `crates/sandbox-e2b/tests/screen_resize_deadline.rs` and
      `crates/sandbox-e2b/tests/support/resize_supervisor.rs` run the script
      that the adapter sends (`resize_supervisor.rs:97-105`). After C, they
      run the shared script with no move. The shared script also has its own
      tests in
      `crates/sandbox-runtime-assets/tests/trusted_runtime/screen_resize_deadline_tests.rs`.
    - Update `crates/sandbox-runtime-assets/README.md:16-17`, which says that
      `sandbox-e2b` uses only the writer and its reconciler. E2B already
      depends on that crate (`crates/sandbox-e2b/Cargo.toml:12`), so C adds
      no dependency.
- **Left out:**
  - Copy the shared script into E2B. It keeps two copies, which is the
    problem.
- **Wider fix:** C. One script and one codec give both adapters one resize
  rule.
- **Previous examples:** Commit `a0aabd9` moved the Boat resize script into
  the shared crate, and commit `62ace00` of 1 December 2026 moved the Boat
  resize codec into the shared module.
- **Related:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    shared script. Its option B lets the trusted runner own the helper's
    group, so the Boat path no longer needs the script. If C here lands
    first, B must keep the script for E2B. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`: the
    same E2B script. Its fix changes the evidence for exit 124. If C here
    lands first, that fix goes into the shared script, which Boat also runs.
    Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`: the same
    E2B resize code, and a conflict. Its option C gives the supervisor its
    budget on stdin. After C here, that change goes into the shared script.
    Boat starts the supervisor with no stdin
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:40`),
    and its exec request documents no stdin (`docs/boat-runtime.md:19-20`).
    So a budget on stdin in the shared script needs a Boat change, or that
    change stays out of the shared script. Whichever item lands second must
    resolve it.
  - `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`: the same
    E2B code. It covers the path without a deadline, which the shared module
    does not have. C must keep or decide that path. Neither item waits for
    the other.
  - `plans/follow-ups/e2b-resize-supervisor-fault-table.md`: the same E2B
    script. Its tests cover the faults of that script. After C, they must
    run the shared script, which turns an exception into exit 1. Neither
    item waits for the other.
  - `plans/follow-ups/e2b-resize-late-exit-cleanup-test.md`: the same E2B
    script. Its test covers a helper exit after the cutoff. After C, that
    test runs the shared script. Neither item waits for the other.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: the same
    status match (`screen_resize.rs:144-149` of E2B). Its option B adds a
    shared method that returns the normal exit status, and the shared
    `classify` takes that value as `normal_exit`. Neither item waits for the
    other.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: a weaker
    link, the same kind of cause: a rule is copied for each provider. Its
    fix also lets E2B run a shared asset, and both fixes make
    `crates/sandbox-runtime-assets/README.md:16-17` false. Update that text
    once if both land. Neither item waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: a weaker link, the
    same shared resize supervisor. Its option E changes the group kill of
    that script
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py:39-42`).
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md`: the same
    array difference in the other E2B screen reply, the capability reply.
    That item stays apart, because no doc states the form of the capability
    reply, so its move to the shared decoder needs the user. C here does not
    wait for its answer. Neither item waits for the other.
  - `plans/follow-ups/screen-discovery-fallback-not-shared.md`: a weaker
    link, the same kind of copy, for the capability decoder and the
    discovery fallback of Boat and InstaBox. Neither item waits for the
    other.
  - `plans/follow-ups/resize-deadline-cap-untested.md`: the same E2B
    function, `command`, and the same shared resize module. Its option B
    moves the deadline rule of Boat, E2B, and InstaBox into that module, and
    C here keeps the E2B deadlines in E2B. Whichever item lands second keeps
    the change of the other. Neither item waits for the other.
- **Recommendation:** C. It gives both adapters one supervisor and one
  acknowledgment rule, and it removes the array case.
- **Action:** fix after merge, apply C, because it is separate E2B work that
  the InstaBox adapter change did not include. C also makes E2B reject an array reply that it accepts today.
  `docs/e2b-terminals-images-and-screens.md:110-112` already requires the exact object, so that
  rejection restores a documented requirement and needs no user decision.
