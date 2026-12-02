# Agent37 process results wait for staging cleanup

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of finding 201, option B. The direct fix of that finding,
  commit `8afca9a`, covers only a completed screen resize.
- **Location:** `crates/sandbox-agent37/src/process/reader.rs:77-124`,
  `crates/sandbox-agent37/src/process/stream.rs:16-51`,
  `crates/sandbox-agent37/src/runtime/attempt.rs:27`,
  `crates/sandbox-agent37/src/runtime/attempt.rs:212-250`,
  `crates/sandbox-agent37/src/runtime/session.rs:134-141`,
  `crates/sandbox-agent37/src/backend/images.rs:47-50`,
  `crates/sandbox-agent37/src/backend/image_phase.rs:79-123`,
  `crates/sandbox-agent37/src/backend/image_scrub.rs:42-53`.
- **Reason:** The direct fix covers the one caller whose deadline the review
  found at risk, and the shared change needs a review of every other process
  caller first.

- **Terms:**
  - **Process reader:** `Reader::run` in
    `crates/sandbox-agent37/src/process/reader.rs`. It polls a detached
    trusted supervisor, decodes its framed output, and then cleans the
    private staging of the attempt.
  - **Staging cleanup:** the root exec of the abandon helper that removes
    the private files of one attempt (`Attempt::abandon`,
    `attempt.rs:212-226`). It has a budget of 2 seconds (`CLEANUP_BUDGET`,
    `attempt.rs:27`).
  - **Supervisor permit:** one of the 8 permits of an instance that bound
    its detached supervisors (`docs/agent37-adapter.md:473-474`).
- **Background:**
  - The process stream sends its final outcome only after `Reader::run`
    returns. The stream worker awaits the reader task and then sends its
    `Terminal` value (`stream.rs:22-35`). The reader also keeps the staging
    sender until it returns.
  - `Reader::run` awaits cleanup before it returns, for every outcome
    except a completed screen resize (`reader.rs:77-124`):
    - A run whose release was not sent: `attempt.abandon()`.
    - A completed run, or a run with a confirmed acknowledgment:
      `attempt.abandon()`.
    - An ended run whose acknowledgment was not sent:
      `session.acknowledge_cleanup()` and then `abandon`. A started run
      without a decoded end: `session.terminate()` and then `abandon`. Each
      of these steps has its own 2 seconds (`session.rs:134-141`).
    - Otherwise it gives cleanup to the sandbox supervisor and keeps the
      permit in a spawned task until the run deadline plus 3 seconds
      (`reader.rs:106-118`).
  - So each collected, streaming, and read-only run, each image setup and
    verification step, and each screen `ensure` and `capabilities` run
    gives its outcome up to about 2 seconds late, and up to about 4 seconds
    late after a failure.
  - Review round 1 on 2 December 2026 found the harm for the screen resize.
    A confirmed result that arrived near the 35-second outer deadline could
    turn into `ScreenViewportResizeUnconfirmed` while cleanup ran. Commit
    `8afca9a` made a completed resize return at once. A spawned task owns
    the attempt and the supervisor permit until the cleanup exec ends
    (`reader.rs:85-90`).
  - Two constraints apply to each move of cleanup off the result path:
    - The supervisor permit must stay held until cleanup ends.
      `Attempt::drop` spawns a cleanup that holds no permit
      (`attempt.rs:228-250`), so a cleanup through drop can let more than 8
      supervisors run on one instance.
    - Image preparation runs each step through the process path
      (`crates/sandbox-agent37/src/backend/image_phase.rs:79-123`, which
      calls `process_with_access`,
      `crates/sandbox-agent37/src/backend/processes.rs:153-176`). It runs
      the scrub and the staging cleanup directly after its last step
      (`images.rs:47-50`, `image_scrub.rs:42-53`). That staging step removes
      only staging with a `finished` marker, and it ignores files that are
      already gone
      (`crates/sandbox-agent37/src/trusted_runtime/helpers/image_staging.py:50-69`,
      `:72-94`). Only the abandon helper takes the lock of an attempt
      (`crates/sandbox-agent37/src/trusted_runtime/helpers/abandon.py:69`).
      So a background cleanup of the last step and the scrub can run at once
      without a shared lock. While that cleanup runs, the staging of the last
      step, with the caller's argv, working directory, and environment, can
      still be on the disk when the caller captures the snapshot.
- **Problem:** The shared process reader publishes a result only after the
  staging cleanup of the run ends. Only a completed resize returns first,
  through a special case, so each other caller pays the cleanup time inside
  its own deadline.
- **Impact if no action:** A caller with a tight deadline can lose a result
  that the adapter already holds, as the resize did. Each new caller with a
  deadline needs its own special case.
- **Root question:** How does every process caller get a result that the
  adapter has proven, without a wait for staging cleanup?
- **Options:**
  - **A.** Keep the resize rule, and add the same spawned cleanup to each
    other caller that needs it. Effort: Small for each caller. The reader
    keeps two rules, and a new caller gets the slow one by default.
  - **B.** Publish every result before cleanup in the shared reader. Move
    the cleanup steps and the supervisor permit into one spawned worker for
    every outcome, and return the outcome at once. Effort: Medium.
    - The worker owns the attempt, so its `ExecTarget` and the instance
      limits stay alive until cleanup ends.
    - Image preparation waits for the cleanup worker of its last step
      before the scrub.
    - Staging can outlive a result. A snapshot saves the whole disk while
      the source runs (`docs/agent37-adapter.md:537-538`), and process
      staging holds the caller's argv, working directory, and environment
      (`:492-494`). So a capture directly after a run can keep that
      staging, as it can after a failed cleanup today.
    - Six test assertions read the actions that the HTTPS fake server
      records directly after the result, and expect cleanup to be done:
      `crates/sandbox-agent37/tests/agent37_control/process_tests.rs:21-33`,
      `:175-176`, and `:245-251`, `exec_tests.rs:74-89`,
      `image_failure_tests.rs:164`, and `runtime_timing_tests.rs:77-82` of
      the same directory. Each must first wait for the cleanup action, as
      `screen_resize_tests.rs:109` does with `wait_action`.
  - **C.** Let the sandbox supervisor remove its own staging after an
    acknowledged delivery and after a disconnect, so that the adapter sends
    no cleanup exec on the result path. Effort: Large. It changes the
    trusted supervisor and its real-account tests.
- **Left out:**
  - Give every completed run to the sandbox supervisor and skip the cleanup
    exec. Each run then keeps one of the 8 supervisor permits until its
    deadline plus 3 seconds, so other processes can wait for a permit.
  - Stop the cleanup exec at the caller's deadline minus a margin. A normal
    result still waits for one exec, and a slow scheduler can pass the
    margin.
  - Move the cleanup of file calls too. File calls do not use the process
    reader, and `docs/agent37-adapter.md`, section "Processes And Files",
    states their cleanup time. Their staging holds the transferred bytes, up
    to 256 MiB, a larger copy than a process manifest.
- **Wider fix:** B. One publication rule then covers every process caller,
  and a new caller cannot get the slow path.
- **Previous examples:** Finding 201 of review round 1 of 2 December 2026,
  the screen resize case above, fixed in commit `8afca9a`.
- **Related:**
  - `plans/follow-ups/agent37-exec-slot-limits-reset.md`: the same permit
    and the same instance limits. The worker of B must keep the attempt, so
    that the limits do not reset while cleanup runs. Neither item waits for
    the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same
    function. Its Agent37 facts cite the delegation path of
    `Reader::run` (`reader.rs:106-117`), which B moves into the worker.
    Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: both change
    the cleanup choices of `Reader::run`. Delivery evidence for the release
    there decides whether the worker here abandons or delegates. Neither
    item waits for the other.
  - `plans/follow-ups/agent37-poll-bound-untied-from-staging.md`: the same
    stream code (`stream.rs:18-19`) and the same backpressure test
    (`process_tests.rs:181`). Neither item waits for the other.
  - `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`: its
    options change the HTTPS fake server, whose recorded actions the tests
    of B read. Neither item waits for the other.
- **Recommendation:** B. It gives every process caller the rule that the
  resize fix proved, in one place.
- **Action:** fix after merge, apply B, because it changes the result path
  of every process caller and needs a review of the image steps first.
