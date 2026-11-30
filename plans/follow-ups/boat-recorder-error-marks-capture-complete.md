# Recorder errors can report successful capture

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 3
  finding 401 and its finding check of 2026-11-30. The check confirmed the
  finding, added option C, and changed the recommendation from B to C.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:101-113`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:127-148`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py:183-196`,
  `docs/boat-runtime.md:177-184`.
- **Reason:** The source branch used both review fix rounds, and the finding
  is not critical, because it loses no data and needs a rare recorder error.

- **Terms:**
  - **Supervisor:** the root Python process that owns the PTY, the
    transcript, and the control socket of one Boat terminal
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py`).
  - **Recorder:** the child that the supervisor forks. It starts the workload
    shell, copies PTY output into a private pipe, and ends the session
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py`).
  - **Transcript:** the root-owned file `<terminal ID>.log` under
    `/var/lib/sandbox-boat/terminals` that keeps the terminal output.
  - **Capture entry:** the root-owned file `<terminal ID>.capture.json`
    beside the transcript. Its state is `pending` until the supervisor marks
    it `complete`.
  - **Identity helper:** the trusted action `terminal-identity`
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:165-172`).
    Inspection, output reads, and input use it to resolve a terminal to
    `ready`, `exited`, or `failed`.
- **Background:**
  - The terminal capture decision of 30 November 2026 chose a durable
    capture outcome. Each Boat terminal gets one capture entry, which the
    supervisor creates under the storage lock before it publishes the
    identity record.
  - By that decision, the supervisor marks the entry complete only after the
    final transcript fsync. The identity helper reports a failed capture when
    the recorded process exited on the same boot without that mark.
  - The adapter maps that report to `TerminalState::Failed`
    (`crates/sandbox-boat/src/backend/terminal_record.rs:106`). Close stays
    idempotent. A record from another boot stays `Exited`.
  - The recorder loop `terminal_capture` (`terminal_pty.py:91-124`) copies
    PTY chunks into the pipe. It returns the shell status only when the shell
    exited, the PTY returned EIO, and no session member is alive (`:105-106`).
  - A stop request or a shell exit starts the stop window (`:102-104`). The
    recorder sends TERM to the session, sends KILL after 0.5 seconds, and
    raises `TimeoutError` after 1.25 seconds (`:5-6`, `:107-113`).
  - On an exception during capture, the recorder kills the session
    (`:140-144`). On any exception, it exits with code 49 (`:147-148`). On
    success, it exits with the shell code, or 128 plus the signal number
    (`:145-146`). So every exit code can also come from the shell.
  - The transcript thread of the supervisor reads the pipe to EOF and writes
    the bytes up to the limit. After EOF, it raises a write error, if one
    happened, or syncs the transcript (`terminal.py:74-90`).
  - `terminal_serve` returns the exit code of the recorder
    (`terminal.py:131-133`). `terminal_supervise` then waits for the
    transcript thread and marks the capture entry complete (`:194-195`). It
    never checks why the recorder exited.
  - The identity helper already reports `failed` for a pending entry
    (`terminal_identity.py:69-73`). So no option changes the identity helper
    or the adapter.
  - The supervisor stop deadline of 1.5 seconds (`terminal.py:128`) and the
    close wait of 2.75 seconds (`terminal_control.py:10`, `:175-184`) depend
    on the 1.25-second window. All options keep that window.
  - `terminal_session` counts and signals only members of the shell's
    session (`terminal_pty.py:61-79`). A process that a tool starts with
    `setsid` or `start_new_session=True` can keep the PTY as its output.
  - With such an outside holder, the recorder never reads EIO after a shell
    exit or a close. It times out after 1.25 seconds, although it copied all
    session output. Today that terminal reports `Exited`, which is correct.
  - The contract says: "An adapter that detects a transcript storage failure
    reports the terminal as `Failed`"
    (`docs/sandbox-terminal-screen-contract.md:53-54`). The capture decision
    covers a recorder failure too, because bytes that the recorder drops
    never reach storage.
  - The contract also says that the supervisor "clips bytes from a private
    recorder pipe, drains overflow, and waits for recorder exit"
    (`docs/sandbox-terminal-screen-contract.md:33-35`).
  - The capture paragraph of `docs/boat-runtime.md:177-184` names only the
    transcript sync as the condition of a complete entry.
  - E2B never reports `Failed` for a terminal, so this item covers Boat only.
  - A review finding is critical when it is a security problem, can lose
    data, or is a High product bug with the likelihood Common. This finding
    is none of these. The recorder error drops the bytes. This finding only
    reports that loss as `Exited` instead of `Failed`, and it is rare.
- **Problem:** A recorder timeout or error exits with code 49 and closes the
  pipe. The transcript thread can then sync a partial transcript with no
  error. The supervisor marks the capture complete, and the adapter reports
  `Exited`.
- **Impact if no action:** A caller can accept an incomplete transcript as
  final and miss terminal output.
- **Root question:** How does the supervisor learn, before it marks capture
  complete, that the recorder ended with all session output copied?
- **Options:**
  - **A.** Give recorder errors a distinct process termination status.
    Require a normal recorder exit before the supervisor marks capture
    complete. Effort: Small.
    - The shell status already uses every exit code, so the recorder must
      die by a signal on an error.
    - A takes any normal exit as success. A normal exit path that a later
      change adds then passes with no check.
    - A keeps the rule "drain to EIO, else time out". So a terminal with an
      outside holder reports `Failed` with a complete transcript.
  - **B.** The recorder sends a private completion result after it drains
    the output. The supervisor requires that result and a successful
    transcript sync before it marks capture complete. Effort: Medium.
    - B needs a new private channel. The gate pipe runs only from the
      supervisor to the recorder (`terminal.py:63-65`). The recorder closes
      every descriptor except the PTY pair, the transcript pipe, and the
      gate (`terminal_pty.py:131`).
    - An example is a second pipe that the recorder keeps and the shell
      closes. The shell already closes every descriptor except 0, 1, and 2
      (`terminal_pty.py:48`).
    - The supervisor can read the result after EOF inside
      `terminal_record_transcript`, so `captured.result()` stays the one
      gate.
    - The gate exit before the shell starts (`terminal_pty.py:132-133`) must
      also send the result. Otherwise a close during startup reports
      `Failed`.
    - B also keeps the rule "drain to EIO, else time out", so it has the
      same false `Failed` for an outside holder.
  - **C.** Apply B, with its result at the gate exit, and change the timeout
    branch of `terminal_capture`. Effort: Medium.
    - At the end of the stop window, the recorder ends normally and sends
      the result when two things are true. Every session member has ended.
      The PTY master has no unread bytes: `FIONREAD` reports 0.
    - Then only a process outside the session can still hold the PTY.
    - A timeout with a live session member or with unread bytes sends no
      result. An I/O error or a crash also sends no result.
    - Tests: a real-UID test with an outside holder expects `exited` and a
      complete entry. A test with an injected recorder error expects
      `failed` and a pending entry.
    - Put both tests in
      `crates/sandbox-boat/tests/trusted_runtime/terminal_capture_tests.rs`.
      A Python prefix through `TerminalFixture::start_with_loader` injects a
      fault, as the directory-sync test does (`:11-30`, `:37-41`).
    - For the outside holder, the shell profile can start a `setsid` child
      that keeps the PTY open.
    - Risk: an outside holder that writes without a pause still has unread
      bytes at the timeout, so its terminal reports `Failed`.
  - Each option adds the recorder condition to the capture paragraph of
    `docs/boat-runtime.md:177-184`. The contract needs no change.
- **Left out:**
  - Treat exit code 49 as a recorder error. It fails the goal, because a
    shell can also exit with 49.
  - Move capture into the supervisor. It breaks the contract rule that the
    supervisor clips bytes from a private recorder pipe and waits for
    recorder exit.
  - Exempt every timeout after the session ends. It fails the goal, because
    a stalled transcript write leaves unread session bytes in the PTY after
    the session ends.
  - Let the supervisor drain or check the PTY after the recorder exits. It
    fails the goal, because it cannot see a chunk that the recorder read but
    did not write. A drain also still needs a verdict.
  - Send an end frame inside the transcript pipe. It is a form of B with no
    gain.
  - Decide in the identity helper. The helper sees only what the supervisor
    records, so it needs the same recorder result.
- **Wider fix:** C. The explicit recorder result of B is the structural part.
  Without that result, the entry stays pending, whatever stopped the
  recorder. C keeps that part and removes the false `Failed` of B. A is the
  direct fix.
- **Previous examples:**
  - Commit `1928e2c` of 2026-11-28 on the source branch kept transcript write
    errors through recorder shutdown. After a write error, the supervisor
    asks the recorder to stop, drains the pipe to EOF, and then reports the
    error (`terminal.py:74-90`, `:125`).
  - Commit `fe26c58` of 2026-11-25 on `main` made E2B resize cleanup require
    a known helper outcome before it confirms cleanup.
- **Related:**
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the
    same code. This item decides when `terminal_supervise` may mark capture
    complete (`terminal.py:183-196`). That item decides how
    `terminal_finish_capture` publishes the mark and how the identity helper
    reads it.
    - The options do not conflict. One change can carry both, so that the
      completion step changes once.
    - Both items change the capture paragraph of
      `docs/boat-runtime.md:177-184`.
  - `plans/follow-ups/boat-shell-exit-drain-drops-output.md`: the same code,
    the timeout branch of `terminal_capture`. Option C here reports a loss in
    the final drain as `Failed`, but it does not prevent the loss. That item
    prevents it.
    - Its option A changes when the stop window ends after a natural exit,
      and option C here checks its end condition at that point. Its option B
      uses the end condition of option C here in place of the window.
    - One change can carry both. Neither item waits for the other.
- **Recommendation:** C. B fixes the false `Exited`. But with today's end
  condition, B reports `Failed` for a complete transcript whenever a process
  outside the session holds the PTY. C keeps the fail-closed result of B and
  removes that false `Failed`.
- **Action:** fix after merge, apply C, because the source branch used both
  review fix rounds, and only a rare recorder error triggers the false result.
