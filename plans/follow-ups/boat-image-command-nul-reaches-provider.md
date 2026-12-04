# NUL image commands reach provider access first

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 1
  finding 5 and its finding check. The final call of 2026-11-30 was fix after
  merge with the early check in the image phase, and the error type for the
  user. Options A, B, and C are the error options that the user received on
  2026-11-30.
- **Location:** `crates/sandbox-boat/src/backend/image_phase.rs:52-88`,
  `crates/sandbox-boat/src/backend/image_phase.rs:92-125`,
  `crates/sandbox-boat/src/backend/images.rs:43-48`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:38`,
  `crates/sandbox-interface/src/error.rs:13-15`,
  `docs/boat-runtime.md:216-217`.
- **Reason:** No variant of the shared `Error` enum fits the early refusal,
  and a new interface error is a choice for the user.

- **Terms:**
  - **Image preparation:** the `prepare_image` call of
    `SandboxImagePreparation`. Boat implements it in
    `crates/sandbox-boat/src/backend/images.rs`. It stages caller files in a
    source sandbox, runs setup and ordered verification, scrubs the source,
    and measures its size.
  - **Image command:** the setup script or one verification command of a
    `BackendPrepareImageRequest`. Boat runs each one with `/bin/sh -c` in
    the capture helper
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_capture.py`.
  - **Trusted runner:** the root Python runtime under
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/`. It starts each
    workload process with `subprocess.Popen` (`process.py:38`).
  - **Provider access:** the first Boat request of a call. For image
    preparation it is the source read in `image_source::require_ready`
    (`images.rs:48`).
- **Background:**
  - `docs/boat-runtime.md:216-217` says: "Every image command is validated
    before provider access." `crates/sandbox-boat/README.md:258-259` says
    that `prepare_image` validates every staged file and command before
    provider access.
  - `ImagePhaseRequest::new` (`image_phase.rs:52-88`) validates each image
    command before the source read and any file write. It checks the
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
  - On 2026-11-30 the final review call chose where the check lives. It
    rejects a NUL byte in the setup script and in each verification command
    inside `ImagePhaseRequest::new`. Its regression test sees zero provider
    requests, as the size test does. It refuses no request that can succeed
    today. It only moves an existing failure to before provider access. Only
    the error type stays open.
  - The call did not choose these other places for the check. Each adds a
    refusal or a requirement that the contracts do not state, so each needs
    the user:
    - A NUL check for every Boat process argument in `validate_common`. Today
      a NUL argument on the general Boat process API fails late, with a
      `TransportFailure` outcome or a `BackendUnavailable` error. After this
      change, it fails early with a refusal that the process contract does
      not state. Effort: Small.
    - A rule "no argument contains a NUL byte" in
      `docs/sandbox-process-contract.md`, with one interface-owned argument
      validator that both adapters run before provider access. It changes a
      shared requirement and the E2B direct-process behaviour. It is the wider
      fix of the class, because one rule then covers both adapters, also when
      the runner later refuses another byte. Effort: Medium.
    - A rule "every image command passes validation before provider access"
      in `docs/sandbox-image-contract.md`, with one interface-owned validator
      of `BackendPrepareImageRequest` that both adapters call.
      `plans/follow-ups/e2b-image-commands-skip-early-validation.md` holds
      this rule as its option C. Effort: Medium.
    - A checked argument type for Boat process and image requests that cannot
      hold a NUL byte. It is the structural form of the Boat-wide check, so it
      adds the same refusal on every Boat process path. Effort: Medium.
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
    (`images.rs:67-84`). A refused command never runs.
  - The `Error` enum has no `#[non_exhaustive]` attribute
    (`error.rs:13-15`). A consumer outside the crate that matches it
    exhaustively must handle each new variant.
- **Problem:** An image command with a NUL byte passes the early validation.
  Image preparation then writes the staged files and runs the earlier phases
  before the trusted runner fails, and the caller gets `BackendUnavailable`.
  This breaks the promise in `docs/boat-runtime.md:216-217`.
- **Impact if no action:** A request that can never succeed still changes the
  source sandbox, and the caller sees a provider outage instead of an error
  in its own input. The case stays rare, because it needs a malformed
  command.
- **Root question:** Which typed error tells the caller that image
  preparation refused an image command with a NUL byte, before provider
  access?
- **Options:**
  - **A.** Return a new interface error for caller input that is not valid.
    The error names the field, for example the setup script or the index of
    the verification command. Effort: Small. Cost: a new public variant of
    the shared `Error` enum, which exhaustive matches outside the crate must
    handle.
  - **B.** Return a close existing variant. Effort: Small.
    `ImageSetupFailed` or `ImageVerificationFailed` with `command: None`
    names the phase and the index without an interface change. The caller
    then cannot tell a refused command from a command that ran and failed,
    and the adapter attaches the retained source although no phase ran.
    `InvalidLength` and `InvalidProcessRunContext` name the wrong check or
    the wrong field.
  - **C.** Keep the gap. The command keeps failing late with
    `BackendUnavailable`, and the doc promise stays false for a NUL byte.
    Effort: Small.
- **Left out:**
  - Return `BackendUnavailable` before provider access. It fails the goal,
    because the caller still sees a provider outage for an error in its own
    input.
  - Return `Error::Internal`. It fails the goal, because it reports a fault
    of the adapter, not of the caller's input.
  - An error type that only the Boat crate knows. It fails the goal, because
    `prepare_image` returns the shared `Error` of `sandbox-interface`
    (`images.rs:13-16`).
- **Wider fix:** A. A general error for caller input that is not valid gives
  each later input refusal a typed home, so no refusal must borrow a variant
  with another meaning. The wider fix of where the check lives, a shared rule
  for arguments, is in **Background**, and it needs its own decision.
- **Previous examples:** Commit `1ac4837` moved the size check of every image
  command before provider access, after a review found that an oversized
  verification command reached the source first.
- **Related:**
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    class in the E2B adapter. Its option C, the shared image rule, would also
    close this item. Its NUL refusal waits for the error that the user
    chooses here.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: the same
    file, `crates/sandbox-interface/src/error.rs`, and the same kind of
    problem: a caller gets `BackendUnavailable` for a cause that is not a
    provider outage. Its options B and C add typed variants to `Error`, as
    option A here does. If the user chooses both, give the new variants one
    naming scheme.
  - `docs/sandbox-terminal-screen-contract.md`, "Terminal Bounds And Storage":
    both adapters check one shared terminal input limit before provider access.
    The shared argument rule in **Background** would follow the same pattern.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: it changes
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`,
    which this item cites only as evidence. The fixes do not conflict.
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`: the same code,
    `validate_common` in `crates/sandbox-boat/src/process/settings.rs`. Its
    option B moves the argv size check into one interface-owned function
    that both adapters call. The shared argument validator in **Background**
    here would add the NUL rule to that function. Neither item waits for the
    other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    a weaker link, the same runner start, `process.py:38`. Here
    `subprocess.Popen` refuses a NUL byte, so the phase fails before its
    command starts. There the supervisor fails after the command started, on
    an image with an old Python. The fixes do not conflict, and neither item
    waits for the other.
  - `plans/follow-ups/tests-miss-argv-forwarding.md`: a weaker link,
    the same file, `crates/sandbox-interface/src/process_run.rs`. Its option D
    adds a request conversion there. The changes do not conflict.
- **Recommendation:** A. It moves the existing failure before provider access
  with an error that names the caller's input, and it changes no shared rule.
- **Action:** ask the user, because option A adds a new error at the shared
  interface boundary that no requirement covers, and consumers that match the
  enum exhaustively must handle it.
