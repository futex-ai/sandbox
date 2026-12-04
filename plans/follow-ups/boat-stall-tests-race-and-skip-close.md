# Stall tests race the recorder and skip close

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-01, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 4
  findings 502 and 503 and their finding check of 2026-12-01. Both were fix
  after merge, apply A. One item holds both, because the fixture change that
  removes the race of 502 is also the base of the close test of 503.
- **Location:** `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_recorder_faults.py:50-90`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_capture_tests.rs:38-57`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:116-165`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_identity_tests.rs:233-266`.
- **Reason:** The owner's third fix round has ended, and both problems are in
  tests, so no product behaviour waits for them.

- **Terms:**
  - **Recorder:** the child that the Boat terminal supervisor forks. It
    starts the workload shell and copies PTY output into a private pipe
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py`).
  - **Drain window:** the 1.25 seconds after a shell exit or a close start in
    which the recorder still copies PTY output (`terminal_pty.py:5-6`,
    `:116-131`).
  - **Pipe wait:** time that the recorder spends blocked on a full
    transcript pipe. `blocked_at` marks its start (`terminal_pty.py:157-161`),
    and `pipe_wait` adds up the finished waits (`:146-147`).
  - **Stall test:**
    `terminal_capture_drains_after_a_transcript_write_stalls_on_shell_exit`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_capture_tests.rs:38-57`)
    with its fixture hook `stall_transcript_write`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_recorder_faults.py:50-90`).
  - **Supervisor fallback:** the supervisor's own stop path. It allows the
    recorder 1.5 seconds after a stop request (`terminal.py:130-135`). Then
    it sends TERM, waits 1.5 seconds, sends KILL, and waits 0.5 seconds
    (`terminal.py:34-50`).
- **Background:**
  - The drain-window rules are in `docs/boat-runtime.md:179-183`. After a
    natural shell exit, time blocked on the transcript pipe does not count
    toward the window. A close uses wall time for the full window.
  - `terminal_capture` subtracts the pipe wait only when no close is
    requested (`terminal_pty.py:122-126`).
  - Since 1 December 2026, the recorder uses one nonblocking PTY read,
    `terminal_pty_chunk`, for capture and for the end of the drain window
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:83-92`,
    `:127-131`). `FIONREAD` and `terminal_pty_empty` are gone from the
    helpers. A read that finds data at the window end leaves capture
    unconfirmed, so the terminal reports `Failed`.
    - The end check reads the PTY only when no chunk is pending. A held chunk
      still ends the window with `TimeoutError` (`terminal_pty.py:127-131`).
      So the close case of option A still expects `Failed` with a pending
      entry.
    - The test
      `terminal_capture_reports_failed_when_output_remains_at_the_drain_cutoff`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_capture_tests.rs:76-96`)
      and its hook `expire_drain_on_pty_read`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_recorder_faults.py:102-132`)
      freeze the recorder clock and advance it at a PTY read after a natural
      shell exit. The hook also makes `FIONREAD` report 0 in the recorder
      (`terminal_recorder_faults.py:125-128`), so a return to a `FIONREAD`
      check fails that test.
    - That test uses no close and no pipe stall. The change that added it
      did not change the stall test. So no other work waits for the clock or
      the close case of option A.
  - The stall test runs a shell that writes 4,096 bytes and exits with code
    49. It expects the full transcript, the state `exited`, and a complete
    capture entry.
  - Its hook waits for the real shell exit before the first PTY read
    (`terminal_recorder_faults.py:13-27`). It limits each PTY read to 1 KiB
    (`:53`), and it makes the transcript pipe hold one packet (`:63-69`).
  - The hook sets the pipe size with `fcntl.F_SETPIPE_SZ`
    (`terminal_recorder_faults.py:68`), a Python 3.10 constant. The real-UID
    tests run their fixtures with the host `/usr/bin/python3`.
    `crates/sandbox-runtime-assets/README.md:191` sets Python 3.10 as their
    minimum, so a new hook must keep to Python 3.10. CI runs the gate on
    `ubuntu-22.04`, whose `/usr/bin/python3` is 3.10, so the gate fails a hook
    that needs a newer Python.
  - On the first transcript write of the supervisor, the hook sets
    `stalling`, waits for `pipe_full`, and then sleeps 1.5 seconds
    (`terminal_recorder_faults.py:73-78`). The recorder side sets
    `pipe_full` when the pipe is not writable before its write (`:79-86`).
  - So the sleep starts before the recorder tries the write. If the recorder
    pauses there until the sleep ends, its write succeeds at once. The
    recorder then counts the pause as drain time, and it can time out with
    output still queued.
  - Other pauses of about 1.25 seconds outside a confirmed pipe wait have the
    same effect. Examples are the `stalling.wait` before the second packet
    (`terminal_recorder_faults.py:81`) and the gap between the failed write
    and `blocked_at` (`terminal_pty.py:148-158`).
  - The real-UID close test
    `terminal_close_ends_the_session_and_retains_the_record_and_transcript`
    (`terminal_identity_tests.rs:233-266`) closes a live shell that ignores
    TERM. Its shell never exits on its own, and it never holds the transcript
    pipe full.
  - On a close, the supervisor fallback ends a recorder that does not stop.
    It needs at least 3 seconds for that. The supervisor then exits with code
    49, and the capture entry stays pending, so the terminal reports `Failed`.
  - The close helper waits 2.75 seconds for the supervisor to exit
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:10`,
    `:175-184`). On a timeout it exits with code 49. The adapter then returns
    "Boat terminal close could not confirm the selector"
    (`crates/sandbox-boat/src/backend/terminal_operations.rs:90-92`).
  - So `Failed` with a pending entry cannot tell the window path from the
    supervisor fallback. The exit code of `terminal-close` can: with the
    fallback, the 2.75-second close wait expires before the fallback ends.
  - In a test, the close helper keeps the real clock. Only the supervise run
    gets the fault loader
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs:149-172`).
    `Attempt::run("terminal-close")` uses the plain loader
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:156-173`).
  - `terminal_input_clock.py` freezes `time.monotonic` and advances it at a
    selector event (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_input_clock.py:50-57`).
    The loader runs after the fixture, so the fixture can replace the clock
    of the product code.
  - The `testing` skill requires a fake clock for a timeout duration. It
    allows a real timeout that the test expects to expire, when the test
    asserts no elapsed time.
- **Problem:** The stall test can fail when the recorder pauses for about 1.25
  seconds outside a confirmed pipe wait, although the recorder is correct. No
  test closes during a stalled drain. A change that kept subtracting the pipe
  wait after a close, whenever `shell_done` is true, would pass every test.
- **Impact if no action:** The required stall test can fail under runner load,
  although the recorder is correct. A regression in the close path would make
  close fail with an internal error, and no test would catch it.
- **Root question:** How do the real-UID tests prove both drain-window rules
  for a stalled transcript write, so that real time never decides the result?
- **Options:**
  - **A.** Build the time controls once in `terminal_recorder_faults.py`, and
    write both cases on them. Effort: Medium.
    - Freeze the recorder clock between advances, as
      `terminal_input_clock.py:57` does. A real clock plus an offset still
      counts a real pause.
    - Advance the clock only inside a confirmed pipe wait: after `blocked_at`
      is set and the writer is registered (`terminal_pty.py:157-161`), and
      before the `pipe_wait` update (`:146-147`). An advance at today's
      `pipe_full` point comes before `blocked_at`, so the recorder counts it
      as drain time.
    - The recorder registers the writer for `EVENT_WRITE` only after it sets
      `blocked_at` (`terminal_pty.py:158-161`). So a wrapped
      `selectors.DefaultSelector` can advance the clock while the writer is
      registered. `terminal_input_clock.py:50-59` shows how to wrap the
      selector.
    - Release the held transcript write by an event, not by a sleep. Keep the
      assertions of the stall test.
    - Add the close case. When the pipe wait starts, the hook writes a marker
      file, as `screen_resize_deadline.py:24` writes `clock-advanced`. The
      Rust test waits for the marker, and then it runs a real
      `terminal-close`.
    - The hook also wraps `signal.signal`. Then the stop handler of
      `terminal_watch_stop` (`terminal_pty.py:12-21`) advances the recorder
      clock to the wall-time cutoff when the close request arrives. Require
      the recorder to exit before the writer is released.
    - The close case checks `Failed`, a pending entry, and that
      `terminal-close` exits 0. The exit code tells the window path from the
      supervisor fallback.
    - Freeze the supervisor clock too, so that its fallback cannot end the
      recorder. The close helper keeps the real clock, so its 2.75-second wait
      is real time. With the regression, close then times out and exits 49.
    - The stall-test part alone is Small.
  - **B.** Test the timeout at the recorder-loop boundary with injected time,
    readiness, and close. Keep the real-UID test for the bytes and the
    capture outcome. Effort: Medium.
    - B tests the private helper `terminal_capture`, which the `testing`
      skill does not allow. It also needs a new Python harness.
  - **C.** Fix the stall test as A does, but write the close case on real
    wall time with the held write only. Effort: Medium.
    - After a natural exit, an event holds the transcript write of the
      supervisor until the recorder exits. The recorder writes a marker when
      it waits on the pipe. The test then runs `terminal-close`, and it
      checks exit 0, `Failed`, and a pending entry.
    - The regression path takes at least 3 seconds: the 1.5-second stop
      deadline of the supervisor, then its 1.5-second wait before KILL. So
      the 2.75-second close wait normally expires first.
    - The margin is only 0.25 seconds of real time. If the close helper runs
      0.25 seconds late, it sees the supervisor exit, and the test passes.
      That misses the regression, but it never fails a correct build.
    - Cost: up to 1.25 seconds of real time for each run. The pass path uses
      the same 2.75-second close budget as every close test.
    - The close case of C needs only the held write, not the clock of A.
- **Left out:**
  - A longer sleep in the hook. It moves the race, and a pause of about 1.25
    seconds before `blocked_at` fails the test at any sleep length. It also
    raises a test time limit, which is the user's choice.
  - Set `pipe_full` only after the failed write. It fails the goal for the
    same reason.
  - A clock seam in product code. A is better on every point, because the
    fixture can already replace `time.monotonic`.
  - Retry or quarantine the test. The `testing` skill does not allow them.
  - A product change that keeps the close deadline apart from the pipe-wait
    count. It changes product code, and the rule still needs its test, so it
    replaces neither A nor C.
  - The existing close test as the host (`terminal_identity_tests.rs:233`).
    Its shell never exits on its own, so it cannot reach the stalled state
    after a natural exit.
  - One shared clock module for every real-UID fixture. The clock of A
    serves both cases. The input clock (`terminal_input_clock.py`), the
    resize clock
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/screen_resize_deadline.py:17-28`),
    and the drain-cutoff clock of the hook `expire_drain_on_pty_read`
    (`terminal_recorder_faults.py:102-132`) advance at other events. The
    drain-cutoff clock advances at a PTY read that returns data.
- **Wider fix:** None. The fake-clock rule of the `testing` skill is already
  in force. A lint for `sleep(` in fixtures would be a new lint, which is the
  user's choice.
- **Previous examples:** Commit `49f4251` of 2026-11-29 on the source branch
  advances a fake clock at a PTY readiness event
  (`terminal_input_clock.py:50-57`).
- **Related:**
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same close
    path. Its option A makes the close wait longer than the supervisor
    fallback. Then option C here no longer catches the regression, and
    option A here catches it only after the longer wait. Whichever item lands
    second must keep the close case able to fail.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the same
    test file, `terminal_capture_tests.rs`. Option D there changes the word
    `pending` in seven test places. The close case here checks for `pending`
    and becomes an eighth place. If option D lands after the close case, it
    must change that place too. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: the same kind
    of cause, real time that decides a test result. That item covers the
    fake-server terminal harness, and this item covers the real-UID fixture,
    so the fixes stay separate. Neither item waits for the other.
  - `plans/follow-ups/instabox-tls-tests-read-wall-time.md`: a weaker link,
    the same kind of cause, real time that decides a test result. That item
    covers the InstaBox TLS fixture, so the fixes stay separate. Neither item
    waits for the other.
- **Recommendation:** A. It follows the fake-clock rule, and it builds the
  controls once for both cases. Take the close case of C only if the clock of
  A cannot be built.
- **Action:** fix after merge, apply A, because the owner's third fix round
  has ended and both problems are in tests.
