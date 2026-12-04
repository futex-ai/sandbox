# Old-Python image fails after the caller command

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, a problem outside the
  scope that the finding check of review round 1 finding 6 found.
- **Location:** `crates/sandbox-boat/README.md:211-213`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:38-68`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:137`.
- **Reason:** The README sentence and the helpers are older than the reviewed
  diff, and the case needs an image whose Python is older than 3.9.

- **Terms:**
  - **Caller code:** the command, the terminal shell, or the image setup
    script that a caller asks Boat to run.
  - **Bootstrap:** the first trusted helper of every attempt. It prepares the
    staging, the root state, the workspace, and the workload account before
    the bundle loads. Boat runs it in `Attempt::initialize`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:57-103`, the command
    at `:78`), which `Attempt::prepare` (`:39-55`) calls.
  - **Process supervisor:** the trusted root action `supervise` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`. It
    starts the caller command as the workload and streams its output.
- **Background:**
  - `crates/sandbox-boat/README.md:211-213` says: "The base image needs
    absolute Python 3, sudo, useradd, and standard Linux PID and
    file-descriptor support. Every helper uses isolated Python with site
    startup disabled. Incompatible runtime images fail before caller code
    starts." No protocol doc under `docs/` states a Python version for the
    image.
  - The shared helpers use Python 3.9 features. Python added each of these
    in 3.9:
    - `os.pidfd_open`, at `process.py:68`, `common.py:190` and `:229`,
      `terminal.py:41` and `:124`, `terminal_pty.py:69` and `:105`,
      `terminal_identity.py:157`, `terminal_cleanup.py:92`, and
      `image_processes.py:66` and `:93`
    - `signal.pidfd_send_signal`, at `common.py:201` and `:208`,
      `terminal_pty.py:74`, `terminal_control.py:211`, and
      `image_processes.py:121`
    - `os.waitstatus_to_exitcode`, at `terminal.py:138` and
      `terminal_pty.py:188`
    - `bytes.removesuffix`, at `image_scrub.py:18`
  - All these files are in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/`. A search of
    the helper sources for common Python 3.10 features found none.
  - Bootstrap uses none of these features, so it succeeds on an image whose
    `/usr/bin/python3` is 3.8.
  - The process supervisor then starts the caller command with
    `subprocess.Popen` (`process.py:38-42`) and copies its output
    (`:48-67`). After the output ends, it calls `os.pidfd_open` (`:68`).
    Python 3.8 has no such function, so the call raises `AttributeError`.
  - The `finally` block of the supervisor then kills the process group with
    `os.killpg` and reaps the child (`process.py:82-96`). The loader turns
    the error into exit 49
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:140-145`).
    The stream then ends without a success event.
  - A streamed process then gets `ProcessStreamOutcome::TransportFailure`
    from the Boat stream reader
    (`crates/sandbox-boat/src/process/reader.rs:144-145`, `:180-188`).
  - Image preparation runs the setup script and each verification command
    through the same supervisor. It sends `/usr/bin/python3` with the capture
    wrapper to `stream_process`
    (`crates/sandbox-boat/src/backend/image_phase.rs:57-62`, `:94`). When
    that stream fails, the image phase returns `BackendUnavailable`
    (`image_phase.rs:122-125`).
  - A terminal shell can also start before the failure. The terminal
    supervisor writes the gate byte (`terminal.py:194`) before its first
    `os.pidfd_open`, which it reaches through `terminal_serve` (`:196`,
    `:124`). The recorder reads that byte and forks the shell
    (`terminal_pty.py:174-179`) before its own call to `os.pidfd_open`
    (`:105`).
  - Python 3.8 reached its end of life in October 2024.
  - The real-account tests of `sandbox-runtime-assets` run the helpers with
    the host `/usr/bin/python3`. CI runs the gate on `ubuntu-22.04`, whose
    `/usr/bin/python3` is 3.10, the test minimum of
    `crates/sandbox-runtime-assets/README.md:224`. So the gate never runs a
    helper on a Python older than 3.9, and it cannot find this problem.
- **Problem:** On an image whose `/usr/bin/python3` is older than 3.9, a
  process, an image phase, or a terminal fails only after caller code has
  started. The README says that an incompatible image fails before caller
  code starts.
- **Impact if no action:** A caller gets `TransportFailure` for a streamed
  process, or `BackendUnavailable` for an image phase, after its command
  already ran and changed the sandbox. A terminal shell can start before the
  failure. The README says that this cannot happen, so an operator looks for
  a transport fault.
- **Root question:** How does Boat refuse an image whose Python cannot run
  the helpers, before any caller code starts?
- **Options:**
  - **A.** Check the Python version in bootstrap, which runs first in every
    attempt. Bootstrap refuses an image whose `/usr/bin/python3` is older
    than 3.9, before any caller code. Name the minimum version in the README
    sentence. Effort: Small.
    - Add a real-account case that runs bootstrap with a lower version and
      expects the refusal. A prologue can replace `sys.version_info` before
      bootstrap runs, as `CLOCK_PROLOGUE` replaces `time.monotonic`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/screen_resize_deadline.py:11-29`).
    - Cost: one more check and one more bootstrap failure. The README already
      promises that failure, so A adds no new kind of failure.
  - **B.** Narrow the README: name Python 3.9 as the minimum, and remove the
    sentence that incompatible images fail before caller code starts.
    Effort: Small.
    - Cost: the README then states a weaker guarantee, so B needs the user.
  - **C.** Replace the Python 3.9 features with `ctypes` calls, so that the
    helpers also run on Python 3.8. Effort: Medium.
    - Cost: more trusted code for an interpreter that is out of support, and
      a later helper can again use a newer feature.
- **Left out:**
  - A check in the process supervisor only, before `Popen`. Image setup runs
    through the same supervisor, but the terminal path does not. A check in
    bootstrap covers every path at the same cost.
  - Change nothing. The README sentence stays false.
- **Wider fix:** A. One check in the first step of every attempt covers each
  helper that needs a newer Python later.
- **Previous examples:** A review of this branch on 1 December 2026 found a
  namespace test fixture that needed Python 3.12, which is newer than the
  documented test minimum. Commit `e463cdb` fixed it with `ctypes` calls.
  That case concerned the test host, not the sandbox image.
- **Related:**
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    file, `bootstrap.py`. Its option C changes how bootstrap creates its
    directories, and option A here adds a version check at the start of
    bootstrap. The changes do not conflict, and neither item waits for the
    other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    launch path. Bootstrap starts through the product launcher
    `/usr/bin/python3 -I -S`. A test of that item that runs the product
    bootstrap command also runs the version check of option A here. Neither
    item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: a weaker link,
    the same file, `bootstrap.py`. Its option D adds the removal of expired
    attempts to bootstrap, and option A here adds a version check at its
    start. The changes do not conflict, and neither item waits for the
    other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: a weaker
    link, the same runner start, `process.py:38`. There `subprocess.Popen`
    refuses a NUL byte, so the phase fails before its command starts. Here
    the supervisor fails after the command started. The fixes do not
    conflict, and neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same file, `process.py`. Its option B changes the runner,
    which holds the failing call at `process.py:68`. A check in bootstrap
    does not depend on that change, and neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a weaker
    link, the same file, `bootstrap.py`. Its option C adds the reclaim of
    expired attempts to bootstrap. The changes do not conflict.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: a weaker link, the
    same file, `reader.rs`, which this item cites only as evidence. The
    changes do not conflict.
- **Recommendation:** A. One small check makes the README promise true.
- **Action:** fix after merge, apply A, because the README sentence and the
  helpers are older than the reviewed diff, and A adds no new kind of
  failure.
