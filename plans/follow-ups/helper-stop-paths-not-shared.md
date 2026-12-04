# Shared helpers keep separate process stop paths

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Security.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 2, finding 65. The
  final call fixed the orphan path in the branch with option D of the check
  of finding 65 and split off option E of that check. Option F also comes
  from that check, and option C comes from finding 65. The options keep these
  letters.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py`
  (`signal_group_members`, `verified_group_leader`, and `terminate_group`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`
  (the `finally` block of `supervise`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:62-80`
  (`terminal_session`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/screen_resize_supervisor.py:39-42`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/orphaned_process.py`,
  and `docs/instabox-runtime.md`, section Processes And Files.
- **Reason:** One stop routine for every path changes the terminal stop that
  Boat terminals use, outside the diff of the branch that found the defect.

- **Terms:**
  - **PID descriptor:** a Linux handle (`pidfd`) that refers to one process
    and does not follow the reuse of its numeric PID.
  - **Process group:** the workload child and the other processes that share
    its group for signal delivery.
  - **Member routine:** `signal_group_members` in `common.py`, which signals
    each verified member of a process group through its own PID descriptor.
  - **Unreaped child:** a child that its parent has not waited for yet. Its
    PID and its group number stay reserved until that wait.
- **Background:**
  - The section Processes And Files of `docs/instabox-runtime.md` says:
    "Cleanup kills a process only when its PID, start time, and boot ID all
    match."
  - The orphan path of `terminate_group` once checked the leader through a
    PID descriptor and then sent `SIGKILL` to the numeric group. When no
    supervisor keeps the leader unreaped, Linux can reuse that group number
    between the check and the signal, so the helper could signal an
    unrelated group as root.
  - Review round 2 fixed that path. `terminate_group` now calls the member
    routine. It accepts a member only when a recheck after its descriptor
    opens shows it still in the group, and when the recorded leader still
    matches its PID and start time. It repeats the pass until it finds no new
    member, and it signals the leader last. The real-account test in
    `orphaned_process.py` covers it.
  - Other paths keep their own stop code:
    - The `finally` block of `supervise` in `process.py` kills the group of
      its own unreaped child with `os.killpg`.
    - `screen_resize_supervisor.py` kills the group of its own unreaped
      helper with `os.killpg`.
    - `terminal_session` in `terminal_pty.py` keeps its own loop. It signals
      each member of the terminal session through its own descriptor.
    - `terminal.py` signals its own unreaped recorder by number
      (`terminal.py:43-45` and `:131`).
    - `terminal_stop_supervisors` signals each selected terminal supervisor
      through its own descriptor (`terminal_control.py:207-216`).
    - `image_processes.py` signals selected processes through their
      descriptors. It also sends `os.kill(-1, signum)` as the workload
      account (`image_processes.py:150`, `:157`, and `:175-179`), so the
      kernel limits that broadcast to the processes of that account.
  - The numeric calls of a live owner are safe today, because the unreaped
    child reserves its group number. A supervisor that dies between its
    check and the signal opens the same gap again.
  - The record of a process attempt names only the leader. After the leader
    is reaped, nothing proves that a process with that group number belongs
    to the attempt, so no routine of this kind reaches members that outlive
    the leader.
  - `common.py` loads for every action of the loader, also for terminal
    actions, so the terminal helpers can call the member routine.
  - The resize supervisor does not run through the loader. Rust starts it as
    `/usr/bin/python3 -I -S -c <script>`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:69-85`),
    and Boat runs it as a workload process through `stream_process`
    (`crates/sandbox-boat/src/backend/screens.rs:157-160`). So `common.py`
    and the member routine are not loaded there.
  - The fix gets harder later. Each new helper that copies a stop path adds
    one more path that E must move onto the member routine.
  - The local 6.8 kernel of the review host refuses the descriptor group
    flag `PIDFD_SIGNAL_PROCESS_GROUP` of Linux 6.9 with `EINVAL`.
- **Problem:** The shared helpers stop process groups through several
  separate code paths: the member routine, two numeric group kills, and the
  terminal session loop. A fix or a regression in one path does not reach
  the others, as the numeric orphan path showed.
- **Impact if no action:** A later change of one path can again signal a
  process by a reused number as root, or stop fewer processes than the
  verified routine.
- **Root question:** How do all shared helpers stop a set of workload
  processes through one routine that signals only processes it has proven
  to belong to the attempt?
- **Options:**
  - **E.** Make the member routine the only group stop of the shared
    helpers. Effort: Medium.
    - Let `terminal_session` call it with a session test instead of a group
      test, and let the owner paths of `supervise` and of the resize
      supervisor call it too.
    - Give the routine to the resize supervisor, which loads no `common.py`:
      for example, build its script from the shared source of the routine,
      or move its stop into a loader action. Option B of
      `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md` moves
      the Boat resize stop into the trusted runner.
    - Move the recorder signals of `terminal.py` onto the descriptor of the
      recorder, so that no root signal uses a number.
    - Keep two other paths. `terminal_stop_supervisors` already signals
      single proven processes through their descriptors and no group. The
      broadcast of `image_processes.py` runs as the workload account, so it
      cannot reach a root or controller process.
    - Then no shared helper signals a group by number, and the crate keeps
      one copy of the member loop.
    - Cost: it changes the terminal stop that Boat terminals use, and the
      terminal and resize tests must stay green.
  - **F.** Send one descriptor group signal where the kernel accepts the
    flag, and use the member routine where it returns `EINVAL`. Effort:
    Medium.
    - The kernel group signal is atomic, so it also stops a member that forks
      during the stop.
    - Cost: the most code, and no test host here can run the group branch,
      because the 6.8 kernel refuses the flag.
  - **C.** Give each workload a trusted process scope that survives its
    supervisor, and stop the scope. Effort: Large.
    - Only a scope reaches members that outlive a reaped leader.
    - Cost: it needs kernel or systemd features that no check has shown on
      InstaBox.
- **Left out:**
  - One more numeric check before each numeric signal. It leaves the same gap
    between the check and the signal.
  - A `ptrace` attach that keeps the leader unreaped. A workload process can
    attach first and block it.
  - The kernel parent-death signal on the child. It stops only the direct
    child.
- **Wider fix:** E. One bound routine for every path makes a numeric signal
  impossible in the shared helpers. C is the blocked process scope of
  `plans/follow-ups/instabox-workload-confinement-wider-fix.md`.
- **Previous examples:**
  - The round 2 fix of the orphan path in the same branch.
  - `image_processes.py` already signals selected processes through their
    descriptors.
  - `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md` records another
    stop that needs a bound target.
- **Related:**
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: its
    option A, a process scope for each attempt, is option C here. Neither
    item waits for the other.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same class,
    stop code that two helpers copy. That item joins the drive-helper stops
    of the image scrub and the restored cleanup. A shared module can serve
    both items. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    resize supervisor. Its option B moves the resize stop into the trusted
    runner, so the numeric kill of the resize supervisor goes away with it.
    Whichever item lands second keeps the other's change. Neither item waits
    for the other.
  - `plans/follow-ups/workload-launchers-lack-shared-child-entry.md`: the
    same file, `terminal_pty.py`. The changes do not conflict.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: its
    reclaim stops an orphaned workload through `terminate_group`, so it uses
    the member routine. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`: the
    same stop. If `e2b-resize-supervisor-not-shared.md` lands first, the fix
    of that item goes into the shared `screen_resize_supervisor.py:39-42`,
    the lines that E changes. Its option C adds a numeric
    `os.killpg(helper.pid, 0)` poll, and E allows no numeric group signal.
    If both land, that empty-group check uses the member routine. Neither
    item waits for the other.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: a weaker link.
    It moves E2B onto the same shared resize supervisor whose group kill E
    changes. Whichever item lands second keeps the change of the other.
    Neither item waits for the other.
  - `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md`: a weaker link.
    Its option C can reuse the descriptor stop of `image_processes.py`, a
    path that E keeps. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    a weaker link, the same `finally` block of `supervise` in `process.py`.
    Its option D can change when a process attempt publishes `finished`, and
    this item changes the group stop in the same block. Whichever item lands
    second keeps the change of the other. Neither item waits for the other.
- **Recommendation:** E. It removes every numeric group signal from the
  shared helpers with one routine that the orphan path already uses.
- **Action:** fix after merge, apply E, because E changes the terminal stop
  that Boat terminals use, outside the diff of the branch that found the
  defect.
