# Close can fail while the supervisor still syncs

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope that the finding check of final review round 4 finding 503 found.
  The Boat terminal code is new on that branch, so the problem is only
  outside the scope of that review round. On 2026-12-02 the branch
  `calummoore/agent37-sandbox-provider-jnf8` added the Agent37 facts.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:198-202`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:168`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:142-148`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:10`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:207-226`,
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:131-141`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:34-60`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_control.py:10`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_control.py:175-195`,
  `crates/sandbox-agent37/src/backend/terminal_operations.rs:118-149`.
- **Reason:** The review round that found it did not change this wait, and
  the false error needs a slow disk during a close.

- **Terms:**
  - **Supervisor:** the root Python process that owns the PTY, the
    transcript, and the control socket of one Boat terminal
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py`).
  - **Recorder:** the child that the supervisor forks. It starts the workload
    shell and copies PTY output into a private pipe.
  - **Transcript:** the root-owned file `<terminal ID>.log` under
    `/var/lib/sandbox-boat/terminals` that keeps the terminal output.
  - **Close helper:** the trusted action `terminal-close`
    (`terminal_control.py:219-226`), which the adapter runs for a close.
  - **Storage lock:** the `flock` on the parent directory of the terminal
    storage (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:46-89`).
    A helper waits at most 2 seconds for it.
- **Background:**
  - The adapter close (`crates/sandbox-boat/src/backend/terminal_operations.rs:62-93`)
    runs the close helper with a 30-second command budget
    (`crates/sandbox-boat/src/backend/terminals.rs:31`,
    `terminal_operations.rs:68`).
  - The close helper selects the terminal under the shared storage lock
    (`terminal_control.py:219-226`). For a live supervisor, it calls
    `terminal_stop_supervisors`, still under the lock.
  - `terminal_stop_supervisors` sends TERM and waits at most
    `TERMINAL_CLOSE_TIMEOUT`, 2.75 seconds, for the supervisor to exit
    (`terminal_control.py:10`, `:207-216`). No doc states this value.
  - On a timeout, it raises a plain `TimeoutError` (`terminal_control.py:216`),
    and `terminal_dispatch` turns that into exit 49 (`:239-240`). The adapter
    then returns the internal error "Boat terminal close could not confirm
    the selector" (`terminal_operations.rs:90-92`).
  - After TERM, the supervisor asks the recorder to stop
    (`terminal.py:130-133`). The recorder ends within its 1.25-second
    wall-time window (`docs/boat-runtime.md:180-181`).
  - The supervisor then disposes of the recorder (`terminal.py:198-199`). It
    waits for the transcript thread (`:200`), whose last steps are the final
    transcript writes, `os.fsync(transcript)`, and the read of the
    completion result (`:80-95`).
  - When capture completes, `terminal_finish_capture` (`:201`) then syncs a
    new entry file and the directory (`:106`, `:112`). Then the supervisor
    raises `SystemExit` (`:202`).
  - `SystemExit` unwinds the `lifetime` stack of `terminal_supervise`, which
    holds the control-socket listener (`terminal.py:168`). The listener exit
    removes the socket and syncs the directory once more
    (`terminal_storage.py:142-148`). That sync runs also when capture fails.
  - The transcript gets only one sync, at the end (`terminal.py:93`). So the
    final sync must write every transcript page that the kernel has not
    written back yet.
  - The contract says: "Close leaves transcript draining and persistence to
    the supervisor" (`docs/sandbox-terminal-screen-contract.md:59-60`). The
    interface says that close "Idempotently closes one provider PTY while
    retaining durable identity for final transcript reads"
    (`crates/sandbox-interface/src/capability_terminals.rs:53-54`).
  - The close decision of 22 September 2026: close does not drain or persist
    the transcript before it returns. A drain at close was rejected, because
    it adds an ingestion path beside the cursor-based read API.
  - A retried close succeeds once the supervisor has exited, because the
    helper then finds no live supervisor to stop (`terminal_control.py:222-226`).
    While the supervisor still syncs, a retry waits again for 2.75 seconds.
  - Restored cleanup calls the same `terminal_stop_supervisors`, under the
    exclusive storage lock
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:79`,
    `:99`). So it also waits for live supervisors, at most 2.75 seconds in
    total, because `terminal_stop_supervisors` sets one deadline for all
    pidfds (`terminal_control.py:208`, `:214-216`).
  - The conformance cleanup counts every close error except `NotFound` as a
    failure (`crates/sandbox-interface/src/conformance_resources/ledger.rs:130-141`).
  - No test relies on the close wait to time out. The real-UID close tests
    that expect exit 49 cover identity conflicts.
  - The Agent37 adapter runs a copy of the same helpers. Its copy waits the
    same 2.75 seconds
    (`crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_control.py:10`,
    `:175-184`). The Agent37 close reports every result except an empty
    success and a clean exit 44 as the internal error "Agent37 terminal close
    could not confirm the selector"
    (`crates/sandbox-agent37/src/backend/terminal_operations.rs:118-149`).
  - An Agent37 root wrapper already gives each terminal action a remote
    budget from the call deadline
    (`crates/sandbox-agent37/src/runtime/helpers/terminal_action.py:31-66`).
    So option A in the shared helper can take its cutoff from that budget on
    Agent37 too.
- **Problem:** After a close, the supervisor exits only after the final
  transcript writes and sync and the two syncs of the capture publication. One
  more directory sync follows when its control socket closes. On a slow disk,
  this can take longer than the 2.75-second close wait, and close then returns
  an internal error for a terminal that stopped.
- **Impact if no action:** A caller sees a close fail for a terminal that did
  stop, so a strict cleanup fails, as the conformance cleanup does. A retry
  succeeds after the supervisor exits, so the harm is a visible defect with a
  workaround, which is why the severity is Medium.
- **Root question:** How does close confirm a stopped terminal within its time
  bound, when the supervisor still syncs the transcript after the session
  ends?
- **Options:**
  - **A.** Give the close helper a local cutoff from the call's own budget,
    in place of the fixed 2.75 seconds. Effort: Medium.
    - Copy the pattern that terminal input has used since commit `49f4251`.
      At dispatch, `Attempt::run` computes the remaining milliseconds of the
      attempt, less a 1-second return reserve. It gives them to
      `command::loader`, which appends them to the helper command
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:131-141`, `:26`,
      `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:69-71`).
    - The loader turns that number into a local `time.monotonic()` cutoff,
      and it refuses a number above 27,000 milliseconds
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:11`,
      `:54-60`).
    - Today Boat uses both places only for `terminal-input`. The loader
      refuses an extra argument for every other action, except
      `terminal-supervise`, the optional read argument of `terminal-identity`
      that InstaBox uses, and the forms that `action_arguments` accepts for
      `assemble`, `supervise`, and `attach` (`loader.py:34-50`, `:63-76`). A
      extends both places to `terminal-close`.
    - The manifest cannot carry the deadline. The adapter stages the manifest
      before dispatch, and an adapter `Instant` has no meaning inside the
      sandbox.
    - The helper sends TERM under the storage lock, as today. Then it waits
      on a duplicate of the pinned pidfd until the cutoff, after it releases
      the lock. A long wait then does not block restored cleanup or other
      helpers.
    - Keep the 2.75-second wait of restored cleanup. A slow final sync can
      make restored cleanup fail too, although it deletes that transcript in
      its next step. But restored cleanup holds the exclusive lock while it
      waits, so a longer wait would block every other terminal helper. Its
      own fix is a separate choice.
    - Cost: close reserves only the idle timeout (`ReservePolicy::Idle`,
      `terminal_operations.rs:69`). The idle timeout can be as short as 1
      second (`crates/sandbox-boat/src/runtime_conventions.rs:74-81`), and
      its default is 900 seconds (`crates/sandbox-boat/README.md:68`).
    - With A, a close can wait up to about 26 seconds of its 30-second
      budget. `TerminalAccess::helper` ends the attempt 3 seconds before
      completion (`TERMINATION_RESERVE`,
      `crates/sandbox-boat/src/runtime/configured/terminals.rs:29`,
      `:184-189`), and A keeps a 1-second return reserve. So an
      `IdleAutoPause` sandbox with a shorter idle timeout can stop during
      that wait.
    - A reservation of the whole budget, as restored cleanup has with
      `HelperDeadline` (`terminal_operations.rs:100`), changes the documented
      reservation rule (`docs/boat-runtime.md:121-131`). That rule is the open
      question of `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`,
      so A keeps `ReservePolicy::Idle`.
    - Cost: a disk slower than the budget still fails close.
    - A keeps the close decision: close itself still neither drains nor
      persists. It only waits longer for the supervisor exit, as today.
  - **B.** Confirm the end of the session, not the supervisor exit. The
    supervisor reports that the recorder has exited, for example with a
    marker in terminal storage. Close returns success when it sees the
    marker, and the supervisor syncs afterwards. Effort: Large.
    - Cost: the supervisor is still alive after close returns, so inspection
      reports `Ready` until it exits.
    - To avoid that, the identity helper must also read the marker. That is
      a new rule for the state of a closed terminal that still syncs, so it
      needs the user.
  - **C.** Keep the code. Document in `docs/boat-runtime.md` that close can
    return an internal error while the supervisor still syncs, and that a
    retried close succeeds after it exits. Effort: Small.
    - Cost: callers still see an error for a stop that happened. The new
      doc sentence is a new statement at the close boundary, so it needs the
      user.
- **Left out:**
  - A larger fixed close wait. A disk slower than the new value still fails
    close. A longer wait under the lock also blocks restored cleanup for
    longer. A covers more cases at the same cost.
  - Skip or defer the final sync on a close. It breaks the capture decision
    of 30 November 2026: the supervisor marks the capture complete only
    after the final transcript sync.
  - Let close drain and persist the transcript itself. It breaks the close
    decision of 22 September 2026 and the contract rule that close leaves
    draining and persistence to the supervisor.
- **Wider fix:** A. A wait that comes from the call's own budget is never
  shorter than the time that the call allows. So the helper stops failing for
  work that the budget covers.
- **Previous examples:** Commit `49f4251` of 2026-11-29 on the source branch
  bounded terminal input by one sandbox-local cutoff from the attempt budget.
  Option A copies that pattern for close.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md` and
    `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the Agent37
    copy has this defect, and a shared fix reaches it only through that
    swap. Neither item waits for the other.
  - `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: the same close
    path. Its close case catches a regression because the 2.75-second close
    wait is shorter than the supervisor fallback. Option A here makes the
    wait longer. Whichever item lands second must keep that close case able
    to fail.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the same
    code. Two of the syncs before the supervisor exit are the capture
    publication of `terminal_finish_capture`. Option D there replaces them
    with one sync of the entry, which shortens the exit. The sync of the
    listener exit stays. Neither item waits for the other.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    same close path and the same exception, on Boat and on InstaBox, which
    runs the same close helper. The storage-lock wait and the supervisor wait
    both raise a plain `TimeoutError` (`terminal_storage.py:55`,
    `terminal_control.py:216`).
    - That item gives the lock timeout its own exit code, which close maps to
      `BackendUnavailable`. Its new code must catch only the lock timeout, so
      that the supervisor wait here keeps exit 49. Otherwise this
      supervisor-wait timeout becomes `BackendUnavailable` too.
    - Option A here also releases the lock before the wait. Neither item
      waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    a weaker link, the same Boat runner. Option C there sends the read
    argument of `terminal-identity` through `Attempt::run`, as option A here
    sends a budget argument. Build one argument path in the Boat runner for
    both. Neither item waits for the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    reservation gap. Close reserves only the idle timeout, and option A here
    makes a close last longer. Options C and D there change what each gated
    call reserves, and both also cover close. Neither item waits for the
    other.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same storage
    lock. That item changes the drive steps that restored cleanup runs under
    the exclusive lock. A close needs the shared lock and waits at most 2
    seconds for it. Neither item waits for the other.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: it holds the only
    record of the close decision of 22 September 2026, which **Left out**
    here depends on. Its fix adds that decision to the terminal identity
    paragraph of the contract. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    kind of cause, a fixed Boat helper wait that is shorter than the work it
    waits for. There Boat stops the shared reconciler after 2 seconds. Its
    option C takes the limit from the budget of the attempt, as option A here
    takes the close wait from the budget of the call. The fixes stay
    separate, and neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    command path. Its option B and option A here each add a budget argument
    to an action through `command::loader` (`command.rs:69-71`). Its option B
    extends `action_arguments` (`loader.py:63-76`) for `release`, and option
    A here extends `terminal_arguments` (`loader.py:34-60`) for
    `terminal-close`. Whichever item lands second keeps the change of the
    other. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link. Option A here adds a budget argument to the `terminal-close`
    command, and the launcher test of option B there must cover it. Neither
    item waits for the other.
- **Recommendation:** A. It keeps the meaning of a successful close: the
  supervisor has exited, and the capture outcome is final. It removes the
  false error for every disk that finishes within the existing budget.
- **Action:** fix after merge, apply A, because the false error needs a slow
  disk, and A changes no documented bound and no state.
