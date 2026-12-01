# Boat resize deadline test loses the child status

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, a workspace gate run of its
  first review fix round.
- **Location:** `crates/sandbox-boat/tests/trusted_runtime/screen_resize_deadline_tests.rs:10-34`
  (`shipped_resize_supervisor_kills_the_helper_and_child_at_deadline`) and
  its fixture `crates/sandbox-boat/tests/trusted_runtime/screen_resize_deadline.py:48-91`.
- **Reason:** The test belongs to the Boat crate, which the branch that saw
  the failure may not change.

- **Terms:**
  - **Resize supervisor:** the shipped Python helper
    `crates/sandbox-boat/src/runtime/screen_resize_supervisor.py`, which runs
    a screen resize in its own process group and kills the group at its
    deadline.
  - **Child subreaper:** a Linux process that receives the orphaned
    descendants of its children, so that it can reap them.
- **Background:** The test runs the shipped supervisor under a fixture. The
  fixture makes itself a child subreaper (`screen_resize_deadline.py:50-53`)
  and starts the supervisor. The supervisor starts a helper, and the helper
  starts a child and waits for it with `sys.exit(child.wait())` (line 61).
  At the deadline, the supervisor sends `SIGKILL` to the process group and
  waits only for the helper (`screen_resize_supervisor.py:39-44`). The
  fixture then reaps the child with `waitpid`, and its `reap` returns `None`
  when it finds no such child (lines 86-91). The test expects
  `supervisor_status: 124`, `helper_reaped_by_supervisor: true`, and
  `child_status: -9`.
- **Problem:** One run of `cargo xtask check` on 1 December 2026 failed with
  "assertion `left == right` failed: deadline expiry must kill both members
  of the resize process group": the report had `child_status: null` in
  place of `-9`, and the other fields matched. The test passed alone, in the
  next complete gate run, and in the two complete gate runs after that. It
  also passed in the two complete gate runs before the failure. The cause:
  when the child dies first, the helper's `child.wait()` reaps it before the
  `SIGKILL` stops the helper, so the fixture finds no child to reap.
- **Impact if no action:** The complete gate fails at random, and a person
  must rerun it.
- **Root question:** How does the test observe that the deadline killed the
  child, when another process can reap the child first?
- **Options:**
  - **A.** In the fixture's helper, wait for the child with
    `os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOWAIT)` in place of
    `child.wait()`, so that the helper never reaps the child. The killed or
    exited helper leaves the child to the fixture, the child subreaper,
    which reaps it and reads `-9`. Only test code changes, and the
    assertion stays exact. Cost: the fixture's helper no longer reaps its
    child, which a real helper does; the test checks the supervisor, not
    the helper. Effort: Small.
  - **B.** Accept `null` when a separate check proves that the child process
    no longer exists. Cost: it weakens the assertion, which needs the user.
    Effort: Small.
- **Left out:** A retry of the test hides the race. A longer wait does not
  stop the helper from reaping the child first. A status file or a pipe from
  the helper fails, because the same `SIGKILL` kills the helper, and a pipe
  cannot carry the `-9` status.
- **Wider fix:** None, because the flaky-test rule of the `testing` skill
  already covers this class.
- **Previous examples:** `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`
  records an earlier race in the tests under
  `crates/sandbox-boat/tests/trusted_runtime/`.
- **Related:** `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`
  names this test, which commit `f38453e` added. Its option B removes the
  supervisor script, so this test must be rewritten when B is done, and A
  here is then moot.
- **Recommendation:** A. It keeps the exact assertion and removes the race.
- **Action:** fix after merge, apply A, because the Boat crate is outside
  the branch that saw the failure.
