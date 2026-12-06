# E2B image commands skip early validation

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope that the finding check of final review round 1 finding 5 found.
- **Location:** `crates/sandbox-e2b/src/backend/image_realization.rs:113-145`,
  `crates/sandbox-e2b/src/backend/image_command_diagnostic.rs:20-54`,
  `docs/e2b-terminals-images-and-screens.md:77-82`.
- **Reason:** The code is unchanged from `origin/main`, and the E2B doc
  promises the early check for staged files only, so no E2B requirement is
  broken.

- **Terms:**
  - **Image preparation:** the `prepare_image` call of
    `SandboxImagePreparation`. The E2B adapter implements it in
    `crates/sandbox-e2b/src/backend/image_realization.rs`.
  - **Image command:** the setup script or one verification command of a
    `BackendPrepareImageRequest`. E2B runs each one as `/bin/sh -c` with a
    `set -eu` line first (`image_realization.rs:130-145`,
    `image_command_diagnostic.rs:20-40`).
  - **Provider access:** the first E2B request of the call. Here it is the
    connection that `mapping::connection` opens.
- **Background:**
  - `prepare_source` validates the path and the size of each staged file
    (`image_realization.rs:124-127`). It then connects (`:128`), writes the
    files (`:129`), runs setup (`:130-136`), and runs each verification
    command (`:137-145`).
  - It checks no setup or verification command before it connects. A
    command that cannot start, for example one with a NUL byte, fails only
    when its phase starts, after the files are written and setup has run.
  - The image path runs each command through `backend.processes.run`
    (`image_command_diagnostic.rs:49`). The 128 KiB argument check of the
    E2B direct-process API (`crates/sandbox-e2b/src/backend/process_run.rs:56-63`)
    does not run on this path.
  - `docs/e2b-terminals-images-and-screens.md:80-82` promises only this: "It
    validates every staged file's path and size before connecting to the
    source, so one invalid later file cannot leave earlier files written."
    The shared image
    contract requires the early check for staged files only
    (`docs/sandbox-image-contract.md:61`).
  - The Boat adapter promises more: "Every image command is validated before
    provider access" (`docs/boat-runtime.md:216-217`). Boat checks the size
    of each command before provider access
    (`crates/sandbox-boat/src/backend/image_phase.rs:52-88`), but not a NUL
    byte. `plans/follow-ups/boat-image-command-nul-reaches-provider.md`
    records that gap and its open choice of error type.
- **Problem:** E2B image preparation checks no image command before provider
  access. A command that cannot start fails only after the staged files are
  written and setup has run.
- **Impact if no action:** A request that can never succeed still writes files
  and runs setup on the source. The two adapters give different results for
  the same bad request.
- **Root question:** How does E2B image preparation refuse, before provider
  access, an image command that cannot start?
- **Options:**
  - **A.** Change nothing. The E2B doc promises the early check for files
    only. Effort: Small.
  - **B.** Check each image command in `prepare_source` before
    `mapping::connection`. Check the 128 KiB argument bound with the
    `/bin/sh -c` wrapper, and check for a NUL byte with the error that the
    user chooses for the Boat gap. Effort: Small. Cost: the size check is a
    new refusal on E2B.
  - **C.** Add the rule "every image command passes validation before
    provider access" to `docs/sandbox-image-contract.md`. Add one
    interface-owned validator of `BackendPrepareImageRequest` for files and
    commands, which both adapters call before provider access. Effort:
    Medium. Cost: it changes a shared requirement and the E2B image path.
- **Left out:**
  - Send the command in a staged file or on stdin. It fails the goal,
    because the shell still gets text that cannot run, after provider
    access.
  - A typed refusal from the process that runs the command. It fails the
    goal, because setup still runs first.
- **Wider fix:** C. One shared validator keeps the two adapters in line, also
  for a rule that a later change adds.
- **Previous examples:**
  - Commit `1ac4837` moved the Boat size check of every image command before
    provider access.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md` records the
    NUL gap of the same check on Boat.
- **Related:**
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: the same
    class. Option C here is one of the shared rules that its Background
    lists. The NUL check of option B here waits for the error that the user
    chooses there.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    file, `image_realization.rs`, and the same kind of wider fix, one shared
    rule for both providers. The fixes do not conflict.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: the same
    function, `prepare_source`. Option B here adds checks before the connect
    at `image_realization.rs:128`, and that item adds a connect before each
    phase. The changes do not conflict.
  - `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md`: the same phase
    runner, `run_phase` in `image_command_diagnostic.rs`, and the same file,
    `image_realization.rs`. The changes do not conflict.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: the same
    paragraph, section "Image Preparation" of
    `docs/e2b-terminals-images-and-screens.md`, lines 77-105. That item
    changes lines 90-104, and option B here changes the promise at lines
    80-82.
    Its option B also adds rules under "Preparation Safety" in
    `docs/sandbox-image-contract.md`, where option C here adds a rule. Make
    the doc changes of both items in one branch.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: both change the E2B
    protocol pages. Option B here changes
    `docs/e2b-terminals-images-and-screens.md:80-82`. The edits do not
    conflict.
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`: the same check.
    Its option B moves the 128 KiB argv size check into one interface-owned
    function. The size check of option B here can call that function. Neither
    item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same rules of image commands. Its option D adds one shared
    builder of the Boat and InstaBox image phase requests, which must call
    the validator of option C here and not copy its rules. Neither item
    waits for the other.
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: the same
    section, Preparation Safety of `docs/sandbox-image-contract.md`. Option C
    here adds the rule of image commands there, and option B there adds a
    sentence on the source class there. Make the doc changes of both items in
    one branch. Neither item waits for the other.
- **Recommendation:** C. It gives both adapters one rule for every image
  command, so they cannot drift apart again. B is the smallest change on
  E2B alone.
- **Action:** ask the user, because B adds a new refusal on E2B, C changes a
  shared requirement, and the NUL refusal waits for the error choice of
  `plans/follow-ups/boat-image-command-nul-reaches-provider.md`.
