# E2B preparation can outlive its sandbox timeout

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds a problem outside the scope that the finding check of review
  finding 20 found at `crates/sandbox-e2b/src/backend/image_realization.rs:128`.
- **Location:** `crates/sandbox-e2b/src/backend/image_realization.rs:113-161`,
  `crates/sandbox-e2b/src/backend/mapping.rs:68-94`,
  `crates/sandbox-e2b/src/control/client.rs:134-137`,
  `crates/sandbox-e2b/src/backend/image_command_diagnostic.rs:12`,
  `docs/e2b-files-and-processes.md:75-80`.
- **Reason:** The branch that found it changed only the Boat adapter, and
  the fix changes an E2B rule that a protocol doc states.

- **Terms:**
  - **Configured timeout:** `idle_timeout_seconds` of the E2B adapter
    configuration, at `crates/sandbox-e2b/src/config.rs:76-93`. A connect
    sets the E2B sandbox timeout to this value.
  - **Connect:** E2B's `POST /sandboxes/{id}/connect`. It resumes a paused
    sandbox and extends its timeout.
  - **Phase:** one step of image preparation: the file writes, setup, each
    verification command, the scrub, the cache cleanup, or the size
    measurement.
  - **Lifetime marker:** the metadata entry `<prefix>_lifetime=one_shot` that
    the E2B backend writes at create, at
    `crates/sandbox-e2b/src/backend/sandbox_metadata.rs:34-37`. The control
    client reads it with `is_one_shot`, at
    `crates/sandbox-e2b/src/control/sandbox_access.rs:36`.
- **Background:**
  - `prepare_source` at `image_realization.rs:113-161` connects once, at
    line 128, through `mapping::connection`. That connect uses the
    configured timeout, through `connect_sandbox` at
    `crates/sandbox-e2b/src/control/client.rs:134-137`.
  - It then writes the input files, runs setup, runs each verification
    command, runs the scrub and the cache cleanup, and measures the size. All
    phases use the one connection. No phase connects again.
  - Each command phase can run for up to 300 seconds:
    `IMAGE_COMMAND_TIMEOUT` at `image_command_diagnostic.rs:12`, the cache
    cleanup at `image_cache_cleanup.rs:23`, and the size command at
    `image_realization.rs:203`.
  - The comment at `mapping.rs:110-114` says that envd process calls carry
    no sandbox-timeout parameter. So a running command does not move the
    deadline.
  - An `IdleAutoPause` sandbox pauses when its timeout ends. For a running
    one-shot sandbox that carries the lifetime marker, the control client
    never extends the deadline, at
    `crates/sandbox-e2b/src/control/client.rs:139-151`.
  - `docs/e2b-files-and-processes.md:75-80` states the stream rule. Before a
    stream, the adapter connects with the greater of the stream deadline and
    the configured timeout, up to the 3,600-second ceiling. It adds: "existing
    connection paths continue using the configured timeout."
  - The image contract prepares a source once, at
    `docs/sandbox-image-contract.md:26-28`. A failed preparation cannot
    replay.
  - Boat had the same problem in its image scrub. An orchestrator call of
    2026-11-28 made each Boat trusted maintenance helper also reserve its own
    remaining time, at `docs/boat-runtime.md:128-131`.
- **Problem:** E2B preparation sets the deadline once, with the configured
  timeout, and then runs phases that together can take much longer. When
  the phases pass the configured timeout, E2B can pause the source in the
  middle of a phase.
- **Impact if no action:** A long setup or many verification commands make
  preparation fail on a deployment with a short configured timeout. The
  caller must discard the source, because preparation runs only once.
- **Root question:** How does E2B keep an image source running until each
  preparation phase ends?
- **Options:**
  - **A.** Before each phase, connect again with the greater of the
    configured timeout and the 300-second phase budget. Use
    `mapping::connection_with_timeout` at `mapping.rs:80-94`, which streams
    already use. A one-shot source with the lifetime marker keeps its
    deadline, because the control client does not extend such a sandbox. It
    changes the rule at `docs/e2b-files-and-processes.md:79-80`. Effort:
    Small.
    - The file-write phase has no 300-second bound of its own. It writes the
      input files one by one (`image_realization.rs:172-188`). Each write
      runs an upload and then a helper with its own 300-second
      `WRITE_TIMEOUT` (`crates/sandbox-e2b/src/process/regular_file_write.rs:18`,
      `regular_file_write.rs:81`). So A connects again before each file, not
      once before the file phase.
  - **B.** Keep the code. Document that image preparation needs a configured
    timeout longer than the whole preparation. Deployments with a short
    timeout then cannot build long images. It adds a requirement.
    Effort: Small.
  - **C.** Refuse a preparation before provider access when the configured
    timeout is shorter than the worst-case budget of all phases. It adds a
    new rejection, and the worst case is 300 seconds for each phase, so it
    refuses most deployments with a short timeout. Effort: Small.
- **Left out:**
  - One connect at the start with the whole budget. A preparation with many
    verification commands passes the 3,600-second ceiling. A covers any
    number of phases.
  - A background task that connects again during a long phase. A is better
    on every point, because no phase runs longer than its 300-second budget.
  - Change nothing. Long preparations keep failing on short timeouts.
- **Wider fix:** A. Each phase then reserves its own budget, which is the
  rule that Boat applies to its trusted maintenance helpers.
- **Previous examples:** The Boat image scrub had the same gap. Commit
  `3004710` of 2026-11-28 made each Boat trusted helper reserve its own
  timeout, and commit `95ca223` of the same day documented it. Commit
  `ab7a58c` of 2026-11-29 made it reserve only the time that is left after
  the readiness read.
- **Related:**
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: both change the E2B
    protocol pages. Option A here changes `docs/e2b-files-and-processes.md`.
    The edits do not conflict.
  - `plans/follow-ups/control-client-extends-one-shot-deadline.md`: the same
    connect path. A connect to a one-shot source without the lifetime marker
    extends its deadline. Each extra connect of option A here repeats that
    extension, so fix that item first or in the same branch.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    function, `prepare_source`. Its option B adds checks before the connect
    at `image_realization.rs:128`, and option A here adds a connect before
    each phase. The changes do not conflict.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    file, `image_realization.rs`. The changes do not conflict.
  - `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md`: the same file,
    `image_realization.rs`. The changes do not conflict.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    class in Boat, a long call that reserves only the idle timeout. Its
    option C departs from the E2B rule at
    `docs/e2b-files-and-processes.md:79-80` that option A here changes.
    Answer the two items together, so that the
    two adapters keep one rule.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: its option A
    changes `docs/e2b-terminals-images-and-screens.md`, and option A here
    changes `docs/e2b-files-and-processes.md`. The edits do not conflict.
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`: the
    same file, `mapping.rs`. That item cites the workload account at
    `mapping.rs:107` and `mapping.rs:133` only as evidence, and option A here
    uses `mapping::connection_with_timeout`. The fixes do not conflict.
  - `plans/follow-ups/e2b-cancelled-write-skips-cleanup.md`: a weaker link,
    the same file, `regular_file_write.rs`, which this item cites for
    `WRITE_TIMEOUT`. The changes do not conflict.
  - `plans/follow-ups/shared-create-identity-builder.md`: its option C
    changes `sandbox_metadata::for_create`, which writes the lifetime marker
    that the connects of option A here depend on. That option must keep the
    marker. Neither item waits for the other.
- **Recommendation:** A. It removes the gap for every phase with one small
  change, and it follows the Boat rule for maintenance helpers.
- **Action:** ask the user, because A changes the documented E2B timeout
  rule at `docs/e2b-files-and-processes.md:79-80`, and no recorded decision
  covers E2B.
