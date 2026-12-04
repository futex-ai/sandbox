# Boat resize fences a helper that never started

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  review round 1, a problem outside the scope that the check of finding 1
  found. Option A is option B of finding 1, option B is option D of its
  check, and option C is option E of its check. The options keep the order
  of that source, so they are not in effort order.
- **Location:** `crates/sandbox-boat/src/backend/screens.rs:137-174`
  (`resize`) and `:177-204` (`resize_result`, with the fence at `:199-203`),
  `crates/sandbox-boat/src/runtime/configured.rs:49-58` and `:130-135`
  (`BoatRuntime::stream_process`),
  `crates/sandbox-boat/src/process/execution.rs:30-88`,
  `crates/sandbox-boat/src/process/launch.rs:15-73` (`LaunchLease`),
  `crates/sandbox-boat/src/process/reader.rs:26-29` (`Terminal`), `:46-85`,
  and `:147-165`, `crates/sandbox-boat/src/process/wait.rs:64-68`,
  `crates/sandbox-boat/src/process/stream.rs:49-55` and `:96-104`,
  `crates/sandbox-boat/src/process/cleanup.rs:12-55` (`Reader::run`),
  `crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs:238-253`
  (`screen_resize_keeps_its_fence_after_a_transport_error`),
  `docs/boat-runtime.md:230-238`, and `crates/sandbox-boat/README.md:268-278`.
- **Reason:** The fix changes the Boat process path and its resize result,
  outside the InstaBox screens change that found the gap.

- **Terms:**
  - **`release`:** the trusted runner action that lets a waiting runner
    start its child. Until the runner sees it, no workload process starts.
  - **Session fence:** the guard that the caller keeps while an earlier
    resize might still run. `ScreenViewportResizeUnconfirmed` tells the
    caller to keep it and to arrange cleanup.
  - **Launch lease:** `LaunchLease`, the owner of a prepared attempt until
    the adapter dispatches `release`.
  - **Private stream:** a process stream inside the adapter that carries,
    beside the public events, the proof of whether the workload could have
    started.
- **Background:**
  - The shared runner waits for `release` before it starts the resize
    supervisor (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:28-38`).
    The supervisor then starts the template helper. So before the adapter
    dispatches `release`, no helper runs.
  - The E2B rule says: "A resize that fails before the adapter tries to send
    the resize command returns the typed error of that failure and needs no
    cleanup, because no resize process exists"
    (`docs/e2b-terminals-images-and-screens.md:117-119`).
    `docs/boat-runtime.md:232` says that Boat screens use the E2B design. The
    E2B text then lists a transport error and a helper that cannot start
    among the results without proof
    (`docs/e2b-terminals-images-and-screens.md:128-131`). The Boat screens
    text (`docs/boat-runtime.md:230-238` and
    `crates/sandbox-boat/README.md:268-278`) says nothing about a failure
    before `release`.
  - The Boat reader starts the runner (`reader.rs:57-64`), opens the first
    attach (`:73-85`), and dispatches `release` only after that attach is
    live (`:147-165`).
  - A failure before `release` loses its cause in two places. `Reader::wait`
    maps each `StepError::Failed` of a step to
    `ProcessStreamOutcome::TransportFailure`
    (`crates/sandbox-boat/src/process/wait.rs:64-68`). The end of the
    reader, `Terminal`, carries only the outcome
    (`crates/sandbox-boat/src/process/reader.rs:26-29`), and the stream
    passes only that outcome on
    (`crates/sandbox-boat/src/process/stream.rs:49-55` and `:96-104`).
  - `resize_result` returns `ScreenViewportResizeUnconfirmed` for every
    outcome except `Completed` (`screens.rs:199-203`). So a start or first
    attach that fails before `release` keeps the session fence. An expired
    preparation does the same: `execution::stream` then returns a stream with
    only `DeadlineExpired` (`crates/sandbox-boat/src/process/execution.rs:76-79`
    and `:84-88`).
  - The test `screen_resize_keeps_its_fence_after_a_transport_error`
    (`screen_resize_tests.rs:238-253`) pins this. It answers the first attach
    with 503 and expects `ScreenViewportResizeUnconfirmed`. The test
    `screen_resize_keeps_its_fence_when_cleanup_cannot_be_confirmed`
    (`:255-270`) keeps a fence after `release`.
  - A failed preparation of a Boat process call, before the stream exists,
    gives retryable `BackendUnavailable` for each `StepError::Failed`
    (`crates/sandbox-boat/src/process/execution.rs:78`). The Boat terminal
    start maps its step failures in another way: a transport `NotFound`
    gives `NotFound { resource: Sandbox }`, and every other failure gives
    `BackendUnavailable` (`step_error`,
    `crates/sandbox-boat/src/runtime/configured/terminals.rs:228-235`).
  - The Boat resize reaches the process path only through the `BoatRuntime`
    trait object of the backend
    (`crates/sandbox-boat/src/backend/configured.rs:24`). Its
    `stream_process` returns only the public stream
    (`crates/sandbox-boat/src/runtime/configured.rs:49-58` and `:130-135`),
    and the tests mock the trait as `BoatRuntimeMock`.
  - The Boat runtime transport maps 200 to success, 404 to `NotFound`, 401
    and 403 to `Unauthorized`, and every other status to `Unavailable`
    (`crates/sandbox-boat/src/transport/runtime.rs:66-71`). So Boat cannot
    prove today that a provider refused `release` itself.
  - Fix round 1 of the InstaBox screens on 4 December 2026 fixed the same
    gap in InstaBox. Its stream carries a private launch result
    (`crates/sandbox-instabox/src/process/stream.rs:20-63`). The launch lease
    sets it (`crates/sandbox-instabox/src/process/launch.rs:38-77`). The
    resize gets that stream from `execution::prepare`, beside the public
    `execution::stream`
    (`crates/sandbox-instabox/src/process/execution.rs:41-99`). It maps a
    failure before `release`, or a refusal of `release` that InstaBox
    confirms, with `preparation_error`
    (`crates/sandbox-instabox/src/backend/screens.rs:152-162`). An expired
    preparation also gives `BackendUnavailable` there
    (`crates/sandbox-instabox/src/process/execution.rs:101-108`). The tests
    are in `crates/sandbox-instabox/tests/instabox_control/screen_resize_launch_tests.rs`.
- **Problem:** A Boat resize whose runner start or first attach fails before
  `release` returns `ScreenViewportResizeUnconfirmed`, although no helper
  started. The caller then keeps its session fence for a resize that never
  ran.
- **Impact if no action:** After such a provider failure, the caller cannot
  resize again until it arranges cleanup of a resize that never started.
  The case is rare in Boat. Boat documents no refusal of a full exec pool,
  such as the InstaBox `429 quota_exceeded`, so the case needs a transport
  or provider fault before `release`.
- **Root question:** How can a caller retry a Boat resize when the adapter
  knows that the helper never started?
- **Options:**
  - **A.** Port the private launch result of InstaBox to Boat. Effort:
    Medium.
    - The Boat reader keeps the cause of a step failure, and `Terminal`
      carries a launch result beside the outcome. The launch lease records a
      failure while it still owns the attempt, which is before `release`
      dispatch. `Reader::run` and the stream pass the result on.
    - Add a second entry beside `execution::stream` that returns the private
      stream, as InstaBox has `execution::prepare`. The resize cannot get it
      through `BoatRuntime::stream_process`, which returns the public stream.
      So A changes the `BoatRuntime` trait and its mock, or gives the backend
      a second path to `BoatTrustedRuntime`.
    - `resize_result` maps a failure before `release` as a failed
      preparation of a Boat process call does today: every
      `StepError::Failed`, a transport `NotFound` or `Unauthorized` included,
      gives retryable `BackendUnavailable`. An expired step before `release`,
      in preparation or in the stream, also gives `BackendUnavailable`, as in
      InstaBox. Every other end after `release` dispatch keeps
      `ScreenViewportResizeUnconfirmed`.
    - A refusal of `release` itself that Boat confirms also gives the typed
      error, as in InstaBox. It waits for a typed pre-start refusal in the
      Boat transport, which
      `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md` adds.
    - Add one sentence to `docs/boat-runtime.md:230-238` and
      `crates/sandbox-boat/README.md:268-278`, as this branch added to
      `docs/instabox-terminals-images-and-screens.md:92-96`: a resize that
      fails before the trusted supervisor can start the helper returns the
      typed error of that failure and needs no cleanup. The E2B list of
      results without proof then applies only after `release`.
    - Tests: `screen_resize_tests.rs` has 284 of the 300 lines that
      `cargo xtask rust-file-length-lint` allows. So put the cases in a new
      file, as InstaBox has `screen_resize_launch_tests.rs`. Move the test at
      `screen_resize_tests.rs:238-253` there, and change it to expect
      retryable `BackendUnavailable`. Add a case with a lost `release` reply
      that keeps the fence. The test at `screen_resize_tests.rs:255-270`
      stays as the fence case after `release`.
  - **B.** Add a public outcome for a run that never started, for example
    `ProcessStreamOutcome::NotStarted`
    (`crates/sandbox-interface/src/process_stream.rs:90`), and state it in
    `docs/sandbox-process-contract.md`. Boat and InstaBox send it when their
    launch lease is still armed at the end. InstaBox also sends it after a
    refusal of `release` that it confirms. Effort: Large.
    - Cost: it breaks a public enum and changes the shared contract, which
      needs the user, and it changes both adapters.
  - **C.** Let the reply of the runner's `terminate` prove that no child
    started. Effort: Medium.
    - `terminate_group` publishes `cancel` under the child lock when no
      `child.json` exists
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:213-218`).
      The runner checks `cancel` under the same lock before it starts the
      child (`process.py:34-36`).
    - After a `release` whose reply was lost, `resize` maps that report to
      `BackendUnavailable`.
    - Cost: a change to the shared runner and to the cleanup readers of Boat
      and InstaBox, and a real-UID test. It adds to A and does not replace
      it.
- **Left out:**
  - Use the absence of a start event as proof. The event can be lost after
    `release`.
  - An adapter retry of a refused launch. Alone it fails the goal, and as an
    addition it is a new retry policy that no requirement covers.
  - Change nothing. It keeps a fence that the E2B design does not ask for.
- **Wider fix:** A. It keeps the launch proof for every consumer of the
  private stream, as the InstaBox fix does.
- **Previous examples:** Fix round 1 of the InstaBox screens on 4 December
  2026 fixed this gap in InstaBox. Commit `f8f7956` kept the same proof for
  rejected InstaBox file writes.
- **Related:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    Boat resize path. That item covers stops after `release`, and this item
    covers failures before it. Its option B sends a budget with `release`,
    and A here changes the launch lease and the reader result. Whichever
    item lands second keeps the change of the other. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same proof. Its option E uses a proven pre-start refusal of an InstaBox
    step to restore the cleanup plan before dispatch, and A here uses the
    same kind of proof for the Boat resize result. Neither item waits for
    the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: the same
    missing typed pre-start refusal in the Boat transport
    (`runtime.rs:66-71`). The refusal of `release` in A needs its fix. The
    other failures of A do not. Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same
    transport cause. Its option A adds typed start refusals to the Boat
    runtime transport, which the refusal of `release` in A here also needs.
    Build one typed refusal for that item, this item, and
    `boat-refused-writer-reports-unconfirmed.md`. Neither item waits for the
    other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: the same
    functions, `LaunchLease`, `Reader::wait`, and the release step
    (`reader.rs:147-165`). Its option B ports the InstaBox release poll,
    which also sets the InstaBox launch result
    (`crates/sandbox-instabox/src/process/wait.rs:59-79`). A here ports that
    launch result. Build both on the same reader state. Whichever item lands
    second keeps the change of the other. Neither item waits for the other.
  - `plans/follow-ups/resize-deadline-cap-untested.md`: the same Boat
    function, `resize`, and the same test file. A here changes the process
    entry that `resize` calls, and option B there changes its budget lines.
    Both items add Boat resize tests, and
    `crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs` has 16
    lines left under the file-length lint. Whichever item lands second keeps
    the change of the other and checks that count. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: a weaker
    link, the same mapping. A here copies the InstaBox resize result, which
    maps a launch failure with `preparation_error`
    (`crates/sandbox-instabox/src/backend/screens.rs:156`). Option E there
    merges that function into one mapping for every InstaBox exec. If E
    lands first, copy the one mapping. Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: a weaker
    link, the same rule for an attempt that has not started its child.
    Option C here makes `terminate_group` report that it cancelled such an
    attempt, and option D there cancels such attempts in the scrub. Both use
    the `cancel` marker under `child_lock`. Build both on one rule. Neither
    item waits for the other.
- **Recommendation:** A. It removes the false fence for every failure before
  `release` with the design that InstaBox already uses.
- **Action:** fix after merge, apply A, because it follows the E2B design
  that `docs/boat-runtime.md` names, and the change is in Boat, outside the
  InstaBox screens change that found it.
