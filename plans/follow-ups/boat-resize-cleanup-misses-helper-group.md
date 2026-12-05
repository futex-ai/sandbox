# Boat and InstaBox resize stops miss helper groups

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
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
  On 2026-12-02 the branch `calummoore/agent37-sandbox-provider-jnf8` added
  the Agent37 facts and option G.
  Updated 2026-12-05, from branch `calummoore/instabox-terminal-budgets-8jhk`,
  review round 1, finding 3: the InstaBox cleanup call has 5 seconds since a
  design call of that day, and Boat keeps 2 seconds.
- **Location:**
  - Shared runtime:
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py:18-23`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:13-96`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:177-244`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:63-76`
    (`action_arguments`),
    `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:68-112`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/mod.rs:16`
    (`SCREEN_RESIZE_SUPERVISOR`),
    `crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_resize_tests.rs`,
    and
    `crates/sandbox-runtime-assets/tests/trusted_runtime/screen_resize_deadline_tests.rs`.
  - Boat: `crates/sandbox-boat/src/backend/screens.rs:137-174`,
    `crates/sandbox-boat/src/process/launch.rs:49-61` (`LaunchLease::release`),
    `crates/sandbox-boat/src/process/reader.rs:46-165`,
    `crates/sandbox-boat/src/process/cleanup.rs:32-39`,
    `crates/sandbox-boat/src/trusted_runtime/attempt.rs:113-124`
    (`Attempt::command` and `loader_command`),
    `crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs:29`, and
    `crates/sandbox-boat/tests/boat_control/screen_resize_supervisor_tests.rs`.
  - InstaBox: `crates/sandbox-instabox/src/backend/screens.rs:91-92` (the
    doc comment of `resize`) and `:93-138`,
    `crates/sandbox-instabox/src/process/reader.rs:54-114` and `:152-159`,
    `crates/sandbox-instabox/src/process/wait.rs:59-79` (the release poll),
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:158-163`
    (`Attempt::prepare_action`),
    `crates/sandbox-instabox/src/process/launch.rs:96-101`,
    `crates/sandbox-instabox/src/process/cleanup.rs:24-40`,
    `crates/sandbox-instabox/tests/instabox_control/screen_resize_deadline_tests.rs:57`
    and `:78`, and
    `crates/sandbox-instabox/tests/instabox_control/support/screen_replies.rs:38`.
  - Agent37:
    `crates/sandbox-agent37/src/trusted_runtime/helpers/common.py:141-169`,
    `crates/sandbox-agent37/src/trusted_runtime/helpers/screen_resize_supervisor.py:18-23`,
    `crates/sandbox-agent37/src/runtime/helpers/resize_process.py:1-33`, and
    `crates/sandbox-agent37/src/runtime/resize.rs:15-61`.
  - Docs: `crates/sandbox-instabox/README.md:274-276` (the stop window),
    `:613`, and `:647`, and `crates/sandbox-runtime-assets/README.md:5`,
    `:14`, and `:25`.
- **Reason:** Both gaps are Medium and Rare in Boat and InstaBox, and the fix
  moves resize supervision into the shared trusted runner with new frames and
  real-UID tests, which is more than a day of work.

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
    at `crates/sandbox-boat/src/backend/screens.rs:25` and
    `crates/sandbox-instabox/src/backend/screens.rs:30`. The adapter keeps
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
    `docs/instabox-terminals-images-and-screens.md:96-98` states the same
    rule for every InstaBox resize. Its next sentences (`:98-102`) say that a
    resize that fails before the trusted supervisor can start the helper
    returns the typed error of that failure and needs no cleanup.
  - The Boat `resize` at `crates/sandbox-boat/src/backend/screens.rs:137-174`
    takes the time left until `deadline_at`, at most 18 seconds, as the call
    deadline. Without `deadline_at`, the call deadline is 15 seconds. It
    subtracts the allowance to get the execution budget (`:148-152`). It
    sends that budget in milliseconds as an argument of the supervisor
    (`:160`). The shared function
    `supervisor_arguments` builds that argument list
    (`crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:68-85`).
    It puts the budget in milliseconds after the supervisor text (`:79`).
  - The call then runs the streaming process path: the access gate, the
    staging of the attempt, the detached start, the attach, and the
    `release` step (`crates/sandbox-boat/src/process/execution.rs:30-82`,
    `crates/sandbox-boat/src/process/reader.rs:46-165`). These steps can wait
    until the final deadline. The check at
    `crates/sandbox-boat/src/backend/screens.rs:170-172` runs before the
    adapter polls the lazy stream, so it does not bound the start, the
    attach, or the release.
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
    supervisor (`signal_group_members`, `common.py:177-208`). After
    `release`, the adapter sends `terminate` when the stream ends before the
    process end (`crates/sandbox-boat/src/process/cleanup.rs:32-39`). This
    includes the end at the adapter deadline
    (`crates/sandbox-boat/src/process/wait.rs:51-53`) and a dropped call
    after the start event. A dropped call with no PID gets no cleanup
    (`crates/sandbox-boat/src/process/cleanup.rs:24-30`).
  - These paths end in `DeadlineExpired` or `TransportFailure`, which map to
    `ScreenViewportResizeUnconfirmed`
    (`crates/sandbox-boat/src/backend/screens.rs:199` and `:203`). A
    dropped call returns nothing. So the caller keeps its fence. The finding
    checks found no path that gives a false proof.
  - Since 4 December 2026, InstaBox screens run the same shared supervisor
    through the same shared runner. `resize` in
    `crates/sandbox-instabox/src/backend/screens.rs:93-138` takes the same
    call deadline: the time left until `deadline_at`, at most 18 seconds, or
    15 seconds without `deadline_at` (`:98-107`). With `deadline_at`, it
    admits only a ready machine, so it wakes no suspended machine. It
    subtracts the same allowance to get the execution budget (`:108-111`).
    It sends the shared `supervisor_arguments` (`:119`) on the InstaBox
    streaming process path (`:114-132`).
  - The InstaBox process path runs the access gate and the preparation of
    the attempt before it returns the stream
    (`crates/sandbox-instabox/src/process/execution.rs:61-98`). Then
    `resize` refuses the launch with `BackendUnavailable` when less than
    1 ms of the execution budget is left
    (`crates/sandbox-instabox/src/backend/screens.rs:134-136`). The stream
    is lazy: the detached start, the attach, and the `release` step run only
    when the adapter polls it
    (`crates/sandbox-instabox/src/process/stream.rs:115-123`,
    `reader.rs:58-74`, and `reader.rs:152-159`). So that check does not
    bound the start, the attach, or the release.
  - InstaBox starts the runner in its detached mode (`supervise_detached`,
    `process.py:99-129`). That mode starts a new session and then runs the
    same `supervise` loop, with the same timer and the same `finally` block.
    The runner starts the supervisor only after `release`.
  - Since fix round 1 of the InstaBox screens on 4 December 2026, a stop
    before `release` keeps no fence. The stream carries a private launch
    result (`crates/sandbox-instabox/src/process/stream.rs:20-36`), which
    the launch lease sets (`crates/sandbox-instabox/src/process/launch.rs:38-77`).
    When the adapter fails before it dispatches `release`, or when InstaBox
    confirms that it refused the `release` exec, `resize` returns the typed
    error of that failure, such as retryable `BackendUnavailable` for a full
    exec pool (`crates/sandbox-instabox/src/backend/screens.rs:154-161`). No
    helper runs in these cases. Before `release`, the launch lease also
    sends `terminate` and then `clean` when the launch was opening
    (`launch.rs:96-101`). So the two gaps of this item remain only for a
    stop after the adapter dispatches `release`.
  - After the release, the InstaBox adapter sends `terminate` when the
    stream ends before the process end
    (`crates/sandbox-instabox/src/process/cleanup.rs:24-40`). It skips
    `terminate` only for a dropped call before the start event
    (`cleanup.rs:26-28`). The adapter deadline and a dropped call end the
    stream (`crates/sandbox-instabox/src/process/wait.rs:38-54`). Each
    `terminate` stops the supervisor's group through `terminate_group`, not
    the helper's group.
  - After the release, InstaBox classifies the supervisor's exit only after
    the `Completed` outcome
    (`crates/sandbox-instabox/src/backend/screens.rs:162-173`). Every other
    end returns `ScreenViewportResizeUnconfirmed` (`:164` and `:178`). So
    the InstaBox caller keeps its fence whenever the helper can have
    started.
  - A design call of 4 December 2026 for the InstaBox screens kept both gaps
    for InstaBox, because their fix changes the shared runner and Boat.
  - Status 124 stays valid proof. Every group member runs as the workload
    account with no new privileges (`process.py:8-10` and `:42`,
    `common.py:259-266`). So the `SIGKILL` reaches every member, and no
    process can catch it.
  - Commit `f38453e` added a real-UID test of the shipped supervisor, now
    `crates/sandbox-runtime-assets/tests/trusted_runtime/screen_resize_deadline_tests.rs`,
    and a fake-server test that the adapter sends the shipped supervisor
    text as argument 3,
    `crates/sandbox-boat/tests/boat_control/screen_resize_supervisor_tests.rs`.
    The InstaBox fake-server test
    `screen_resize_sends_the_exact_supervisor_in_both_deadline_modes`
    (`crates/sandbox-instabox/tests/instabox_control/screen_resize_deadline_tests.rs:78`)
    checks the same argument list. The InstaBox fake server finds the resize
    call by the shipped supervisor text in argument 3
    (`crates/sandbox-instabox/tests/instabox_control/support/screen_replies.rs:38`).
    `crates/sandbox-instabox/tests/instabox_control/screen_resize_launch_tests.rs`
    tests a quota refusal, a lost reply, and a failed exit of the runner
    start before `release`, an expired attach before `release`, a confirmed
    quota refusal of `release`, and a lost `release` reply, which keeps the
    fence.
  - The fix gets harder with each new user of the supervisor script. Since
    4 December 2026, InstaBox is a second user, and B must also change its
    caller, its deadline test, and its fake-server match.
    `plans/follow-ups/e2b-resize-supervisor-not-shared.md` can make E2B a
    third user.
  - The Agent37 adapter carries the same runner and supervisor in its copy of
    the shared helpers, `crates/sandbox-agent37/src/trusted_runtime/`. Its
    `terminate_group` kills the supervisor's group at `common.py:167`, and its
    supervisor starts the helper in its own session at
    `screen_resize_supervisor.py:19-23`. So the copy has the same defect.
  - Commit `67153d3` of 2026-12-02 avoids the defect on the Agent37 resize
    path without an edit of the copied files:
    - The resize bundle runs `crates/sandbox-agent37/src/runtime/helpers/resize_process.py`
      after the copied `process.py`
      (`crates/sandbox-agent37/src/runtime/resize.rs:15-23`, `:46-61`).
    - That source replaces `terminate_group` with a function that does
      nothing. So no runner stop kills the supervisor, and the supervisor's
      own deadline stops a late helper with its group and reports 124.
    - It refuses the release and the privilege handoff after a cutoff on the
      sandbox boot clock, bound to the boot ID. The adapter derives that
      cutoff from its own release deadline and the boot clock that the
      controller probe of the attempt samples. So a late release never starts
      the supervisor.
    - A resize whose release provably never reached the sandbox returns
      `BackendUnavailable`. A resize that may have run and has no proven
      outcome returns `ScreenViewportResizeUnconfirmed`.
    - `docs/agent37-adapter.md`, section "Image Preparation, Terminals, And
      Screens", states these rules for Agent37.
- **Problem:** In Boat and InstaBox, the helper's time starts only at the
  supervisor's launch, so slow access, staging, start, attach, or release
  uses the 3-second allowance. Each stop by the runner kills the
  supervisor's group, not the helper's group. So after a stop at the runner's
  timer, at the adapter deadline, or on a dropped call, the helper's group
  keeps running.
- **Impact if no action:** The caller keeps its fence, but the helper and its
  children keep running and can resize the screen late. A group stop or a
  late helper success can return `ScreenViewportResizeUnconfirmed`, and when
  no allowance is left, the supervisor never runs its group stop. So the
  caller must arrange cleanup more often.
- **Root question:** How can every stop of a Boat or InstaBox resize also
  stop the helper's process group, with the whole termination allowance,
  whatever time access, staging, and launch take?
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
      The staged manifest cannot carry it, because the manifest fixes the
      supervisor's arguments before access and staging end.
    - In the sandbox, `action_arguments`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:63-76`)
      parses only the arguments of `assemble`, `supervise`, and `attach`
      (`:64-75`). It passes every other action, `release` included, to
      `terminal_arguments` (`:76`, and `:34-60`), which refuses an argument
      for `release` (`:47-50`). B makes `action_arguments` turn the `release`
      budget into one monotonic cutoff. Its `attach_cutoff` (`:68-75`) is the
      closest model. Commit `49f4251` did the same for terminal input
      (`:51-60`).
    - InstaBox builds `release` in `Reader::deliver`
      (`crates/sandbox-instabox/src/process/reader.rs:152-159`) through
      `Attempt::prepare_action`
      (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:158-163`),
      with no argument today. Other InstaBox actions already pass a loader
      argument:
      - `Attempt::supervise` passes `detached`, and `Attempt::assemble_inline`
        passes `stdin`
        (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:76-83`).
      - `Attempt::attach` passes `<offset>:<budget_ms>` through
        `attach::command`
        (`crates/sandbox-runtime-assets/src/trusted_runtime/attach.rs:31-50`).
      - The terminal launch passes its tag
        (`crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs:33-42`),
        and the terminal read and terminal input pass their own forms
        (`:69-123`).
    - B sends the budget with the InstaBox `release` in the same way, so one
      loader cutoff serves both adapters.
    - Measure that budget at dispatch, and build the argument while the
      launch lease still owns the attempt:
      - Boat measures the time left right before it gives up the lease and
        sends `release` (`crates/sandbox-boat/src/process/launch.rs:54-58`).
        A failed measure there returns while the lease still owns the
        attempt.
      - InstaBox builds the `release` request earlier, while the lease is
        armed: `Reader::deliver` prepares it
        (`crates/sandbox-instabox/src/process/reader.rs:154-158`), and
        `prepare_helper` reads the time left at that moment
        (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:235`).
        `Reader::wait` disarms the lease just before the first poll of that
        request (`crates/sandbox-instabox/src/process/wait.rs:60-65`). A
        budget from the build comes too early: the cutoff of the helper then
        comes after the deadline by the time between the build and the
        dispatch.
      - So InstaBox must build the `release` request with its budget in
        `Reader::wait`, just before the disarm. A build that fails there
        still finds the lease armed, so the resize gets the typed error of
        `LaunchResult::BeforeRelease`. A build after the disarm, inside the
        poll, would give `LaunchResult::MayHaveStarted`
        (`crates/sandbox-instabox/src/process/launch.rs:70-77`) with no
        `release` sent: a false fence.
    - The runner refuses a launch after the cutoff. It starts the helper in
      a group that it owns, so each stop path stops the helper's group.
    - B must also settle three points:
      - Which `release` carries the budget. `release` is the launch step of
        every Boat and InstaBox process call
        (`crates/sandbox-boat/src/process/reader.rs:147-165` and
        `crates/sandbox-instabox/src/process/reader.rs:152-159`). Only the
        `release` of a resize needs it. So the resize manifest gets a field
        that marks it, as option D does, and the loader refuses a budget on
        any other `release`.
      - How the runner knows that a launch is a resize: by that manifest
        field. It then owns the helper's group and applies the 0, 3, and 124
        rule.
      - The bound of the `release` budget in `action_arguments`. `attach`
        accepts 1 to 540,000 ms (`loader.py:14` and `:72-73`). A resize gives
        its helper at most 15,000 ms, so `release` gets its own bound.
    - A slow access, staging, or launch then shortens the helper's time, and
      the allowance stays whole. B needs no provider call at the cutoff.
    - The 0, 3, and 124 rule moves into the runner, with its frames and
      real-UID tests. The resize supervisor script goes away, so the two
      tests that commit `f38453e` added must test the group that the runner
      owns. The InstaBox deadline test and the InstaBox fake-server match of
      the script, named in **Background**, change with it.
    - B also changes the shared resize module. Since commit `62ace00` of
      1 December 2026, `supervisor_arguments` puts the script into the
      argument list
      (`crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:68-85`),
      and `classify` holds the 0, 3, and 124 rule (`:102-112`). Two unit tests
      check them in
      `crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_resize_tests.rs`:
      `supervisor_arguments_preserve_the_budget_and_exact_viewport` checks
      the script in the argument list (`:11-25`, the script at `:20`), and
      `resize_outcome_requires_a_proven_exit_and_exact_acknowledgment` checks
      the rule (`:27-41`). B changes that function, `classify`, and both
      tests.
    - When B removes the script, more code changes with it:
      - the Boat test
        `screen_resize_uses_the_exact_viewport_and_supervises_both_deadline_modes`
        (`crates/sandbox-boat/tests/boat_control/screen_resize_tests.rs:29`),
        which reads the budget argument of the script
      - the InstaBox test
        `screen_resize_caps_a_later_deadline_at_eighteen_seconds`
        (`crates/sandbox-instabox/tests/instabox_control/screen_resize_deadline_tests.rs:57`,
        the budget argument `args[4]` at `:73`)
      - the constant `SCREEN_RESIZE_SUPERVISOR`
        (`crates/sandbox-runtime-assets/src/trusted_runtime/mod.rs:16`)
      - the README text on the resize supervisor
        (`crates/sandbox-runtime-assets/README.md:5`, `:14`, and `:25`, and
        `crates/sandbox-instabox/README.md:613` and `:647`)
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
    Effort: Large. It needs cgroup v2 control inside Boat sandboxes and
    InstaBox machines. No doc confirms that control, and only live checks on
    Boat and InstaBox with credentials can show it.
  - **D.** Make the runner's stop of the resize child a termination request.
    Effort: Medium.
    - A resize-only mode of the Boat `ProcessMode`
      (`crates/sandbox-boat/src/process/execution.rs:21-28`) sets a manifest
      field. With that field, `terminate_group` first sends `SIGTERM` to the
      supervisor's group. It waits about 300 ms on the pidfd, and then it
      sends `SIGKILL`.
    - The supervisor already turns `SIGTERM` into a group kill and status
      124 (`screen_resize_supervisor.py:29-31`,
      `screen_resize_supervisor.py:39-44`). The image helper already stops
      processes with a bounded TERM and then KILL
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:139-144`).
    - InstaBox has no `ProcessMode`. Its process entry takes
      `StreamOptions`, with an access policy and an output accounting
      (`crates/sandbox-instabox/src/process/execution.rs:24-38`), so D adds a
      resize-only field there. InstaBox has its own cleanup call, with
      5 seconds since a design call of 5 December 2026 (`CLEANUP_TIMEOUT`,
      `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37`).
    - Costs: it needs a live supervisor that responds. The wait must keep
      `terminate` and `wait_finished` inside the cleanup call of each
      adapter: 2 seconds for `Attempt::cleanup` in
      `crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`, and
      5 seconds for `Attempt::cleanup` with `bounded_cleanup` in
      `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:220-224` and
      `:246-252`. It does not fix the late start of the helper's time, so a
      proven status can still arrive after the Rust deadline.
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
  - **G.** Use the approach of the Agent37 resize path in the shared runner.
    Effort: Medium.
    - A resize mode of the runner replaces `terminate_group` with no stop for
      the resize child, as `resize_process.py` does for Agent37. Only the
      supervisor's own deadline then stops the helper's group.
    - The runner refuses the release and the handoff after a cutoff on the
      sandbox boot clock. The adapter sends that cutoff in the bundle, as
      `crates/sandbox-agent37/src/runtime/resize.rs` does. So a late launch
      never starts the supervisor, and the allowance stays whole.
    - The supervisor script and its 0, 3, and 124 rule stay.
    - Cost: the stop depends on the supervisor, which runs as the workload. A
      workload process can kill it, and then nothing stops the helper's
      group. The caller still keeps its fence, because no proven outcome
      arrives.
- **Left out:**
  - A fixed launch reserve taken from the budget. It fails when access,
    staging, and launch take longer than the reserve, and it shortens every
    resize.
  - A larger allowance for Boat or InstaBox. It fails for the same reason,
    because only the full deadline limits the launch time.
  - Fewer provider calls before the launch. They make the launch shorter,
    but they do not limit it.
  - A cutoff on the wall clock of the adapter host. It fails when the
    sandbox clock is behind, for example after a resume.
  - A wait past `deadline_at` by the measured launch time. It breaks the
    deadline of `BackendResizeScreenStackRequest`
    (`crates/sandbox-interface/src/screen_stack.rs:117-118`), which stays.
  - A kernel parent-death signal, `PR_SET_PDEATHSIG`, on the helper. It
    stops the helper but not the other members of its group.
  - No runner stop on a dropped call alone, as the E2B collected resize sends
    no kill. The Rust deadline and the runner's own timer can still kill the
    supervisor first. G removes every runner stop of the resize child,
    including the timer, so G stays an option.
  - Aligning the timers alone. It fails on the dropped-call path.
- **Wider fix:** C. It also stops processes that leave the group, so it
  confirms the stop of everything that the helper started. It is blocked,
  because only live checks on Boat and InstaBox with credentials can show
  cgroup v2 control.
  B is the structural fix within the process-group design: the runner gives
  the resize one cutoff that already includes the launch time, and each of
  its stops targets the helper's group.
- **Previous examples:**
  - Commit `49f4251` bounded terminal input by one sandbox-local cutoff. B
    copies that mechanism.
  - The E2B resize has the same start-time gap:
    `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`.
  - Commit `67153d3` of 2026-12-02 avoided the same defect on the Agent37
    resize path. G copies that approach.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: the Agent37 copy of
    `common.py` and the supervisor has this defect. A fix in the shared
    helpers reaches Agent37 through that swap, and the swap must keep or drop
    `resize_process.py`. Neither item waits for the other.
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
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same functions,
    `Attempt::cleanup` of Boat
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`) and of
    InstaBox, with its `bounded_cleanup` and `CLEANUP_TIMEOUT`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37`, `:220-224`,
    and `:246-252`). That item gives reconciliation a longer limit, and it
    keeps the cleanup call that option D here must stay inside: 2 seconds on
    Boat and 5 seconds on InstaBox. Neither item waits for the other.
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
    and the argument checks of `loader.py`. Today `terminal_arguments`
    (`loader.py:34-60`) accepts an argument only for `terminal-supervise`,
    `terminal-input`, and the optional read argument of `terminal-identity`,
    so it refuses one for `release` and for `terminal-close`. Option B here
    extends `action_arguments` (`:63-76`) for `release`, and option A there
    extends `terminal_arguments` for `terminal-close`. Whichever item lands
    second keeps the change of the other. Neither item waits for the other.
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
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same InstaBox release and cleanup path, `launch.rs`, `wait.rs`, and
    `cleanup.rs` under `crates/sandbox-instabox/src/process/`. Option B here
    sends a budget with the InstaBox `release`, and that item changes who
    cleans an attempt that ends early. Whichever item lands second keeps the
    change of the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: a weaker
    link, the same function, `prepare` in
    `crates/sandbox-instabox/src/process/execution.rs`. That item tests where
    the process budget starts, and option B here shortens the helper's time
    by the launch time. Neither item waits for the other.
  - `plans/follow-ups/screen-discovery-fallback-not-shared.md`: a weaker
    link, the same files, `crates/sandbox-boat/src/backend/screens.rs` and
    the shared `screen_resize.rs`. That item moves the Boat capability
    decoder and the discovery fallback into the shared module, and option B
    here changes the resize path. The changes do not conflict. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: the
    same InstaBox attempt functions. The InstaBox `release` that option B
    here changes runs through `Attempt::prepare_helper` and
    `Attempt::run_prepared`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:213-237`),
    which option B there changes. That item also holds `CLEANUP_TIMEOUT`
    (`attempt.rs:37`), the 5-second InstaBox limit that option D here must
    stay inside. Whichever item lands second keeps the change of the other.
    Neither item waits for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    Boat resize path. That item returns the typed error of a failure before
    `release`, and this item covers stops after it. Its option A changes the
    Boat launch lease and the reader result, and option B here sends a budget
    with `release`. Whichever item lands second keeps the change of the
    other. Neither item waits for the other.
  - `plans/follow-ups/resize-deadline-cap-untested.md`: the same Boat
    function, `resize`, and the same shared resize module. Its option B moves
    the deadline cap of Boat, E2B, and InstaBox into that module, and
    option B here sends the budget that is left with `release` and changes
    `supervisor_arguments`. Whichever item lands second keeps the change of
    the other. Neither item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: the same
    function, `LaunchLease::release`
    (`crates/sandbox-boat/src/process/launch.rs:49-61`). Option B here adds a
    budget argument to the `release` command, and option B there makes a
    refused `release` a typed refusal. Whichever item lands second keeps the
    change of the other. Neither item waits for the other.
  - `plans/follow-ups/workload-launchers-lack-shared-child-entry.md`: a
    weaker link, the same function, `supervise` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`.
    Option B here makes the runner refuse a late launch and own the helper's
    group, and option B there moves the child start of `supervise` into one
    shared entry. Whichever change lands second keeps the other. Neither item
    waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: a weaker
    link, the same function, `supervise`. Options B and D there add a check
    under `child_lock` before the child starts, and option B here adds the
    refusal of a launch after the cutoff at the same point. Whichever change
    lands second keeps the check of the other. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: the same
    README bullet and the same file,
    `crates/sandbox-instabox/src/process/cleanup.rs`. The **Done when** here
    rewrites the sentence on the stop of the helper, and the **Done when**
    there removes the sentence on the late result. The fixes are separate.
    Neither item waits for the other.
  - `plans/follow-ups/boat-process-result-waits-for-cleanup.md`: the same
    Boat cleanup in `Reader::run` (`cleanup.rs:32-39`), the same
    `LaunchLease`, and the same Boat `resize`. Option A there sends the
    result before that cleanup. Options B and D here change what the
    `terminate` of that cleanup stops, and option D must keep `terminate`
    inside the 2-second `Attempt::cleanup`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`). Under A
    there, that stop no longer delays the result. Whichever item lands second
    keeps the change of the other. Neither item waits for the other.
- **Recommendation:** B. It closes both gaps in Boat and InstaBox with one
  change of the shared runner, it needs no provider call at the cutoff, and
  it costs less than C. C best protects the codebase, because it also stops
  processes that leave the group, but it waits for live checks of cgroup v2
  control. G costs less than B and already runs on Agent37, but its stop
  depends on a supervisor that a workload process can kill. The final call
  of 2026-11-30 chose B before G existed.
- **Action:** fix after merge, apply B, because both gaps are Medium and
  Rare, and each new user of the script makes B only a little harder: one
  more caller and its tests to change.
- **Done when:** The fix also rewrites two texts that state today's gap:
  - the sentence of the screens bullet under "Behaviour At The Boundary" in
    `crates/sandbox-instabox/README.md:274-276`, which says that the
    supervisor starts the helper's time just before it starts the helper,
    so that access, preparation, and launch can use part of the 3 seconds
    for the stop of the helper
  - the doc comment of `resize` at
    `crates/sandbox-instabox/src/backend/screens.rs:91-92`, which says the
    same
  After the fix, both say that each resize keeps the whole 3 seconds for the
  stop.
