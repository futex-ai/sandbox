# E2B scrub can stop its own shell

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds a problem outside the scope that the finding check of review
  finding 24 found at `crates/sandbox-e2b/src/backend/image_realization.rs:26`.
- **Location:** `crates/sandbox-e2b/src/backend/image_realization.rs:22-42`,
  `crates/sandbox-e2b/src/backend/image_realization.rs:163-170`,
  `crates/sandbox-e2b/src/backend/image_command_diagnostic.rs:20-40`,
  `crates/sandbox-e2b/src/runtime_conventions.rs:52-65`,
  `crates/sandbox-e2b/src/runtime_conventions.rs:165-173`.
- **Reason:** The branch that found it changed only the Boat adapter, and
  the case needs an image process name that equals the name of the shell.

- **Terms:**
  - **Image process names:** the helper name and the agent name in
    `E2bRuntimeConventions` that the scrub stops before the size
    measurement. `with_image_process_names` sets them, at
    `runtime_conventions.rs:52-65`.
  - **Scrub shell:** the `/bin/sh -c` process that runs the scrub script
    `QUIESCE_AND_SCRUB` as the workload.
  - **pidfd:** a Linux descriptor that refers to one process, also after the
    system reuses its PID.
  - **Launch chain:** a stop helper and each of its ancestor processes, each
    held by a pidfd. The Boat scan builds it at
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:62-75`.
- **Background:**
  - `run_phase` runs the scrub script with `/bin/sh -c`, at
    `image_command_diagnostic.rs:20-40`. `scrub_command` passes the two
    configured names as positional arguments, at
    `image_realization.rs:163-170`.
  - `stop_named_process` runs `pkill -TERM -x -- "$sandbox_process_name"`,
    polls `pgrep -x`, and escalates to `pkill -KILL -x`, at
    `image_realization.rs:24-41`. `pkill` excludes only its own process, not
    the shell that started it.
  - `valid_process_name` accepts a name of ASCII letters, digits, `-`, `_`,
    and `.`, at `runtime_conventions.rs:165-173`. So `sh` is a valid name.
  - On a Debian or Ubuntu image, `/bin/sh` is `dash`, and the process name
    of the scrub shell is `sh`.
  - A run on 2026-11-30 in an isolated PID namespace showed the effect. The
    command
    `unshare -r -p -f --mount-proc /bin/sh -c '/bin/sh -c "pkill -TERM -x -- sh || true; echo survived"; echo "inner exit=$?"'`
    printed `Terminated` and `inner exit=143`. The inner shell never printed
    `survived`.
  - `docs/e2b-adapter.md:428-430` says that the scrub "fails unless both
    names are gone before size measurement".
  - E2B already runs a trusted Python helper on the workload connection for
    cache cleanup, through `trusted_python::command_args`, at
    `crates/sandbox-e2b/src/backend/image_cache_cleanup.rs:12-26`.
  - Boat had the same class of defect. Commit `ab7a58c` of 2026-11-29 made
    the shared Boat process scan exempt the scrub's own launch chain while a
    held pidfd identifies each process, at
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:62-90`.
- **Problem:** When a configured image process name is `sh`, the first
  `pkill` of that name sends TERM to the scrub shell itself. The shell ends
  with exit 143, and the scrub phase fails.
- **Impact if no action:** Image preparation fails on every source for that
  configuration, maybe after it already stopped the processes of the other
  name. The error does not name the cause.
- **Root question:** How does the E2B scrub stop every process with a
  configured name, but never its own shell?
- **Options:**
  - **A.** Keep the shell script, and skip the scrub shell. Effort: Small.
    - List the PIDs with `pgrep -x` into a file that the main shell reads.
      A pipe or a command substitution starts a subshell that is also named
      `sh`, so do not use one.
    - Skip `$$`, and send each signal with `kill`. Keep the bounded waits
      and the final check.
    - Risk: the system can reuse a PID between the list and the signal.
  - **B.** Refuse shell names, such as `sh`, `dash`, and `bash`, in
    `valid_process_name`. It adds a new rejection, so it needs the user. No
    list can know every shell name. Effort: Small.
  - **C.** Move the named-process stop into a trusted Python helper on the
    workload connection. Effort: Medium.
    - The helper selects processes by name and holds a pidfd for each
      target. It exempts its own launch chain and confirms each exit, as the
      Boat scan does.
    - Keep the TERM and KILL escalation, the bounded waits, and the final
      check. Keep the phase error of the scrub.
    - Add a test that runs the helper with the name `sh` in an isolated PID
      namespace.
    - E2B has no host test setup for image helpers. The nearest one is the
      Linux resize test, `crates/sandbox-e2b/tests/screen_resize_deadline.rs`,
      whose support module runs a trusted script with `/usr/bin/python3`
      (`crates/sandbox-e2b/tests/support/resize_supervisor.rs:79-100`). Put
      the new test in a new integration test file under
      `crates/sandbox-e2b/tests/` with the same pattern.
- **Left out:**
  - Run the script with another interpreter, such as `bash`. The same
    failure moves to that name.
  - Change nothing. Each preparation keeps failing for a deployment that
    names an image process `sh`.
- **Wider fix:** C. A stop that exempts its own launch chain by process
  identity cannot select itself, for any name.
- **Previous examples:** Commit `ab7a58c` of 2026-11-29 fixed the same class
  in the Boat scrub, where a configured name `python3` matched the scrub
  itself.
- **Related:**
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same E2B
    script. The trusted helper of option C can sit next to the shared scrub
    asset of that item. Neither item waits for the other.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: the same
    file, `image_realization.rs`. The changes do not conflict.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    phase runner, `run_phase` in `image_command_diagnostic.rs`. The changes
    do not conflict.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same cause
    in Boat. Boat restored cleanup stops drive helpers with `pkill` and
    `pgrep`, with no launch-chain exemption. Its option B makes one pidfd
    stop module for Boat. Option C here makes no third copy if it reuses the
    Boat pidfd stop. Since 1 December 2026, that stop, `image_processes.py`,
    is in `sandbox-runtime-assets`, and E2B already depends on that crate
    (`crates/sandbox-e2b/Cargo.toml:12`). E2B does not run that stop today.
    One stop for both adapters would live in that crate.
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: the same
    paragraph of `docs/e2b-adapter.md`. That item replaces the two recovery
    sentences at lines 425-428, which end on the line where the scrub text
    at lines 428-430 starts. The edits do not conflict.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: a weaker link. Its
    option E makes one stop routine for the shared helpers, and it keeps the
    descriptor stop of `image_processes.py` that option C here can reuse.
    Neither item waits for the other.
- **Recommendation:** C. It removes the self-match by process identity, with
  no new rejection, and it matches the tested Boat stop.
- **Action:** fix after merge, apply C, because the case needs an image
  process named `sh`, and the branch that found it did not change E2B.
