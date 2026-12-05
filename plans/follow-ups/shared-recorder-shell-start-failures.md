# Terminal shell start failures look like normal exits

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, fixed its review finding that
  its shell check accepted an unusable shell. The finding check found the
  missing or inaccessible working directory, and the lane deferred the
  report of shell start failures in the shared recorder.
- **Location:** `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_pty.py:41-59`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_pty.py:169-192`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal.py:143-202`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:41-59`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:169-192`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:143-202`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_identity.py:69-73`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:54-68`,
  `docs/sandbox-terminal-screen-contract.md:44-61`.
- **Reason:** The recorder is shared helper code, and a typed start failure
  is a new terminal rule that the user must choose.

- **Terms:**
  - **Recorder:** the child of the terminal supervisor that forks the shell
    and copies PTY output to the transcript pipe.
  - **Identity record:** the durable record of a terminal that the
    supervisor publishes before the shell can run.
  - **Terminal supervisor:** the root helper in `terminal.py` that starts
    the recorder and publishes the identity record.
  - **Identity helper:** `terminal_identity.py`, which reports the state of
    a terminal from its records.
- **Background:**
  - The shell child of the recorder drops to the workload, changes into the
    requested working directory or the workspace, and starts `/bin/bash -il`
    (`terminal_pty.py:41-59` in the Agent37 copy). Any failure in these steps
    ends the child with exit 49 (`:58-59`).
  - The recorder treats that exit as a normal shell exit (`:169-192`). The
    supervisor has already published the identity record
    (`terminal.py:174-176`), so create returns a `Ready` terminal. The
    terminal then reports `Exited` with an empty transcript. The adapters
    report no exit code
    (`crates/sandbox-agent37/src/backend/terminal_output.rs:123`,
    `crates/sandbox-boat/src/backend/terminal_output.rs:86`, `:105`,
    `crates/sandbox-instabox/src/terminal/output.rs:60`).
  - Boat and InstaBox run the shared recorder in `sandbox-runtime-assets`,
    which has the same code: the shell child at
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:41-59`
    and the recorder at `:169-192`. Agent37 keeps its own copy until the
    swap of `plans/follow-ups/agent37-copied-trusted-runtime.md`. So a fix in
    the shared recorder reaches Boat and InstaBox at once. The shared
    supervisor is identical too: `terminal.py:143-202`, with the record
    publication at `:174-176`.
  - `terminal_report_state`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_identity.py:69-73`,
    identical in the Agent37 copy) already reports `failed` for an exited
    terminal of the same boot whose capture is incomplete.
  - E2B does not use these helpers. It passes the requested working
    directory to its own terminal start
    (`crates/sandbox-e2b/src/backend/terminals.rs:59`). Nobody checked what
    E2B reports for a bad working directory.
  - The terminal contract requires the record "before the interactive shell
    can run or exit" (`docs/sandbox-terminal-screen-contract.md:44-46`). It
    has no rule for a shell that cannot start.
  - Agent37 checks before each launch that the workload can start
    `/bin/bash --noprofile --norc -c :` from `/`
    (`crates/sandbox-agent37/src/runtime/terminal.rs:54-68`,
    `crates/sandbox-agent37/src/runtime/helpers/terminal_tools.py:12-45`). That
    check does not cover the working directory of the request.
- **Problem:** A terminal whose shell cannot start, for example because of a
  missing or inaccessible working directory, reports `Exited` with an empty
  transcript. The caller cannot tell it from a shell that started and exited.
- **Impact if no action:** A caller that passes a bad working directory gets a
  terminal that ends at once without a reason, and it must guess the cause.
- **Root question:** How does a terminal whose shell never started tell the
  caller so?
- **Options:**
  - **A.** Check the working directory as the workload before each launch,
    as Agent37 checks `/bin/bash`, and refuse create with a typed error.
    Effort: Small for each adapter. A directory that changes between the
    check and the start still gives `Exited`. Boat, InstaBox, and the shared
    helpers have no shell probe, so A adds a new probe to each of them.
  - **B.** Document that a shell start failure gives `Exited` with an empty
    transcript, in `docs/sandbox-terminal-screen-contract.md`. Effort:
    Small. It needs a check of what E2B reports first.
  - **C.** Let the recorder report a shell start failure to the supervisor,
    for example through a close-on-exec pipe that the shell child writes only
    when its start fails. The supervisor records the failure, and the
    identity helper reports `Failed` from `terminal_report_state`. Effort:
    Medium.
- **Left out:** A record that waits for the shell start: the contract requires
  the record before the shell can run, and that requirement stays.
- **Wider fix:** C. It covers every start failure, also one that no check
  can see in advance.
- **Previous examples:** The Agent37 shell probe of commit `9191c36` covers an
  unusable `/bin/bash`, but not the working directory. That commit is on the
  branch `calummoore/agent37-sandbox-provider-jnf8`, and `main` holds it in
  the squash commit `8b80191` (#31). The Agent37 process wrapper enters the
  working directory after the privilege drop and exits 126 when it cannot
  (`crates/sandbox-agent37/src/runtime/helpers/workload_exec.py:5-8`).
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: a fix in the
    shared recorder reaches Agent37 only through that swap. Neither item
    waits for the other.
  - `plans/follow-ups/workload-launchers-lack-shared-child-entry.md`: the
    same shell child, `terminal_shell`. Its option B moves the privilege
    drop and the directory change into one shared child entry. Option C
    here changes the same child, and option A checks the same directory
    step. Whichever change lands second keeps the other. Neither item waits
    for the other.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the
    same function, `terminal_report_state`, which option C here would make
    report `Failed` for a shell that never started. Whichever change lands
    second keeps the other. Neither item waits for the other.
- **Recommendation:** C. It reports each start failure from the process that
  sees it, and it keeps the record order of the contract.
- **Action:** ask the user, because C adds a terminal state rule, `Failed`
  for a shell that never started, that no requirement covers.
