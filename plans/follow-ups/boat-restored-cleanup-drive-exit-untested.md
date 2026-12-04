# Unconfirmed drive helper exit has no test

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #20, a problem outside the
  scope that the finding check of review finding 9 of round 2 found on
  2026-11-28. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:57`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore.py:40`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore_tests.rs:18`.
- **Reason:** The diff that the review covered did not change the drive
  helper stop, so the branch left its missing test for a later change.

- **Terms:**
  - **Restored cleanup:** the trusted root action `terminal-restore-cleanup`
    (`terminal_cleanup.py:77-105`). After a restore, it stops the inherited
    terminal supervisors, removes the terminal storage, unmounts
    `/drives/me`, stops the drive helpers, and removes `/tmp/sandbox-drive`.
  - **Drive helper:** an inherited `sandbox-drive-*` credential process that
    serves the drive mount.
- **Background:**
  - `terminal_stop_drive_helpers` (`terminal_cleanup.py:50-58`) sends TERM
    with `pkill -f`, then polls `pgrep -f` 20 times at 0.1-second steps. It
    does the same with KILL. If `pgrep` still finds a helper after the KILL
    poll, it raises `TimeoutError` at line 58, and restored cleanup exits
    with code 49.
  - The rule is E2B's: "Both image scrub and restored-terminal cleanup also
    stop inherited `sandbox-drive-*` credential helpers with bounded
    TERM/KILL polling and fail unless their exit is confirmed"
    (`docs/e2b-terminals-images-and-screens.md:92-94`). Boat applies it "as on E2B"
    (`docs/boat-runtime.md:200-202`).
  - The real-UID script `terminal_restore.py` runs restored cleanup in a
    mount and PID namespace. Its normal run makes the drive helper ignore
    TERM, so cleanup reaches KILL, and the helper ends with `-SIGKILL`.
  - Its `pgrep_failure` case (`terminal_restore.py:40-63`) binds a wrapper
    over `/usr/bin/pgrep`. The wrapper sends `pkill` calls to a saved copy
    of the real binary and makes every `pgrep` call exit 2. Cleanup then
    fails at its first `pgrep` check, before KILL, with exit 49. The case
    checks that the terminal storage is gone and the drive directory stays.
  - On the development host, with procps-ng 4.0.4, `/usr/bin/pkill` is a
    symlink to `pgrep`. So a fake bound at `/usr/bin/pgrep` also replaces
    `pkill`, and the wrapper selects by `argv[0]` for that reason.
  - `terminal_restore_tests.rs:8-21` runs the script once for each case
    through `run_restore_fixture`.
- **Problem:** No test reaches the case where `pgrep` still finds a drive
  helper after the KILL poll. The finding check traced the three cases of
  the script and found that every test would still pass if `return`
  replaced `raise TimeoutError()` at `terminal_cleanup.py:58`.
- **Impact if no action:** A change can drop the exit confirmation of
  restored cleanup without a failing test. Cleanup then removes the drive
  directory while a credential helper can still write to it.
- **Root question:** How do the tests prove that restored cleanup fails, and
  keeps the drive directory, when it cannot confirm that the drive helpers
  exited?
- **Options:**
  - **A.** Add a case to `terminal_restore.py` with a new `pgrep` wrapper.
    It sends `pkill` calls to the saved real binary, and every `pgrep` call
    reports a match with exit 0. Effort: Small.
    - Assert exit 49 with empty output, the terminal storage gone, the drive
      directory kept, and the helper ended by KILL.
    - The KILL assertion tells this case apart from `pgrep_failure`, which
      stops before KILL.
    - The case adds about 4 seconds of product polling. That fits the
      10-second timeout of each cleanup run in the script and the 20-second
      outer `timeout` of `namespace_python`.
  - **B.** Keep a real drive-helper fixture alive after KILL with ptrace, as
    the image case `scrub_survivor` does
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:244-265`).
    No fake tool is needed. Effort: Medium.
    - Cost: ptrace in the namespace fixture. The test must release the
      traced process on every path, or it leaves a stopped process behind.
  - **C.** Test it through the shared stop of
    `plans/follow-ups/boat-drive-helper-stop-not-shared.md`. After that
    change, one survivor test of the shared stop runs through the
    restored-cleanup entry. Effort: Medium.
    - Cost: the test waits for that item, which has the effort Medium too.
- **Left out:**
  - A unit test of `terminal_stop_drive_helpers` with stubbed commands: it
    tests a private helper, not the action that callers run. The `testing`
    skill rules that out, and the test also needs a new harness.
  - A live Boat test: it needs credentials, and the namespace fixture
    already runs the real action with real mounts and processes.
- **Wider fix:** C. With one shared stop, one survivor test covers the image
  scrub and restored cleanup.
- **Previous examples:** The image scrub already tests its unconfirmed exit
  with `scrub_survivor`. Commit `1e20825` of 2026-11-28 added the
  `pgrep_failure` case for the drive removal order.
- **Related:**
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same code.
    That item replaces `pkill` and `pgrep` in restored cleanup with the
    shared pidfd stop. If it lands first, use C. Otherwise apply A now and
    move the case to the shared stop with that item.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same test file. The new case of option A here runs through
    `run_restore_fixture` in
    `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore_tests.rs`.
    Option C of that item replaces the copied supervisor launch form of that
    function (`terminal_restore_tests.rs:38-39`). The changes do not
    conflict.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    same exception. The storage-lock wait and the drive-helper stop both
    raise a plain `TimeoutError`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:55`,
    `terminal_cleanup.py:58`). That item gives
    only the lock timeout a new exit code, so the drive-helper stop keeps
    exit 49, which the case of option A here checks. Neither item waits for
    the other.
- **Recommendation:** A. It proves the exit confirmation with one Small case
  that reuses the existing wrapper pattern.
- **Action:** fix after merge, apply A, because the drive helper stop is
  older than the reviewed diff, and the case needs no product change.
