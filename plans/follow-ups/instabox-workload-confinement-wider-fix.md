# InstaBox workload is not confined from the controller

- **Severity:** High. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Security.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, the blocked wider
  fix of findings 1, 2, and 53: their options C. Option A here is option C of
  finding 53, option B is option C of finding 2, and option C is option C of
  finding 1.
- **Location:** `docs/instabox-runtime.md`, section Built-In Desktop,
  `crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`
  (`supervise`, the detached supervisor),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py`
  (`terminate_group`), and
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py`.
- **Reason:** Each option needs kernel features or systemd behaviour that no
  check has shown on InstaBox, and that check needs a live machine with
  credentials.

- **Terms:**
  - **Controller:** the InstaBox login user. It runs every provider exec and
    has passwordless sudo.
  - **Workload:** the restricted account that runs caller code.
  - **Namespace:** a Linux kernel feature that gives a group of processes
    its own view of one resource, such as the network, the mount table, or
    the process IDs.
  - **Process scope:** a control group (cgroup) that holds every process of
    one attempt, so that one kill stops all of them. A transient systemd unit
    is one form.
  - **Detached supervisor:** the trusted root helper that starts and watches
    the caller's process apart from the HTTPS stream (`process.py`).
- **Background:**
  - The workload shares the network, the mount table, and the process tree
    of the controller. Each controller entry needs its own check today:
    - Login startup: the boundary helper checks a fixed list of login files.
      `plans/follow-ups/instabox-login-startup-files-unverified.md` records
      that it misses files that a profile loads.
    - Listeners: the boundary helper refuses a desktop listener on port 5901
      on loopback and wildcard addresses.
      `plans/follow-ups/instabox-desktop-listener-rule.md` records the ports
      and addresses that it misses.
    - Processes: the detached supervisor kills the process group of its
      child only while it has not reaped the child, for example at the
      manifest deadline, at most 3,600 seconds for a stream
      (`process.py:84-88`). `terminate` stops the recorded child and its
      group members by PID, start time, and boot ID, also when the
      supervisor is gone, through the fixes of review rounds 1 and 2. Three
      cases escape both stops:
      - A process that leaves the group of the child.
      - A group member that closes the output pipes and outlives a normal
        end of the child, for example a server that the command starts in
        the background. The supervisor then reaps the child, publishes
        `ended`, and kills nothing (`process.py:76-81`). `terminate_group`
        returns before any signal when `ended` exists (`common.py:226-227`),
        and the InstaBox reader then sends only `ack` and `clean`
        (`crates/sandbox-instabox/src/process/cleanup.rs:29-38`). This also
        holds while the supervisor and the adapter are alive.
      - A workload whose supervisor and adapter are both gone, until the
        sandbox ends.
  - No doc says whether a caller can rely on a process that outlives a
    normal end. The shared process contract stops no process after a
    decoded process end: "A decoded process end prevents a kill even if its
    event was not delivered" (`docs/sandbox-process-contract.md:80-81`).
    InstaBox terminals and screens are built. So a terminal shell can also
    keep a server running after the end of one call. The screen stack relies
    on a process call that leaves processes running: `ensure_screen_stack`
    runs the template helper as a collected process call
    (`crates/sandbox-instabox/src/backend/screens.rs:35-51`), and the screen
    bridges that the helper starts must keep running after that call ends.
  - The setup for each sandbox in B, C, and D runs once as root. The shared
    `bootstrap.py` creates the workload account and the workspace
    (`initialize`), and it also runs on Boat. The InstaBox-only root step is
    `boundary.py`, which runs after it. So the InstaBox setup goes into
    `boundary.py`, and `bootstrap.py` changes only if the workload account
    needs a new property.
  - On 3 December 2026 the user chose a runtime disable of the built-in
    desktop (option B of the question on a desktop started later). The user
    rejected a kernel fence at each workload start, and a workload namespace,
    "which stays the wider fix".
  - The section Built-In Desktop of `docs/instabox-runtime.md` says that the
    kernel fence "needs kernel features that no check has shown on
    InstaBox", and: "One workload namespace for each sandbox stays the wider
    fix, because it also closes other controller services."
  - The live check of 1 December 2026 found Debian 13, Python 3.13, `setsid`,
    and `systemd-run` on the template. A process that `sudo -n systemd-run`
    starts survives the end of its exec. No check has shown network, mount,
    or PID namespaces, cgroup v2 control, or a unit that kills its control
    group on InstaBox.
  - Port ingress needs the caller's app to listen on a non-loopback address
    that the InstaBox port agent reaches (section Port Ingress of
    `docs/instabox-runtime.md`). No doc says which address or interface the
    agent uses, so the live check must find it. Screens reach their bridges
    through port ingress. So a workload network namespace must keep that
    path.
  - A namespace hides controller paths only when the workload child enters
    its directory inside the namespace after it drops to the workload
    identity. Review round 2 made the supervisor enter the directory after
    the drop, so the order already fits.
  - Imported custom images may have no systemd.
  - A live check needs the `INSTABOX_API_KEY` credential. A live test also
    needs the `live-instabox` feature and `#[ignore]`, as the live test
    section of `crates/sandbox-instabox/README.md` says.
  - Each of these classes reached High severity in review round 1.
- **Problem:** Each controller entry has its own check, and each check can
  miss a case. Review round 1 found three such gaps: unchecked login files,
  unchecked listeners, and a workload that outlives its supervisor. No
  confinement keeps the workload away from all controller entries at once.
- **Impact if no action:** Each new controller service, startup path, or
  process path needs another check. A missed case lets the workload act as
  the controller, which has passwordless sudo, or run on after cleanup.
- **Root question:** How does the adapter confine each workload, so that it
  cannot reach controller startup files or services, and cleanup can stop
  all of its processes?
- **Options:**
  - Each option needs a one-time live check on InstaBox first. The check
    shows the kernel and systemd features that the option uses.
  - **A.** Give each attempt a process scope: a transient systemd unit, or a
    cgroup, that kills its control group when the supervisor exits. Effort:
    Large.
    - It stops the workload with no adapter call, also processes that leave
      the process group.
    - A PID namespace for each workload is another form. The kernel kills
      the whole namespace when its first process dies, and it needs no
      systemd. But the workload then sees itself as PID 1 of its namespace.
    - A form that kills the control group at each supervisor exit also
      stops each process that a caller leaves running after a normal end.
      Such a process survives today. So A takes one of two forms:
      - The scope kills its group at each supervisor exit. The adapter docs
        then state that a process call stops every process that it started.
        This breaks a caller that starts a background server with a process
        call. It also breaks InstaBox screens, because the screen bridges
        that `ensure_screen_stack` starts must outlive that call.
      - The scope kills its group only when the attempt ends without a
        normal end: at the deadline, at `terminate`, or when the supervisor
        is lost. A process that a caller leaves after a normal end keeps
        running, as today, and the docs state that it does.
    - Cost: a rule for images without systemd, and real-account tests. It
      covers only the process class.
  - **B.** Give each sandbox one workload network namespace, with a filtered
    link for port ingress. Effort: Large.
    - It keeps the workload away from each controller listener, on any port
      and any address.
    - Cost: the link needs an input filter, or the workload reaches wildcard
      and non-loopback listeners of the main namespace through it. It covers
      only the listener class.
  - **C.** Run the controller's login startup in a filesystem view that
    shows no location that the workload can write. Effort: Large.
    - It removes the need for any list of startup paths.
    - Cost: it needs InstaBox support or a verified mount namespace design.
      It covers only the startup class.
  - **D.** One confinement for each sandbox: the network namespace of B, the
    filesystem view of C, and the process scope of A for each attempt.
    Effort: Large.
    - It replaces the separate checks for startup files, listeners, and
      processes with one boundary. Its parts can land in stages.
    - Cost: the largest change, with kernel and systemd dependencies. Port
      ingress and screens must keep working through it.
- **Left out:**
  - Keep only the separate checks. It fails the goal, because each new
    controller entry needs a new check.
  - A kernel fence at each workload start. The user rejected it on
    3 December 2026, and it needs the same unverified kernel features.
  - A separate machine for the workload. InstaBox gives one machine for each
    sandbox, and the trusted helpers must run on that machine.
  - The kernel parent-death signal, `PR_SET_PDEATHSIG`, on the child. It
    stops only the direct child, and the rest of its group stays.
  - Protection of the supervisor from the out-of-memory killer, alone. A
    root `SIGKILL` or a crash still loses the supervisor.
- **Wider fix:** D. It closes the three classes with one boundary.
- **Previous examples:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md` proposes a
    cgroup for each Boat and InstaBox resize helper as its option C. A
    missing live check of cgroup v2 control blocks it too. That check runs
    in a Boat sandbox and on an InstaBox machine, so the InstaBox live check
    of this item also serves that option.
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`
    proposes a cgroup for the E2B resize helper as its option D. It needs a
    live check of cgroup v2 control in an E2B sandbox. A check on one
    provider does not unblock the others.
  - The user decision of 3 December 2026 on a desktop started later kept the
    workload namespace as the wider fix of the desktop.
- **Related:**
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: its option
    C is option C here. The direct fix of that item does not wait for this
    item.
  - `plans/follow-ups/instabox-desktop-listener-rule.md`: option B here
    closes its class for every port and address. The direct fix of that item
    does not wait for this item.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md` and
    `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`: the
    same process scope for the resize helpers of Boat, InstaBox, and E2B.
    One shared process-scope helper can serve all of them. Neither item
    waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: the shared helpers
    stop process groups with several separate loops. Option A here gives
    each of them one stop target. Neither item waits for the other.
  - `plans/follow-ups/workload-launchers-lack-shared-child-entry.md`: the
    launchers must keep the order of the privilege drop and the directory
    change inside any namespace of this item. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: its
    reclaim can stop an orphaned workload through the process scope of
    option A. Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: its option D
    reclaims an orphaned process attempt and stops its child through
    `terminate_group`, by the same reclaim rule as the InstaBox lease.
    Option A here gives that stop a process scope. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: its
    option C, a workload namespace, is this item and the wider fix of that
    item. The direct fix of that item does not wait for this item.
- **Recommendation:** D, in stages after the live check. It is the only
  option that closes all three classes. The process scope can come first,
  because the template already has `systemd-run`. Use the second form of A,
  which kills the group only without a normal end, because it keeps
  background servers working and changes no process rule that callers see.
- **Decision:** Cal decided on 5 December 2026 to apply option D, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because every option needs kernel features or
  systemd behaviour that no check has shown on InstaBox, and that live check
  needs credentials.
