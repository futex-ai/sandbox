# NUL image commands reach provider access first

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 1
  finding 5 and its finding check. The final call of 2026-11-30 was fix after
  merge with the early check in the image phase, and the error type for the
  user. Options A, B, and C are the error options that the user received on
  2026-11-30. Extended on 2026-12-04 from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1, finding 4,
  and its finding check: the same gap in the InstaBox adapter, and the NUL
  byte in any InstaBox process argument. Options D, E, and F come from that
  check.
- **Location:** `crates/sandbox-boat/src/backend/image_phase.rs:52-88`,
  `crates/sandbox-boat/src/backend/image_phase.rs:92-125`,
  `crates/sandbox-boat/src/backend/images.rs:43-48`,
  `crates/sandbox-instabox/src/backend/image_phase.rs:52-84`,
  `crates/sandbox-instabox/src/backend/image_phase.rs:88-120`,
  `crates/sandbox-instabox/src/backend/images.rs:43-48`,
  `crates/sandbox-instabox/src/process/settings.rs:11-38`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:38`,
  `crates/sandbox-interface/src/error.rs:13-15`,
  `crates/sandbox-boat/tests/boat_control/image_prepare_tests.rs:9`,
  `crates/sandbox-instabox/tests/instabox_control/image_source_tests.rs:45`,
  `docs/boat-runtime.md:216-217`,
  `docs/instabox-terminals-images-and-screens.md:57-58`.
- **Reason:** No variant of the shared `Error` enum fits the early refusal,
  and a new interface error is a choice for the user. One answer settles
  Boat and InstaBox.

- **Terms:**
  - **Image preparation:** the `prepare_image` call of
    `SandboxImagePreparation`. Boat implements it in
    `crates/sandbox-boat/src/backend/images.rs`, and InstaBox in
    `crates/sandbox-instabox/src/backend/images.rs`. It stages caller files
    in a source sandbox, runs setup and ordered verification, scrubs the
    source, and measures its size.
  - **Image command:** the setup script or one verification command of a
    `BackendPrepareImageRequest`. Boat and InstaBox run each one with
    `/bin/sh -c` in the capture helper
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_capture.py`.
  - **Trusted runner:** the root Python runtime under
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/`. It starts each
    workload process with `subprocess.Popen` (`process.py:38`).
  - **Provider access:** the first provider request of a call. For Boat image
    preparation it is the source read in `image_source::require_ready`
    (`crates/sandbox-boat/src/backend/images.rs:48`). For InstaBox it is the
    machine read in `image_source::require_capture_lifetime`
    (`crates/sandbox-instabox/src/backend/images.rs:48`).
- **Background:**
  - `docs/boat-runtime.md:216-217` says: "Every image command is validated
    before provider access." `crates/sandbox-boat/README.md:258-259` says
    that `prepare_image` validates every staged file and command before
    provider access.
  - The Boat `ImagePhaseRequest::new`
    (`crates/sandbox-boat/src/backend/image_phase.rs:52-88`) validates each
    image command before the source read and any file write. It checks the
    128 KiB argument bound with `CommandTooLarge` (`image_phase.rs:66-71`)
    and calls `process::validate` (`image_phase.rs:86`). `prepare_source`
    builds every phase request before `require_ready` (`images.rs:43-48`).
  - Commit `1ac4837` added this early check for the command size. Commit
    `cbfa4bb` added the doc sentence. The test
    `oversized_last_verification_command_prevents_all_provider_access`
    (`crates/sandbox-boat/tests/boat_control/image_prepare_tests.rs:9`) pins
    the size check with zero provider requests.
  - No check refuses a NUL byte. `validate_common`
    (`crates/sandbox-boat/src/process/settings.rs:11-38`) checks the
    execution context, an empty command, the total size, and the stream
    limits. The shared rule for arguments,
    `docs/sandbox-process-contract.md:8-9`, requires only a command that is
    not empty, with at most 128 KiB in total. The interface check
    `validate_execution_context`
    (`crates/sandbox-interface/src/process_run.rs:126`) checks only the
    working directory and the environment.
  - So an image command with a NUL byte passes validation. The adapter reads
    the source, writes every staged file, and runs the earlier phases. The
    trusted runner then cannot start the phase, because `subprocess.Popen`
    raises `ValueError: embedded null byte`. A local Python run confirms that
    error. The phase stream ends without a start, and `run` returns
    `BackendUnavailable` (`image_phase.rs:92-125`).
  - InstaBox has the same order and the same gap.
    `docs/instabox-terminals-images-and-screens.md:57-58` says: "Preparation
    requires a platform owner and validates every staged file and command
    before provider access."
  - The InstaBox `ImagePhaseRequest::new`
    (`crates/sandbox-instabox/src/backend/image_phase.rs:52-84`) checks the
    128 KiB bound with `CommandTooLarge` (`:61-67`) and calls
    `settings::validate` (`:82`). Its `prepare_source` builds every phase
    request (`crates/sandbox-instabox/src/backend/images.rs:46-47`) before
    the machine read (`:48`).
  - The InstaBox `validate_common`
    (`crates/sandbox-instabox/src/process/settings.rs:11-38`) checks the same
    things as the Boat one, and no NUL byte. So a NUL byte in any InstaBox
    process argument passes until after provider access, also on the general
    process API. In image preparation, the adapter reads the source, writes
    every input file, and runs the earlier phases before the trusted runner
    fails. Its `run` then returns `BackendUnavailable`
    (`crates/sandbox-instabox/src/backend/image_phase.rs:88-120`).
  - Review round 1 of the InstaBox image-preparation branch found this gap on
    4 December 2026. Its final call extended this item, because one error
    choice serves both adapters. InstaBox copied the Boat image phase with
    the gap, so each new adapter that copies it adds work to the fix.
  - On 2026-11-30 the final review call chose where the check lives. It
    rejects a NUL byte in the setup script and in each verification command
    inside `ImagePhaseRequest::new`. Its regression test sees zero provider
    requests, as the size test does. It refuses no request that can succeed
    today. It only moves an existing failure to before provider access. Only
    the error type stays open.
  - The call did not choose these other places for the check. Each adds a
    refusal or a requirement that the contracts do not state, so each needs
    the user. The options below hold them:
    - A NUL check for every process argument in the `validate_common` of each
      adapter: option G. Today a NUL argument on the general Boat process API
      fails late, with a `TransportFailure` outcome or a
      `BackendUnavailable` error.
    - A rule "no argument contains a NUL byte" in
      `docs/sandbox-process-contract.md`, with one interface-owned argument
      validator that every adapter runs before provider access: option F.
      One rule then covers every adapter, also when the runner later refuses
      another byte.
    - A rule "every image command passes validation before provider access"
      in `docs/sandbox-image-contract.md`, with one interface-owned validator
      of `BackendPrepareImageRequest` that every adapter calls: option D.
      `plans/follow-ups/e2b-image-commands-skip-early-validation.md` holds
      this rule as its option C.
    - A checked argument type for the process and image requests of each
      adapter that cannot hold a NUL byte: option H. A checked command type
      in the public request types is option E.
  - The call also left out three approaches. A narrower doc that promises
    only the size check is worse on every point at the same cost. Sending the
    script in the staged bundle or on stdin still gives the shell text that
    cannot run, after provider access, and it differs from E2B's `sh -c`. A
    typed refusal from the trusted runner comes after setup.
  - No current variant of `Error` (`crates/sandbox-interface/src/error.rs`)
    fits the refusal. `CommandTooLarge`, `EmptyText`, `InvalidLength`, and
    `TextTooLarge` name a size or an empty field. `InvalidProcessRunContext`
    names the working directory or the environment. `ImageSetupFailed` and
    `ImageVerificationFailed` report a command that exited unsuccessfully
    (`crates/sandbox-interface/src/error.rs:241-258`), and
    `with_retained_source` attaches the retained source to them
    (`crates/sandbox-boat/src/backend/images.rs:67-84` and
    `crates/sandbox-instabox/src/backend/images.rs:66-83`). A refused
    command never runs.
  - The `Error` enum has no `#[non_exhaustive]` attribute
    (`error.rs:13-15`). A consumer outside the crate that matches it
    exhaustively must handle each new variant.
- **Problem:** An image command with a NUL byte passes the early validation of
  Boat and of InstaBox. Image preparation then writes the staged files and
  runs the earlier phases before the trusted runner fails, and the caller
  gets `BackendUnavailable`. This breaks the promises in
  `docs/boat-runtime.md:216-217` and
  `docs/instabox-terminals-images-and-screens.md:57-58`.
- **Impact if no action:** A request that can never succeed still changes the
  source sandbox, and the caller sees a provider outage instead of an error
  in its own input. The case stays rare, because it needs a malformed
  command.
- **Root question:** How does image preparation refuse, before provider
  access, an image command that the trusted runner cannot start, and tell the
  caller that its input is wrong?
- **Options:**
  - **A.** Return a new interface error for caller input that is not valid.
    The error names the field, for example the setup script or the index of
    the verification command. Effort: Medium. Cost: a new public variant of
    the shared `Error` enum, which exhaustive matches outside the crate must
    handle.
    - The NUL check lives in `ImagePhaseRequest::new` of Boat and of
      InstaBox, as the call of 2026-11-30 chose. Each adapter gets a
      regression test that sees zero provider requests.
    - Copy the size tests of each adapter. Boat:
      `oversized_last_verification_command_prevents_all_provider_access`
      (`crates/sandbox-boat/tests/boat_control/image_prepare_tests.rs:9`).
      InstaBox:
      `image_preparation_rejects_an_oversized_last_verification_before_provider_access`
      (`crates/sandbox-instabox/tests/instabox_control/image_source_tests.rs:45`).
    - The effort was Small for Boat alone. Two adapters now need the check
      and the test.
  - **B.** Return a close existing variant. Effort: Small.
    `ImageSetupFailed` or `ImageVerificationFailed` with `command: None`
    names the phase and the index without an interface change. The caller
    then cannot tell a refused command from a command that ran and failed,
    and the adapter attaches the retained source although no phase ran.
    `InvalidLength` and `InvalidProcessRunContext` name the wrong check or
    the wrong field. The check lives in the same places as in A.
  - **C.** Keep the gap. The command keeps failing late with
    `BackendUnavailable`, and the doc promises of both adapters stay false
    for a NUL byte. Effort: Small.
  - **D.** Add the rule "every image command passes validation before
    provider access" to `docs/sandbox-image-contract.md`. Effort: Medium.
    - One interface validator of image commands takes the wrapper size of
      each adapter. E2B, Boat, and InstaBox call it before provider access.
      It returns the error of A.
    - A conformance case puts a NUL byte in the last verification command
      and expects zero provider requests.
    - `plans/follow-ups/e2b-image-commands-skip-early-validation.md` holds
      the same rule as its option C.
    - Cost: it changes a shared requirement and the E2B image path, so it
      needs the user.
  - **E.** Put a checked command type in `RealizeImageRequest`
    (`crates/sandbox-interface/src/requests.rs:19`) and
    `BackendPrepareImageRequest`
    (`crates/sandbox-interface/src/backend_images.rs:12`). Its constructor
    refuses a NUL byte with the error of A. Effort: Medium.
    - Cost: a breaking change to two public types. Every caller must build
      the type and handle its error.
  - **F.** Add the rule "no process argument contains a NUL byte" to
    `docs/sandbox-process-contract.md`. Effort: Medium.
    - One interface function checks the rule and returns the error of A.
      The process validation of every adapter calls it: E2B `validate_argv`
      (`crates/sandbox-e2b/src/backend/process_run.rs:51`), Boat
      `validate_common`, and InstaBox `validate_common`.
    - Today a NUL byte in any InstaBox process argument passes
      `validate_common` (`crates/sandbox-instabox/src/process/settings.rs:11-38`)
      and fails only after provider access, as on Boat. F also closes that
      gap.
    - F follows the pattern of the terminal input limit.
      `docs/sandbox-terminal-screen-contract.md`, section Terminal Bounds And
      Storage, makes adapters refuse larger terminal input with
      `InputTooLarge { limit }` before provider access.
    - Cost: it changes a shared requirement and the direct-process behaviour
      of every adapter, so it needs the user.
  - **G.** Add a NUL check for every process argument to the
    `validate_common` of Boat and of InstaBox, with the error of A. Effort:
    Small.
    - A NUL argument on the general process API of both adapters then fails
      before provider access, and image commands get the same check through
      `ImagePhaseRequest::new`.
    - Cost: a refusal that the process contract does not state, so it needs
      the user. E2B keeps its own path, and the two copies can drift apart.
  - **H.** Give the process and image requests of Boat and of InstaBox a
    checked argument type that cannot hold a NUL byte. Effort: Medium.
    - H is the structural form of G. No new process path can skip the
      check.
    - Cost: the refusal of G, and a type in each adapter crate. E2B keeps
      its own path.
- **Left out:**
  - Return `BackendUnavailable` before provider access. It fails the goal,
    because the caller still sees a provider outage for an error in its own
    input.
  - Return `Error::Internal`. It fails the goal, because it reports a fault
    of the adapter, not of the caller's input.
  - An error type that only one adapter crate knows. It fails the goal,
    because `prepare_image` returns the shared `Error` of `sandbox-interface`
    (`crates/sandbox-boat/src/backend/images.rs:13-16` and
    `crates/sandbox-instabox/src/backend/images.rs:13-16`).
  - One checked image-command type for Boat and InstaBox only, which the
    review of 4 December 2026 proposed. D is better on every point. It gives
    the same shared check, adds E2B, and adds the contract rule and the
    conformance case that keep a new adapter in line. Both add a refusal, so
    both need the user.
- **Wider fix:** D, with the error of A. One interface validator and one
  contract rule keep the image commands of every adapter in line, and the
  conformance case catches an adapter that skips them. The general error of
  A also gives each later input refusal a typed home, so no refusal must
  borrow a variant with another meaning. D needs the user.
- **Previous examples:** Commit `1ac4837` moved the size check of every image
  command before provider access, after a review found that an oversized
  verification command reached the source first.
- **Related:**
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    class in the E2B adapter. Its option C is the shared image rule of
    option D here, so one choice can close both items. Its NUL refusal waits
    for the error that the user chooses here.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: the same
    file, `crates/sandbox-interface/src/error.rs`, and the same kind of
    problem: a caller gets `BackendUnavailable` for a cause that is not a
    provider outage. Its options B and C add typed variants to `Error`, as
    option A here does. If the user chooses both, give the new variants one
    naming scheme.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: it changes
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`,
    which this item cites only as evidence. The fixes do not conflict.
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`: the same code,
    `validate_common` in `crates/sandbox-boat/src/process/settings.rs`. Its
    option B moves the argv size check into one interface-owned function
    that E2B and Boat call. Option F here would add the NUL rule to that
    function, and the InstaBox `validate_common` would call it too. Neither
    item waits for the other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    a weaker link, the same runner start, `process.py:38`. Here
    `subprocess.Popen` refuses a NUL byte, so the phase fails before its
    command starts. There the supervisor fails after the command started, on
    an image with an old Python. The fixes do not conflict, and neither item
    waits for the other.
  - `plans/follow-ups/tests-miss-argv-forwarding.md`: a weaker link,
    the same file, `crates/sandbox-interface/src/process_run.rs`. Its option D
    adds a request conversion there. The changes do not conflict.
  - `plans/follow-ups/browser-session-image-sources-pass-preparation.md`: the
    same function, `prepare_source`, and the same kind of defect: preparation
    accepts input that a later step refuses, after it has changed the source.
    That item uses `RuntimeConsumerRequired`, so it does not wait for the
    error choice here.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: its option
    D adds one shared builder of the image phase request, and option D here
    puts one validator of image commands in the interface crate. The two must
    choose one place for the phase rules, so option D there waits for the
    answer here.
  - `plans/follow-ups/image-probe-needs-unrelated-capabilities.md`: the same
    function. Option D here adds a conformance case to the shared image probe,
    which option A there exports. Neither item waits for the other.
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: the same
    section, Preparation Safety of `docs/sandbox-image-contract.md`, and the
    same image probe. Option D here adds a rule to that section and a NUL
    case to the probe. Option B there adds a sentence to that section, and
    option D there adds a browser-session case to the probe. Make the doc
    changes of both items in one branch. Neither item waits for the other.
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: a weaker
    link, the same harness flow. Option D here adds a case to the image probe
    that `exercise_backend` calls, and option C there regroups that call.
    Whichever change lands second keeps the case. Neither item waits for the
    other.
- **Recommendation:** A. It moves the existing failure before provider access
  in both adapters, with an error that names the caller's input, and it
  changes no shared rule. D best protects the codebase, because one
  validator and one contract rule keep every adapter in line.
- **Decision:** Cal decided on 5 December 2026 to apply option A, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because option A adds a new error at the shared
  interface boundary that no requirement covers, and consumers that match the
  enum exhaustively must handle it. One answer settles Boat and InstaBox.
