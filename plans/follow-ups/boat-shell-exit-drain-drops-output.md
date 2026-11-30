# Shell-exit drain can drop the last output

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope that the finding check of final review round 3 finding 401 found.
  Commit `770b43a` added the recorder on that branch, so the problem is only
  outside the scope of that review round.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:102-113`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:119-121`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py:74-90`.
- **Reason:** The review round that found it did not change the recorder, and
  the loss needs a transcript write that stalls for more than 1.25 seconds.

- **Terms:**
  - **Supervisor:** the root Python process that owns the PTY, the
    transcript, and the control socket of one Boat terminal
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py`).
  - **Recorder:** the child that the supervisor forks. It starts the workload
    shell, copies PTY output into a private pipe, and ends the session
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py`).
  - **Transcript:** the root-owned file `<terminal ID>.log` under
    `/var/lib/sandbox-boat/terminals` that keeps the terminal output.
  - **Stop window:** the time that the recorder gives the session after a
    stop request or a shell exit. The recorder sends TERM at once and KILL
    after 0.5 seconds. It raises `TimeoutError` after 1.25 seconds.
  - **Outside holder:** a process outside the shell's session that keeps the
    PTY open, for example one that a tool starts with `setsid`.
    `terminal_session` counts only session members (`terminal_pty.py:61-79`),
    so such a process prevents EIO.
- **Background:**
  - The contract says that transcript capture starts before the shell, "so
    login-profile output and exits remain captured"
    (`docs/sandbox-terminal-screen-contract.md:39-42`).
    `docs/boat-runtime.md:179-180` says that on a shell exit or a TERM close,
    the supervisor syncs the transcript.
  - The recorder loop `terminal_capture` (`terminal_pty.py:91-124`) reads PTY
    chunks. It writes each chunk to the transcript pipe with a blocking write
    (`:119-121`). The pipe has the default capacity (`terminal.py:60`).
  - The transcript thread of the supervisor reads that pipe and writes each
    chunk to the transcript file (`terminal.py:74-90`). When a file write
    stalls, the pipe fills, and the recorder blocks in its pipe write.
  - A shell exit starts the stop window, as a close request does
    (`terminal_pty.py:102-104`). The constants are `TERMINAL_TERM_GRACE` 0.5
    and `TERMINAL_KILL_GRACE` 0.75 (`:5-6`).
  - The recorder checks the window at the top of each loop pass
    (`:107-113`), also after a blocked write returns. A stall of more than
    1.25 seconds after the exit raises `TimeoutError` before the recorder
    reads the rest of the PTY.
  - The recorder then kills the session and exits with code 49
    (`:140-148`). The bytes that are still in the PTY are lost.
  - For a close, the supervisor stop deadline of 1.5 seconds
    (`terminal.py:128`) and the close wait of 2.75 seconds
    (`terminal_control.py:10`, `:175-184`) depend on the window.
  - After a natural exit, no close waits, and the supervisor has no deadline.
    It waits for the recorder exit (`terminal.py:131-133`) and then for its
    transcript thread (`:194`). So a stalled write already keeps the
    supervisor alive, and the terminal stays `Ready` during the stall.
  - Today the supervisor then marks the capture complete, so the terminal
    reports `Exited` with a short transcript.
    `plans/follow-ups/boat-recorder-error-marks-capture-complete.md` holds
    that false result.
- **Problem:** After a natural shell exit, no close waits, but the recorder
  still applies its 1.25-second stop window to the final drain. A transcript
  write that stalls for longer than the window drops the last session
  output.
- **Impact if no action:** The transcript misses the last output of the
  session. Today the terminal reports `Exited`, so a caller takes the short
  transcript as final. After the fix of
  `plans/follow-ups/boat-recorder-error-marks-capture-complete.md`, the
  terminal reports `Failed`, but the output stays lost.
- **Root question:** How does the recorder keep all session output after a
  natural shell exit when the transcript write is slow?
- **Options:**
  - **A.** After a natural shell exit with no close request, stop the clock
    of the 1.25-second window while a write to the transcript pipe blocks.
    Effort: Medium.
    - Keep TERM at the exit and KILL at 0.5 seconds on wall time, so the
      session teardown stays bounded.
    - A close request keeps today's window, so the supervisor and close
      deadlines stay valid.
    - An outside holder that writes without a pause still ends the drain
      after 1.25 seconds of recorder time.
    - Cost: the recorder must measure the blocked time, for example with a
      non-blocking pipe and a wait for writability.
    - Test: a real-UID test stalls one transcript write past the window after
      the shell exits. It expects the full transcript.
    - Put the test in
      `crates/sandbox-boat/tests/trusted_runtime/terminal_capture_tests.rs`.
      Stall the write with a loader prefix through
      `TerminalFixture::start_with_loader`, as the directory-sync test does
      (`:11-30`, `:37-41`).
    - The prefix runs before the supervisor forks the recorder. So a hook on
      `os.write` also runs in the recorder, and it must match only the
      transcript descriptor.
  - **B.** After a natural shell exit, end the drain by state, not by time.
    Read until EIO, or until no session member is alive and the PTY has no
    unread bytes. Keep the window only for a close request. Effort: Medium.
    - This is the end condition of option C of
      `plans/follow-ups/boat-recorder-error-marks-capture-complete.md`.
    - Risk: an outside holder that writes without a pause keeps the drain,
      the supervisor, and a `Ready` terminal alive until a close.
  - **C.** Keep the recorder as it is. Let the transcript thread read the
    pipe at once and queue the bytes in memory for a second writer thread,
    so the pipe never fills. Effort: Medium.
    - Cost: a stalled write can hold up to the transcript limit in supervisor
      memory, at most 256 MiB (`TRANSFER_LIMIT`, `common.py:21`).
- **Left out:**
  - Change nothing beyond the fix of
    `plans/follow-ups/boat-recorder-error-marks-capture-complete.md`. It
    fails the goal, because that fix only reports the loss as `Failed`.
  - A longer fixed window after a natural exit. It fails the goal, because a
    stall longer than the new window still drops bytes.
  - A larger transcript pipe with `F_SETPIPE_SZ`. It fails the goal, because
    a long stall with a full pipe still drops bytes.
  - A drain of the PTY by the supervisor after the recorder exits. It breaks
    the contract rule that the supervisor "clips bytes from a private
    recorder pipe, drains overflow, and waits for recorder exit"
    (`docs/sandbox-terminal-screen-contract.md:33-35`).
  - Transcript writes in the recorder. It breaks the same rule, because the
    supervisor keeps the storage descriptor.
- **Wider fix:** A. It takes the time of a slow transcript write out of the
  bound of the session teardown. So no stall can cut the final drain after
  a natural shell exit.
  - A close keeps the 1.25-second window, because the supervisor deadline of
    1.5 seconds and the close wait of 2.75 seconds depend on it. So a stall
    during a close can still cut the drain.
  - Then the fix of
    `plans/follow-ups/boat-recorder-error-marks-capture-complete.md`
    reports that loss as `Failed`.
- **Previous examples:** Commit `1928e2c` of 2026-11-28 on the source branch
  made the supervisor keep draining the recorder pipe to EOF after a
  transcript write error. Its real-UID script
  `crates/sandbox-boat/tests/trusted_runtime/terminal_transcript_failure.py`
  checks that PTY output still drains during shutdown.
- **Related:**
  - `plans/follow-ups/boat-recorder-error-marks-capture-complete.md`: the
    same code, the timeout branch of `terminal_capture`. Its option C reports
    this loss as `Failed`, but it does not prevent the loss.
    - Its option C checks its end condition when the stop window ends.
      Option A here changes when the window ends after a natural exit.
      Option B here uses that end condition in place of the window.
    - One change can carry both. Neither item waits for the other.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the
    same file only. That item changes `terminal_finish_capture`
    (`terminal.py:93-114`). Option C here changes the transcript worker
    `terminal_record_transcript` (`terminal.py:74-90`). Both items add
    real-UID tests beside `terminal_transcript_failure.py`. The changes do
    not conflict, and neither item waits for the other.
- **Recommendation:** A. It takes the stalled write out of the window and
  keeps every bound of today, also for an outside holder that writes
  without a pause. It needs no extra memory.
- **Action:** fix after merge, apply A, because the loss needs a rare stalled
  write, and A changes no requirement and keeps every current bound.
