# Boat resize cleanup can miss the helper group

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 1
  findings 2 and 102 and their finding checks. The final call of 2026-11-30
  applies option B to both findings in one follow-up. Option B here is
  option B of both findings. Option A is option A of finding 102, option C is
  option C of finding 102, option D is option D of the check of finding 102,
  option E is option A of finding 2, and option F is option D of the check of
  finding 2. The options keep these letters, so they are not in effort order.
- **Location:** `crates/sandbox-boat/src/backend/screens.rs:137-174`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py:18-23`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:13-96`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:177-244`,
  `crates/sandbox-boat/src/process/reader.rs:46-165`,
  `crates/sandbox-boat/src/process/cleanup.rs:32-39`.
- **Reason:** Both findings are Medium and Rare, and the fix moves resize
  supervision into the trusted runner with new frames and real-UID tests,
  which is more than a day of work.

- **Terms:**
  - **Resize supervisor:** the trusted Python script
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py`.
    The adapter sends it as an argument of `/usr/bin/python3 -I -S -c`. It
    starts the template screen helper and reports one of the proven
    outcomes.
  - **Trusted runner:** the root Python runtime under
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/`. It starts
    each workload process as its child, streams the output, and stops the
    child. `process.py` holds its `supervise` loop.
  - **Termination allowance:** the fixed 3 seconds, `TERMINATION_ALLOWANCE`
    at `crates/sandbox-boat/src/backend/screens.rs:25`. The adapter keeps
    this time between the end of the helper's time and the caller's deadline
    for the group stop and its report.
  - **Proven outcomes:** a normal supervisor exit with status 0, 3, or 124.
    Status 0 means that the helper succeeded before the cutoff. Status 3
    means that the helper failed before the cutoff. Status 124 means that
    the supervisor sent `SIGKILL` to the helper's process group and reaped
    the helper.
  - **Session fence:** the guard that the caller keeps while an old resize
    can still run. `ScreenViewportResizeUnconfirmed` tells the caller to
    keep it.
- **Background:**
  - `docs/sandbox-terminal-screen-contract.md:82-84` says: "An adapter that
    cannot confirm resize process termination returns
    `ScreenViewportResizeUnconfirmed`; the caller must retain its session
    fence and arrange cleanup."
  - `docs/boat-runtime.md:235-238` says that every Boat resize runs under the
    trusted supervisor and accepts only the three proven outcomes that
    `docs/e2b-terminals-images-and-screens.md:117-136` defines. On 2026-11-24 the user chose that
    rule for E2B. The Boat adapter copies the E2B supervisor, and both
    deadline modes keep 3 seconds for cleanup.
  - `resize` at `screens.rs:137-174` takes the time left until
    `deadline_at`, at most 18 seconds, as the call deadline. Without
    `deadline_at`, the call deadline is 15 seconds. It subtracts the
    allowance to get the execution budget (`screens.rs:148-152`). It sends
    that budget in milliseconds as an argument of the supervisor
    (`screens.rs:160`). The shared function `supervisor_arguments` builds
    that argument list
    (`crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:13-30`).
    It puts the budget in milliseconds after the supervisor text (`:24`).
  - The call then runs the streaming process path: the access gate, the
    staging of the attempt, the detached start, the attach, and the
    `release` step (`crates/sandbox-boat/src/process/execution.rs:30-82`,
    `reader.rs:46-165`). These steps can wait until the final deadline. The
    check at `screens.rs:170-172` runs before the adapter polls the lazy
    stream, so it does not bound the start, the attach, or the release.
  - The supervisor sets its cutoff to "now plus the budget" when Python
    starts (`screen_resize_supervisor.py:18`). It starts the helper with
    `start_new_session=True` (`screen_resize_supervisor.py:19-23`), so the
    helper has its own session and process group.
  - The trusted runner also starts the supervisor in a new session
    (`process.py:38-42`). The runner's own timer counts the request deadline
    from the start of the runner (`process.py:15`, with `timeout_ms` from
    `execution.rs:67`). The runner starts the child only after `release`
    (`process.py:28`).
  - The runner stops the child at its own timer (`process.py:53-54`). Its
    `finally` block then sends `SIGKILL` to the supervisor's group with
    `os.killpg` (`process.py:82-96`). On `terminate` (`process.py:180-183`),
    the runner calls `terminate_group` (`common.py:211-244`). It sends
    `SIGKILL` to each member of the supervisor's group and then to the
    supervisor (`signal_group_members`, `common.py:177-208`). The adapter
    sends `terminate` when the stream ends before the process end. This
    includes the adapter deadline and a dropped call (`cleanup.rs:32-39`,
    `crates/sandbox-boat/src/process/wait.rs:34-50`).
  - These paths end in `DeadlineExpired` or `TransportFailure`, which map to
    `ScreenViewportResizeUnconfirmed` (`screens.rs:199`, `screens.rs:203`). A
    dropped call returns nothing. So the caller keeps its fence. The finding
    checks found no path that gives a false proof.
  - Status 124 stays valid proof. Every group member runs as the workload
    account with no new privileges (`process.py:8-10` and `:42`,
    `common.py:259-266`). So the `SIGKILL` reaches every member, and no
    process can catch it.
  - Commit `f38453e` added a real-UID test of the shipped supervisor, now
    `crates/sandbox-runtime-assets/tests/trusted_runtime/screen_resize_deadline_tests.rs`,
    and a fake-server test that the adapter sends the shipped supervisor
    text as argument 3,
    `crates/sandbox-boat/tests/boat_control/screen_resize_supervisor_tests.rs`.
- **Problem:** The helper's time starts only at the supervisor's launch, so
  slow access, staging, start, attach, or release uses the 3-second
  allowance. Each stop by the runner kills the supervisor's group, not the
  helper's group. So after a stop at the runner's timer, at the adapter
  deadline, or on a dropped call, the helper's group keeps running.
- **Impact if no action:** The caller keeps its fence, but the helper and its
  children keep running and can resize the screen late. A group stop or a
  late helper success can return `ScreenViewportResizeUnconfirmed`, and when
  no allowance is left, the supervisor never runs its group stop. So the
  caller must arrange cleanup more often.
- **Root question:** How can every stop of a Boat resize also stop the
  helper's process group, with the whole termination allowance, whatever time
  access, staging, and launch take?
- **Options:**
  - **A.** Add an independent watchdog in the sandbox. It outlives the
    supervisor and kills the helper's group at the cutoff. Alone, it keeps
    the late start of the helper's time. Effort: Medium.
  - **B.** Use one deadline through launch and cleanup, and let the trusted
    runner own the helper's group. Effort: Large.
    - Rust sends the budget that is left with the `release` command. The
      process path builds and sends `release` in `LaunchLease::release`
      (`crates/sandbox-boat/src/process/launch.rs:49-61`), with no budget
      today. `Attempt::run` adds a budget only for `terminal-input`
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:131-146`), and
      `command::loader` appends it to the loader command
      (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:69-71`).
      The loader turns the budget into one monotonic cutoff in the sandbox,
      as commit `49f4251` did for terminal input
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:34-60`).
      The staged manifest cannot carry it, because the manifest fixes the
      supervisor's arguments before access and staging end.
    - The runner refuses a launch after the cutoff. It starts the helper in
      a group that it owns, so each stop path stops the helper's group.
    - A slow access, staging, or launch then shortens the helper's time, and
      the allowance stays whole. B needs no provider call at the cutoff.
    - The 0, 3, and 124 rule moves into the runner, with its frames and
      real-UID tests. The resize supervisor script goes away, so the two
      tests that commit `f38453e` added must test the group that the runner
      owns.
    - B also changes the shared resize module. Since commit `62ace00` of
      1 December 2026, `supervisor_arguments` puts the script into the
      argument list
      (`crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:13-30`),
      and `classify` holds the 0, 3, and 124 rule (`:47-57`). Two unit tests
      check them in
      `crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_resize_tests.rs`:
      `supervisor_arguments_preserve_the_budget_and_exact_viewport` checks
      the script in the argument list (`:11-25`, the script at `:20`), and
      `resize_outcome_requires_a_proven_exit_and_exact_acknowledgment` checks
      the rule (`:27-41`). B changes that function, `classify`, and both
      tests.
    - E2B does not use the shared script today. It keeps its own copy (see
      `plans/follow-ups/e2b-resize-supervisor-not-shared.md`).
    - Regression tests: a real-UID test in
      `crates/sandbox-runtime-assets/tests/trusted_runtime/`, like the test at
      `process_tests.rs:89`, starts a helper with a child in its group that
      blocks. `terminate` must end both processes. A late launch must still
      stop the group inside the allowance.
    - Keep the `finished` marker of the process supervisor
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:82-96`).
      B changes `process.py`, and the image staging step needs that marker.
      - Since 1 December 2026, read, write, and reconcile attempts write the
        root-owned `finished` marker, as process attempts do. They write it
        in one completion step at the end of `dispatch()`
        (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:124-152`).
        A read is marked whenever its action ends, also on an error
        (`:129-131`, `:149-152`). A write is marked only when the shared
        writer exits 0, and a reconciliation only when the reconciler exits
        0 or 51 (`:134-140`). The step is best effort: a failure to save the
        marker (`OSError` or `ValueError`) does not change the exit status of
        the action. The test
        `completion_record_failures_preserve_committed_and_missing_file_results`
        (`crates/sandbox-runtime-assets/tests/trusted_runtime/file_tests.rs:33-63`)
        covers it. That change did not touch `process.py`.
      - The image staging step keeps its one rule: a valid marker and no
        write fence
        (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:72-94`).
    - If B adds a helper module, add it to `source_map`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:175-204`)
      and to the source lists of the production loader (`loader.py:121-133`).
      The real-account tests then get it with no second list. Since
      1 December 2026, the real-account fixture builds each test bundle with
      `Bundle::new`, which takes its sources from `source_map`. It uses a
      test layout with neutral values (`test-terminal-identity-v1`,
      `test-terminal`, `.test-write-`), and then puts the test's JSON
      manifest into the `manifest` field
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:72-84`,
      `:106-113`). `helper_sources.rs` holds only the loader.
  - **C.** Run the helper in its own cgroup, kill the cgroup, and confirm
    that it is empty. This also stops processes that leave the group.
    Effort: Large. It needs cgroup v2 control inside Boat sandboxes. No doc
    confirms that control, and only a live Boat check with credentials can
    show it.
  - **D.** Make the runner's stop of the resize child a termination request.
    Effort: Medium.
    - A resize-only `ProcessMode` (`execution.rs:21`) sets a manifest field.
      With that field, `terminate_group` first sends `SIGTERM` to the
      supervisor's group. It waits about 300 ms on the pidfd, and then it
      sends `SIGKILL`.
    - The supervisor already turns `SIGTERM` into a group kill and status
      124 (`screen_resize_supervisor.py:29-31`,
      `screen_resize_supervisor.py:39-44`). The image helper already stops
      processes with a bounded TERM and then KILL
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:139-144`).
    - Costs: it needs a live supervisor that responds. The wait must keep
      `terminate` and `wait_finished` inside the 2-second cleanup call
      (`attempt.rs:148-157`). It does not fix the late start of the helper's
      time, so a proven status can still arrive after the Rust deadline.
  - **E.** Refuse the resize launch after the execution cutoff. Effort:
    Medium. It keeps the allowance only when the launch is late. The runner
    still stops the supervisor's group, so the dropped-call path still
    leaves the helper's group running.
  - **F.** End the helper's time with the adapter's clock. Effort: Medium.
    - At the execution cutoff, the process runtime sends a new trusted
      control action. The action does the identity checks of
      `terminate_group`, then it sends `SIGTERM` to the supervisor's group.
    - The supervisor kills the helper's group, reaps the helper, and exits
      124 inside the allowance. The supervisor's own timer stays as a late
      backstop.
    - Costs: a provider call is on the critical path at the cutoff. Its
      latency comes out of the allowance, and a slow or failed call brings
      the gap back. The action must also cancel a launch that has not
      happened yet.
- **Left out:**
  - A fixed launch reserve taken from the budget. It fails when access,
    staging, and launch take longer than the reserve, and it shortens every
    resize.
  - A larger allowance for Boat. It fails for the same reason, because only
    the full deadline limits the launch time.
  - Fewer provider calls before the launch. They make the launch shorter,
    but they do not limit it.
  - A cutoff on the wall clock of the adapter host. It fails when the
    sandbox clock is behind, for example after a resume.
  - A wait past `deadline_at` by the measured launch time. It breaks the
    deadline of `BackendResizeScreenStackRequest`
    (`crates/sandbox-interface/src/screen_stack.rs:117-118`), which stays.
  - A kernel parent-death signal, `PR_SET_PDEATHSIG`, on the helper. It
    stops the helper but not the other members of its group.
  - No runner stop on a dropped call, as the E2B collected resize sends no
    kill. The Rust deadline and the runner's own timer can still kill the
    supervisor first.
  - Aligning the timers alone. It fails on the dropped-call path.
- **Wider fix:** C. It also stops processes that leave the group, so it
  confirms the stop of everything that the helper started. It is blocked,
  because only a live Boat check with credentials can show cgroup v2 control.
  B is the structural fix within the process-group design: the runner gives
  the resize one cutoff that already includes the launch time, and each of
  its stops targets the helper's group.
- **Previous examples:**
  - Commit `49f4251` bounded terminal input by one sandbox-local cutoff. B
    copies that mechanism.
  - The E2B resize has the same start-time gap:
    `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`.
- **Related:**
  - `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`: the same
    class in the E2B adapter. The fixes are separate, because the E2B
    transport has no trusted runner. Neither item waits for the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    file, `crates/sandbox-boat/src/backend/screens.rs`. The fixes do not
    conflict.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same attempt
    lifecycle in `crates/sandbox-boat/src/trusted_runtime/attempt.rs` and
    `crates/sandbox-boat/src/process/cleanup.rs`. Option B here changes the
    `release` command, and that item changes the cleanup of attempts that
    never ran. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    launcher. `attempt.rs` calls it, and it is now in
    `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs` (`loader`
    at `:50-73`, `python` at `:132-141`). Option B here adds a budget to the
    `release` command, so the launcher tests of that item must cover it.
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`: it
    compares the E2B supervisor with this Boat runner (`process.py:42`,
    `common.py:259-266`), and its option B copies the runner's no new
    privileges into the E2B supervisor. Option B here moves the 0, 3, and 124
    rule into the runner and removes the Boat supervisor script, so update
    that comparison when B lands. Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: it cites
    `process.py:38` only as evidence. The fixes do not conflict.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same loader,
    `loader.py`. Its option B adds a module to the source lists at
    `loader.py:121-133`, and option B here adds the release cutoff to the same
    file. The changes do not conflict.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    function, `Attempt::cleanup`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`). That
    item gives reconciliation a longer limit, and it keeps the 2-second
    cleanup call that option D here must stay inside. Neither item waits
    for the other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    a weaker link, the same file, `process.py`. That item records that the
    runner fails at `process.py:68` on an image with Python older than 3.9,
    after the caller command started. Its fix is a check in bootstrap, so
    option B here does not change it. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: the same shared
    script. That item moves E2B onto the shared resize supervisor. If it
    lands first, option B here must keep the script for E2B. Neither item
    waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same staging rule. Its option D changes when the rule counts a
    process attempt as complete. Option B here changes `process.py`, and it
    keeps the process `finished` marker for the staging step. Whichever item
    lands second must keep the rule of the other. Neither item waits for the
    other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same
    command path. Its option A and option B here each add a budget argument
    to an action through `command::loader`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:69-71`)
    and `terminal_arguments` (`loader.py:34-60`). Today `terminal_arguments`
    accepts an argument only for `terminal-supervise`, `terminal-input`, and
    the optional read argument of `terminal-identity`, so it refuses one for
    `release` and for `terminal-close`. Whichever item
    lands second must extend the same check. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: the same
    process scope. Its option A gives each attempt a cgroup or a transient
    systemd unit, as option C here does for the resize helper. One shared
    process-scope helper can serve both. Neither item waits for the other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: the same reader
    and the same release step. Its option B keeps reading output while release
    is pending, and option B here sends a budget with the `release` command.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: the same resize
    supervisor. Its option E routes the numeric group kill of the resize
    supervisor through one shared stop routine, and option B here removes that
    supervisor. Whichever item lands second keeps the change of the other.
    Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    a weaker link, the same Boat attempt code. Its option C sends the read
    argument of `terminal-identity`, and option B here sends a budget
    argument with `release`. Both pass an argument to
    `Attempt::loader_command`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:122-124`), which
    gets one today only from `Attempt::run` for `terminal-input`
    (`:131-146`). Build one argument path for both. Neither item waits for
    the other.
- **Recommendation:** B. It closes both gaps with one change, it needs no
  provider call at the cutoff, and it costs less than C. C best protects the
  codebase, because it also stops processes that leave the group, but it
  waits for a live check of cgroup v2 control.
- **Action:** fix after merge, apply B, because both findings are Medium and
  Rare, and the fix does not get harder after the merge.
