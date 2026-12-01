# Stall tests race the recorder and skip close

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-01, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 4
  findings 502 and 503 and their finding check of 2026-12-01. Both were fix
  after merge, apply A. One item holds both, because the fixture change that
  removes the race of 502 is also the base of the close test of 503.
- **Location:** `crates/sandbox-boat/tests/trusted_runtime/terminal_recorder_faults.py:49-89`,
  `crates/sandbox-boat/tests/trusted_runtime/terminal_capture_tests.rs:38-57`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:119-166`,
  `crates/sandbox-boat/tests/trusted_runtime/terminal_identity_tests.rs:229-262`.
- **Reason:** The owner's third fix round has ended, and both problems are in
  tests, so no product behaviour waits for them.

- **Terms:**
  - **Recorder:** the child that the Boat terminal supervisor forks. It
    starts the workload shell and copies PTY output into a private pipe
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py`).
  - **Drain window:** the 1.25 seconds after a shell exit or a close start in
    which the recorder still copies PTY output (`terminal_pty.py:6-7`,
    `:119-134`).
  - **Pipe wait:** time that the recorder spends blocked on a full
    transcript pipe. `blocked_at` marks its start (`terminal_pty.py:158-162`),
    and `pipe_wait` adds up the finished waits (`:147-148`).
  - **Stall test:**
    `terminal_capture_drains_after_a_transcript_write_stalls_on_shell_exit`
    (`crates/sandbox-boat/tests/trusted_runtime/terminal_capture_tests.rs:38-57`)
    with its fixture hook `stall_transcript_write`
    (`crates/sandbox-boat/tests/trusted_runtime/terminal_recorder_faults.py:49-89`).
  - **Supervisor fallback:** the supervisor's own stop path. It allows the
    recorder 1.5 seconds after a stop request (`terminal.py:130-135`). Then
    it sends TERM, waits 1.5 seconds, sends KILL, and waits 0.5 seconds
    (`terminal.py:34-50`).
- **Background:**
  - The drain-window rules are in `docs/boat-runtime.md:179-183`. After a
    natural shell exit, time blocked on the transcript pipe does not count
    toward the window. A close uses wall time for the full window.
  - `terminal_capture` subtracts the pipe wait only when no close is
    requested (`terminal_pty.py:125-129`).
  - The stall test runs a shell that writes 4,096 bytes and exits with code
    49. It expects the full transcript, the state `exited`, and a complete
    capture entry.
  - Its hook waits for the real shell exit before the first PTY read
    (`terminal_recorder_faults.py:12-26`). It limits each PTY read to 1 KiB
    (`:52`), and it makes the transcript pipe hold one packet (`:62-68`).
  - On the first transcript write of the supervisor, the hook sets
    `stalling`, waits for `pipe_full`, and then sleeps 1.5 seconds
    (`:72-77`). The recorder side sets `pipe_full` when the pipe is not
    writable before its write (`:78-85`).
  - So the sleep starts before the recorder tries the write. If the recorder
    pauses there until the sleep ends, its write succeeds at once. The
    recorder then counts the pause as drain time, and it can time out with
    output still queued.
  - Other pauses of about 1.25 seconds outside a confirmed pipe wait have the
    same effect. Examples are the `stalling.wait` before the second packet
    (`terminal_recorder_faults.py:80`) and the gap between the failed write
    and `blocked_at` (`terminal_pty.py:149-159`).
  - The real-UID close test
    `terminal_close_ends_the_session_and_retains_the_record_and_transcript`
    (`terminal_identity_tests.rs:229-262`) closes a live shell that ignores
    TERM. Its shell never exits on its own, and it never holds the transcript
    pipe full.
  - On a close, the supervisor fallback ends a recorder that does not stop.
    It needs at least 3 seconds for that. The supervisor then exits with code
    49, and the capture entry stays pending, so the terminal reports `Failed`.
  - The close helper waits 2.75 seconds for the supervisor to exit
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:10`,
    `:175-184`). On a timeout it exits with code 49. The adapter then returns
    "Boat terminal close could not confirm the selector"
    (`crates/sandbox-boat/src/backend/terminal_operations.rs:92-94`).
  - So `Failed` with a pending entry cannot tell the window path from the
    supervisor fallback. The exit code of `terminal-close` can: with the
    fallback, the 2.75-second close wait expires before the fallback ends.
  - In a test, the close helper keeps the real clock. Only the supervise run
    gets the fault loader
    (`crates/sandbox-boat/tests/trusted_runtime/terminal_fixture.rs:158-181`).
    `Attempt::run("terminal-close")` uses the plain loader
    (`crates/sandbox-boat/tests/trusted_runtime/fixture.rs:137-154`).
  - `terminal_input_clock.py` freezes `time.monotonic` and advances it at a
    selector event (`crates/sandbox-boat/tests/trusted_runtime/terminal_input_clock.py:50-57`).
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
      is set and the writer is registered (`terminal_pty.py:158-162`), and
      before the `pipe_wait` update (`:147-148`). An advance at today's
      `pipe_full` point comes before `blocked_at`, so the recorder counts it
      as drain time.
    - The recorder registers the writer for `EVENT_WRITE` only after it sets
      `blocked_at` (`terminal_pty.py:159-162`). So a wrapped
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
      `terminal_watch_stop` (`terminal_pty.py:13-22`) advances the recorder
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
  - The existing close test as the host (`terminal_identity_tests.rs:229`).
    Its shell never exits on its own, so it cannot reach the stalled state
    after a natural exit.
  - One shared clock module for every real-UID fixture. The clock of A
    serves both cases and the regression test of
    `plans/follow-ups/boat-recorder-end-check-misses-staged-output.md`. The
    input clock (`terminal_input_clock.py`) and the resize clock
    (`crates/sandbox-boat/tests/trusted_runtime/screen_resize_deadline.py:17-28`)
    advance at other events.
- **Wider fix:** None. The fake-clock rule of the `testing` skill is already
  in force. A lint for `sleep(` in fixtures would be a new lint, which is the
  user's choice.
- **Previous examples:** Commit `49f4251` of 2026-11-29 on the source branch
  advances a fake clock at a PTY readiness event
  (`terminal_input_clock.py:50-57`).
- **Related:**
  - `plans/follow-ups/boat-recorder-end-check-misses-staged-output.md`: the
    same code and the same fixture. Its regression test needs the
    recorder-only clock and the close case of option A here, so build this
    item first or in the same branch. Its options keep the `Failed` result
    that the close case expects, so this item does not wait for its answer.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same close
    path. Its option A makes the close wait longer than the supervisor
    fallback. Then option C here no longer catches the regression, and
    option A here catches it only after the longer wait. Whichever item lands
    second must keep the close case able to fail.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the same
    test file, `terminal_capture_tests.rs`. Option D there changes the word
    `pending` in six test places. The close case here checks for `pending`
    and becomes a seventh place. If option D lands after the close case, it
    must change that place too. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: the same kind
    of cause, real time that decides a test result. That item covers the
    fake-server terminal harness, and this item covers the real-UID fixture,
    so the fixes stay separate. Neither item waits for the other.
- **Recommendation:** A. It follows the fake-clock rule, and it builds the
  controls once for both cases. Take the close case of C only if the clock of
  A cannot be built.
- **Action:** fix after merge, apply A, because the owner's third fix round
  has ended and both problems are in tests.
