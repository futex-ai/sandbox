# Boat resize deadline test fails now and then

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The Agent37 work met this Boat
  test failure in its gate runs and in CI, and it changed no Boat file.
- **Location:** `crates/sandbox-boat/tests/trusted_runtime/screen_resize_deadline.py:55-62`,
  `crates/sandbox-boat/tests/trusted_runtime/screen_resize_deadline.py:73-91`,
  `crates/sandbox-boat/tests/trusted_runtime/screen_resize_deadline_tests.rs:10-34`.
- **Reason:** The test and its fixture belong to the Boat crate, which the
  Agent37 branch did not change.

- **Terms:**
  - **Resize supervisor:** the Python script that starts the screen helper in
    its own session and kills the helper's process group at its cutoff. Boat
    ships it at `crates/sandbox-boat/src/runtime/screen_resize_supervisor.py`.
  - **Subreaper:** a process marked with `PR_SET_CHILD_SUBREAPER`. Linux gives
    it the orphaned descendants, so that it can reap them.
- **Background:**
  - The real-account test
    `shipped_resize_supervisor_kills_the_helper_and_child_at_deadline`
    (`screen_resize_deadline_tests.rs:10-34`) runs the fixture
    `screen_resize_deadline.py` as the workload account.
  - The fixture marks itself as a subreaper (`:48-53`). It starts the shipped
    resize supervisor. The supervisor starts a helper in a new session, and
    the helper starts a child. A clock prologue moves the supervisor past its
    cutoff, so the supervisor kills the helper's group and reports 124.
  - After the supervisor exits, the fixture calls `reap` for the helper and
    for the child (`:73-91`). `reap` returns null when `os.waitpid` raises
    `ChildProcessError`. The test expects `"child_status": -9`.
  - The helper ends with `sys.exit(child.wait())` (`:61`).
  - The failure text:

    ```text
    assertion `left == right` failed: deadline expiry must kill both members of the resize process group
      left: Object {"child_status": Null, "clock_advanced": Bool(true), "helper_reaped_by_supervisor": Bool(true), "supervisor_status": Number(124), "uid": Number(2)}
     right: Object {"child_status": Number(-9), "clock_advanced": Bool(true), "helper_reaped_by_supervisor": Bool(true), "supervisor_status": Number(124), "uid": Number(2)}
    ```

  - During the Agent37 work, the test failed in local `cargo xtask check`
    runs and in the first CI run of the Agent37 terminal pull request. Each
    rerun passed. On 2 December 2026, 10 isolated runs of
    `cargo test --locked -p sandbox-boat --test trusted_runtime shipped_resize_supervisor_kills_the_helper_and_child_at_deadline`
    failed 3 times with this text.
  - Source, confirmed at the code: the group kill can end the child before
    the helper. The helper's `child.wait()` then reaps the child before the
    helper's own `SIGKILL` ends it. The fixture, the subreaper, then finds no
    child to reap.
  - Commit `b1a3aa6` of 2026-12-01 on the branch
    `calummoore/instabox-shared-helpers-and-fixes-n11o` fixed the same race
    in the shared copy of this test. The helper observes the child's exit
    with `os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOWAIT)` and ends
    with `os._exit`, so only the fixture reaps the child. The assertions did
    not change. That commit counted 4 failures in 10 runs before the change
    and none in 10 runs after it.
  - The Agent37 crate carries that fixed copy at
    `crates/sandbox-agent37/tests/trusted_runtime/screen_resize_deadline.py:61-64`.
    It passed 10 of 10 isolated runs on 2 December 2026. So the Agent37 copy
    of the test is not flaky.
  - The shared-helper branch also moves this test out of the Boat crate into
    `crates/sandbox-runtime-assets/tests/trusted_runtime/`.
- **Problem:** The Boat test fails in about one run in three because its
  fixture races the helper for the child's exit status. The product code is
  not at fault.
- **Impact if no action:** `cargo xtask check` and CI fail now and then on a
  test that the change under review did not touch, and each failure costs a
  rerun.
- **Root question:** How does the fixture observe the child's exit without a
  race with the helper?
- **Options:**
  - **A.** Copy the helper change of commit `b1a3aa6` into the Boat fixture:
    observe the child's exit with `WNOWAIT` and end with `os._exit`. Effort:
    Small. When the shared-helper branch merges, it deletes the Boat copy of
    the test, so that merge resolves the change by the deletion.
  - **B.** Wait for the shared-helper branch, which carries the fix and moves
    the test. Effort: Small. The gate stays flaky until that merge.
- **Left out:** A retry of the test: it hides the race and keeps a flaky
  test in the gate.
- **Wider fix:** None. The flaky-test rule of the `testing` skill already
  holds the class.
- **Previous examples:** Commit `b1a3aa6` fixed the same race in the shared
  copy.
- **Related:** `plans/follow-ups/agent37-copied-trusted-runtime.md`: the
  Agent37 crate holds the fixed copy of this fixture until that swap.
  Neither item waits for the other.
- **Recommendation:** A. It removes the flaky failure from the gate now with
  a proven change.
- **Action:** fix after merge, apply A, because the test belongs to the Boat
  crate, which this branch does not change.
