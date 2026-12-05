# Launchers keep separate copies of the privilege order

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Security.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 2, finding 62 and
  its repeat, finding 101. The final call fixed the process launcher in the
  branch and split off option B. The options keep the letters of finding 62.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`
  (`enter_workload_directory` and `supervise`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:41-59`
  (`terminal_shell`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py`
  (`handoff`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_accounts.py:24-30`
  (`image_handoff`), `docs/instabox-runtime.md`, section Workload Boundary,
  and `docs/boat-adapter.md:157-158`.
- **Reason:** The shared entry changes the terminal launcher, which Boat
  terminals use and which is outside the milestones of the branch that found
  the defect.

- **Terms:**
  - **Workload:** the restricted non-root account that runs caller code.
  - **Launcher:** a trusted root helper that forks a child, drops the child
    to the workload identity, and runs the caller's program or shell in it.
  - **Privilege drop:** `handoff()` in `common.py`. It clears the
    supplementary groups, sets the group and the user of the workload, sets
    no-new-privileges, and sets the umask.
- **Background:**
  - The section Workload Boundary of `docs/instabox-runtime.md` says that
    caller processes, terminal shells, image setup, and screen helpers run as
    a restricted non-root workload account. `docs/boat-adapter.md:157-158`
    says: "The workload cannot traverse the controller home or trusted
    state."
  - Python's `Popen` applies its `cwd` argument before it calls
    `preexec_fn`. So the process supervisor entered the caller's directory as
    root, before the privilege drop. The child could keep a directory below
    an ancestor that the workload cannot traverse. Commit `a0aabd9` brought
    that order into the shared supervisor, which Boat also runs.
  - Review round 2 fixed the process launcher. `enter_workload_directory` in
    `process.py` calls `handoff()` and then `os.chdir(directory)`, and
    `supervise` passes it as `preexec_fn` with no `cwd`. The fix applies to
    every mode of the shared supervisor, so Boat gets it too.
  - The terminal launcher keeps its own copy of the order. `terminal_shell`
    in `terminal_pty.py` calls `handoff()`, then arms the parent-death signal,
    then calls `os.chdir(manifest.get('cwd') or bundle['workspace'])`, and
    then runs `bash -il`. It exits 49 on any error. Its order is already
    safe.
  - `image_handoff` in `image_accounts.py` repeats the privilege drop of
    `handoff()` without the umask. It changes no directory.
  - So two launchers keep the order "drop privileges, then enter the
    directory", and two functions keep the drop. A later edit of one copy
    does not reach the other.
- **Problem:** The safe order of the privilege drop and the directory change
  lives in separate copies in the process and terminal launchers. The process
  copy had the wrong order until review round 2, so a copy can drift back
  without a test of the other launcher catching it.
- **Impact if no action:** A later change of either launcher can again let a
  workload start in a directory that its own permissions cannot reach, and
  so read entries below the controller home or trusted state.
- **Root question:** How do all workload launchers enter the caller's
  directory only with the workload identity, by one rule?
- **Options:**
  - **B.** Give the shared helpers one child entry that drops privileges and
    then enters the directory, and call it from `supervise` and from
    `terminal_shell`. Keep the parent-death setup of the terminal after the
    drop, because Linux clears the parent-death signal when the user or the
    group of a process changes. Effort: Medium.
    - Move `enter_workload_directory` into `common.py`, which every action
      loads, and let `terminal_shell` call it.
    - Add real-account rows for the terminal launcher. A cwd below a `0700`
      directory that others can search fails before the shell starts. A
      workspace symlink to that directory fails in the same way. The process
      launcher already has these rows:
      `process_cwd_must_be_reachable_by_the_workload_in_both_supervisor_modes`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/supervisor_start_tests.rs:28-49`,
      which drives `supervisor_start.py`) uses a protected directory below
      the controller home and a workspace symlink to it, in the foreground
      and the detached mode. The terminal rows can copy it.
    - Cost: it changes the terminal launcher that Boat terminals use, and the
      terminal tests must stay green. The code change is small: three helper
      files.
  - **C.** Run each workload program through a separate unprivileged
    launcher program that selects the directory before it runs the program.
    Effort: Medium.
    - Cost: one more program and one more launch failure path, for the same
      order that B keeps in one function.
- **Left out:**
  - Option A of the finding: the process launcher alone. The branch applied
    it, and it leaves the terminal copy apart.
  - A check of the directory in the parent before a privileged `chdir`. The
    path can change between the check and the `chdir`.
  - `Popen`'s `user` and `group` arguments in place of `preexec_fn`. A local
    `strace` of Python 3.12 showed that the child still changes directory
    before it drops its groups.
  - A Rust rule that accepts only a cwd below `/workspace`. It is a new
    rejection, and the adapter cannot see a symlink that the workload puts in
    the sandbox.
  - A test for the class that starts every launcher with a protected
    directory. It needs the user's approval, and B removes the second copy.
- **Wider fix:** B. One child entry makes the privilege order common to every
  launcher, so a new launcher cannot pick the wrong order.
- **Previous examples:** The terminal launcher already dropped privileges
  before it changed directory, and the process launcher missed the same
  order until review round 2 of the same branch.
- **Related:**
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: a
    workload namespace hides controller paths only when the child enters its
    directory inside the namespace after the drop. The shared entry of B
    keeps that order for every launcher. Neither item waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: the same file,
    `terminal_pty.py`. That item lets `terminal_session` call a shared stop
    routine, and B lets `terminal_shell` call a shared entry. The changes do
    not conflict.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link. That item gives the helpers one directory API for root paths, and B
    changes how a child enters the caller's directory. The changes do not
    conflict.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: a weaker
    link, the same function, `supervise`. Option B here moves the child start
    into one shared entry, and options B and D there add a check before the
    child starts. Whichever change lands second keeps the check of the other.
    Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same function, `supervise`. Option B here moves the child start
    into one shared entry, and option B there makes the runner refuse a late
    launch and own the helper's group. Whichever change lands second keeps
    the other. Neither item waits for the other.
  - `plans/follow-ups/shared-recorder-shell-start-failures.md`: the same
    shell child, `terminal_shell`. Its options change how a failed directory
    change of that child reaches the caller. Whichever change lands second
    keeps the other. Neither item waits for the other.
- **Recommendation:** B. It keeps the order in one function that both
  launchers call, at the cost of a small change in three helper files.
- **Action:** fix after merge, apply B, because B changes the terminal
  launcher that Boat terminals use, outside the milestones of the branch
  that found the defect.
