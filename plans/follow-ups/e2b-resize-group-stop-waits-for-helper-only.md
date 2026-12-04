# E2B resize group stop waits for helper only

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Low. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope in the area B report of final review round 1. The finding check of
  round 1 finding 103 removed the same claim for the Boat copy of the
  supervisor.
- **Location:** `crates/sandbox-e2b/src/backend/screen_resize.rs:67-71`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:90-95`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:144-149`,
  `crates/sandbox-e2b/src/backend/mapping.rs:107`,
  `crates/sandbox-e2b/src/backend/mapping.rs:133`.
- **Reason:** The E2B resize code is unchanged from `origin/main`, and the
  branch that found it changed only the Boat resize.

- **Terms:**
  - **Resize supervisor:** the trusted Python script `RESIZE_SUPERVISOR` at
    `screen_resize.rs:50-96`. It runs the template resize helper when the
    resize request has a deadline.
  - **Status 124:** the supervisor exit after it sends `SIGKILL` to the
    helper's process group and reaps the helper. The adapter treats it as
    proof that the helper ended, and it returns `BackendUnavailable`.
  - **Session fence:** the guard that the caller keeps while an old resize
    can still run. The caller can release it after a proven outcome.
  - **No new privileges:** the Linux flag `PR_SET_NO_NEW_PRIVS`. With it, a
    process cannot gain privileges through a setuid program such as `sudo`.
- **Background:**
  - On 2026-11-24 the user chose the rule for a resize with a deadline. Only
    three normal supervisor exits prove that the helper ended: 0, 3, and 124.
    Status 124 means that the supervisor killed the helper's process group
    and reaped the helper. `docs/e2b-terminals-images-and-screens.md:120-127` says that this proof
    is that "the adapter stopped the helper and every process in its group".
  - After the cutoff or a watched signal, the supervisor calls
    `os.killpg(helper.pid, signal.SIGKILL)`, ignores `ProcessLookupError`,
    waits only for the helper, and exits 124 (`screen_resize.rs:90-95`). It
    does not check that the other group members are gone.
  - The adapter then returns `BackendUnavailable`, a proven failure
    (`screen_resize.rs:146-147`), and the caller can release its fence.
  - The review raised the same claim for the Boat copy of this supervisor: a
    group member can still be alive when the adapter treats 124 as proof.
    The finding check removed it for Boat on 2026-11-30. The Boat supervisor
    is now
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py`.
    Boat runs it through `stream_process`
    (`crates/sandbox-boat/src/backend/screens.rs:155-168`). Every Boat group
    member runs as the same workload account with no new privileges
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:8-10`
    and `:42`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:259-266`).
    So the `SIGKILL` reaches every member, and `signal(7)` says that no
    process can catch, block, or ignore it. A member that is still alive
    when 124 is reported cannot run more code.
  - On E2B, the supervisor and the helper run as the configured workload
    account, `user` by default (`mapping.rs:107`, `mapping.rs:133`,
    `crates/sandbox-e2b/src/runtime_conventions.rs:12`). The supervisor does
    not set no new privileges before it starts the helper
    (`screen_resize.rs:67-71`). Nobody checked whether envd or the screen
    template sets it, or whether the workload account can run `sudo`.
  - `kill(2)` lets a process that is not privileged signal only a process
    with the same real or saved user ID. If a group member gains another
    real user ID, for example through `sudo`, the workload account's
    `SIGKILL` does not reach it. `os.killpg` still succeeds when it reaches
    at least one member, so the supervisor exits 124.
- **Problem:** Status 124 proves the group stop only when the `SIGKILL`
  reaches every group member. On E2B, nothing shows that a member cannot gain
  another user ID before the kill.
- **Impact if no action:** If a template helper starts a member under another
  user ID, the adapter can report a proven failure while that member runs.
  The caller then releases its fence, and an old resize can still change the
  viewport.
- **Root question:** What evidence must the E2B supervisor have before it
  reports that it stopped every process in the helper's group?
- **Options:**
  - **A.** Change nothing. Keep the rule of 2026-11-24, where a `SIGKILL` to
    the group and a reaped helper prove the stop. This is correct when no
    group member can gain another user ID. Effort: Small.
  - **B.** Set no new privileges for the helper in the supervisor's
    `preexec_fn` (`screen_resize.rs:67-71`), as the Boat runner does. The
    proof of status 124 then holds for the same reason as on Boat. Effort:
    Small. Cost: a template helper that needs `sudo` breaks, which changes
    what a screen template may do.
  - **C.** Confirm an empty group before status 124. Effort: Medium.
    - After `os.killpg` and `helper.wait()` (`screen_resize.rs:90-94`), the
      supervisor polls `os.killpg(helper.pid, 0)` until it raises
      `ProcessLookupError`, within the allowance. The poll must start after
      `helper.wait()`, because the helper stays in the group as a zombie
      until the supervisor reaps it, so the signal 0 succeeds before that.
    - A `PermissionError`, or a member that stays to the end of the
      allowance, means that the stop is not proven. The supervisor then
      exits with a status outside 0, 3, and 124, and the adapter returns
      `ScreenViewportResizeUnconfirmed`.
    - Costs: the poll uses part of the 3-second allowance. A member that left
      the group with `setsid` stays unseen.
  - **D.** Run the helper in its own cgroup, kill the cgroup, and confirm
    that it is empty. This also stops members that leave the group. Effort:
    Large. It needs cgroup v2 control inside E2B sandboxes, which no doc
    confirms.
- **Left out:**
  - Report every status 124 as `ScreenViewportResizeUnconfirmed`. It breaks
    the rule that the user chose on 2026-11-24, also for a proven stop.
  - A kernel parent-death signal on the helper. It stops the helper but not
    the other members of its group.
- **Wider fix:** D. It confirms the stop of every process that the helper
  started, also a process that leaves the group. It needs a provider feature
  that nobody confirmed. C is the detection fix within the current design.
- **Previous examples:**
  - The deleted item `plans/follow-ups/e2b-resize-cleanup-confirmation.md`,
    still on `main` at commit `5d856db`, recorded an earlier false proof: a
    signal exit of the supervisor proved cleanup.
  - `plans/follow-ups/e2b-resize-without-deadline-confirmation.md` records a
    false proof for a resize without a deadline.
- **Related:**
  - `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`: the same
    supervisor lines. A slow start shortens the allowance that the poll of
    option C needs, so fix that item first or in the same change.
  - `plans/follow-ups/e2b-resize-supervisor-fault-table.md`: its `os.killpg`
    row tests the same call. The fault table can add a case for a member
    that survives the kill. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`: the same
    class of false proof. If the user chooses its option C, every resize
    uses this supervisor, and option C here then covers both modes.
  - `plans/follow-ups/e2b-resize-late-exit-cleanup-test.md`: the same
    supervisor and the same Linux test,
    `crates/sandbox-e2b/tests/screen_resize_deadline.rs`, which can hold the
    regression test of option C.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: the same file,
    with the result match at `screen_resize.rs:144`. Option C adds no new
    status to that match.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the Boat
    runner that the Background compares with, and that option B copies. Its
    option B moves the 0, 3, and 124 rule into that runner and removes the
    Boat supervisor script, so the comparison then names the runner, not the
    script. Neither item waits for the other.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: the same
    file, `crates/sandbox-e2b/src/backend/mapping.rs`. That item adds connects
    through `mapping.rs:80-94`, and this item cites the workload account at
    `mapping.rs:107` and `mapping.rs:133` only as evidence. The fixes do not
    conflict.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: the same E2B
    script. That item moves E2B onto the shared resize supervisor. If it
    lands first, the fix here goes into the shared script, which Boat also
    runs. Neither item waits for the other.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: the same
    process scope. Its option A gives each attempt a cgroup, as option D here
    does for the resize helper. Each needs its own live check: option D here
    needs cgroup v2 control inside an E2B sandbox, and that item needs a
    check on InstaBox. One check does not unblock the other. Neither item
    waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: the same stop. If
    `e2b-resize-supervisor-not-shared.md` lands first, the fix here goes into
    the shared
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py:39-42`,
    the lines that option E of that item changes. Option C here adds a
    numeric `os.killpg(helper.pid, 0)` poll, and option E there allows no
    numeric group signal. If both land, the empty-group check of C uses the
    member routine of that item instead of the numeric poll. Neither item
    waits for the other.
- **Recommendation:** C. It makes status 124 true for every process that
  stays in the helper's group, whatever user ID it gains, and it changes no
  template rule. D best protects the codebase, because it also confirms
  processes that leave the group, but it needs cgroup v2 control that nobody
  confirmed.
- **Action:** fix after merge, apply C, because the E2B resize code is
  outside the diff of the branch that found it.
