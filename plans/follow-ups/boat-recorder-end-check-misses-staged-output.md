# The recorder can confirm an incomplete transcript

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 4
  finding 501 and its finding check of 2026-12-01. The review asked the user.
  The check confirmed the finding, judged it not critical, and kept option C.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:93-95`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py:119-134`,
  `docs/boat-runtime.md:185-189`.
- **Reason:** The owner's third fix round has ended, and the finding is not
  critical, because it loses no data itself and needs a rare timing.

- **Terms:**
  - **Recorder:** the child that the Boat terminal supervisor forks. It
    starts the workload shell and copies PTY output into a private pipe
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_pty.py`).
  - **Supervisor:** the root Python process that owns the PTY, the
    transcript, and the control socket of one Boat terminal
    (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py`).
  - **Drain window:** the 1.25 seconds after a shell exit or a close start in
    which the recorder still copies PTY output (`terminal_pty.py:6-7`,
    `:119-134`).
  - **Completion result:** the private byte that the recorder sends to the
    supervisor when capture is complete (`terminal_pty.py:10`, `:176`,
    `:190`). Without it, the terminal reports `Failed`.
  - **Staged output:** PTY output that Linux holds in a kernel buffer before
    it moves the bytes to the queue that a read returns.
- **Background:**
  - The third fix round of 1 December 2026 added the completion result
    (commit `1be00c3`). The recorder sends it in three cases
    (`docs/boat-runtime.md:185-189`):
    - after it drains the PTY to EIO and the shell session ends
    - at the end of the drain window, when all session members have exited
      and the PTY has no unread bytes
    - when a close comes before the shell starts
  - In the first two cases, the recorder must have sent every byte that it
    read to the transcript pipe.
  - The supervisor marks the capture entry complete only with that result
    and a successful final transcript sync (`terminal.py:93-95`,
    `:200-201`).
  - The check at the window end is at `terminal_pty.py:130-134`. Capture ends
    normally when no read chunk is pending, no session member is alive, and
    the PTY returned EIO or `terminal_pty_empty` finds no unread bytes.
    Otherwise the recorder raises `TimeoutError` and exits with code 49 and
    no result (`:186-193`).
  - `terminal_pty_empty` asks the kernel with `FIONREAD`
    (`terminal_pty.py:93-95`). Normal capture uses a read instead
    (`terminal_pty_chunk`, `:84-90`), which treats EIO as the end of output.
  - Linux stages PTY output in a kernel buffer before it moves the bytes to
    the readable queue. `FIONREAD` counts only the readable queue. A read can
    move the staged bytes before it checks for more data.
  - The review cites the Linux v6.12 source: `drivers/tty/pty.c#L111-L119`,
    `drivers/tty/tty_buffer.c#L552-L566`, `drivers/tty/n_tty.c#L2248-L2269`,
    and `drivers/tty/n_tty.c#L2509-L2519`.
  - After a natural exit, time blocked on the transcript pipe does not count
    toward the window. A close uses wall time for the full window
    (`docs/boat-runtime.md:179-181`, `terminal_pty.py:125-129`). So a close
    that comes after a long pipe wait ends the window at the next loop pass.
  - The close decision of 22 September 2026: close does not drain or persist
    the transcript before it returns. Later cursor reads return the final
    bytes through the kept identity record. The contract says that close
    leaves draining and persistence to the supervisor
    (`docs/sandbox-terminal-screen-contract.md:59-60`).
  - Evidence from the finding check: an inline PTY test on a Linux 6.8 host,
    with no product code.
    - Directly after a read, `FIONREAD` was 0 while `POLLIN` showed more
      output in 10 of 151 checks.
    - The real check scans `/proc` for session members before it asks
      `FIONREAD` (`terminal_pty.py:131-132`, `:63-81`). With that scan, the
      miss occurred in 0 of 139 checks on an idle machine.
    - With the scan and 16 busy processes on 4 CPUs, the miss occurred in 75
      of 61,088 checks.
    - Each test PTY accepted only about 12 KiB while nothing read it. So
      after a stall, only a few reads drain the rest, and the close must
      come during those reads. A close during the pipe wait still reports
      `Failed` correctly. This supports the likelihood Rare.
    - The test showed the kernel miss without product code. Nobody ran the
      whole case of a close after a stall, which needs a timing. So the
      confidence is Medium.
  - A review finding is critical when it is a security problem, can lose
    data, or is a High product bug with the likelihood Common. This finding
    is not a security problem, and it is High but Rare.
  - It loses no data itself. In its scenario, the close ends the drain at
    once, so the staged bytes are lost under every option. With a correct
    check, the terminal reports `Failed` with the same transcript bytes.
    With the defect, it reports `Exited`.
  - The review asked the user, because it judged that the defect can still
    lose output. That reason does not hold, because the close bound drops
    those bytes under every option.
  - The root question asks what a read would return, not whether queued
    output remains. Queued output matches the readable queue that
    `FIONREAD` already counts. It hides the staged queue that causes the
    defect.
  - The round 3 fix of recorder errors named `FIONREAD` as its test for
    unread bytes, and commit `1be00c3` built that test. The fix here
    replaces only that test. The completion pipe, the result at the gate
    exit, and the confirmation with an outside holder stay.
- **Problem:** After a long pipe wait, a close can make the wall-time window
  expire just after the recorder empties the readable queue. More output can
  still be staged in the kernel. `FIONREAD` reports 0, so the recorder sends
  the completion result, although the doc requires that no unread bytes
  remain (`docs/boat-runtime.md:186-188`).
- **Impact if no action:** The supervisor publishes a partial transcript as
  complete. The caller sees `Exited` with missing output, where it must see
  `Failed`.
- **Root question:** How does the recorder prove, when the drain window ends,
  that a read of the PTY would return no more output?
- **Options:**
  - **A.** At the deadline, make one nonblocking read. Leave capture pending
    if the read returns data or an unexpected error. Effort: Small.
    - A also needs the regression test for staged output at the cutoff, so
      its effort gap to C is smaller than the grades show.
  - **B.** At the deadline, poll the PTY with a zero wait. Use read
    readiness to detect queued data, and a read to resolve a hangup.
    Effort: Small.
    - B relies on the Linux poll path to move staged input, as well as on the
      read path. B also needs the regression test.
  - **C.** Use one nonblocking read operation for both capture and the
    deadline check. Give it distinct results for data, temporary emptiness,
    and closure. Add a regression test for queued bytes at the deadline.
    Effort: Medium.
    - One read helper then decides both capture and the end condition, so no
      path can disagree with the read.
  - All options assume this: a Linux read or poll of the PTY master moves
    staged output to the readable queue before it reports empty. `FIONREAD`
    does not. The check did not open the v6.12 source, but its Linux 6.8 test
    agreed. A and C rely on the read path, which capture already uses to
    detect EIO.
  - The regression test must reach the cutoff directly after a read, without
    a sleep. Build it on the fixture of
    `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: a real close
    after a confirmed pipe wait, with the recorder clock at the cutoff.
  - A test cannot make the kernel miss happen on demand, because a kernel
    worker moves the staged bytes. The finding check saw the miss in only 10
    of 151 tries without the session scan.
  - So the fixture wraps `fcntl.ioctl`, and `FIONREAD` reports 0 while the
    PTY still holds bytes (`terminal_pty.py:94`). Today's code then reports
    `exited`, and option C reports `failed`, because C reads the PTY and does
    not ask `FIONREAD`.
- **Left out:**
  - Require EIO in every case. It reports `Failed` when an outside process
    holds an empty PTY open. That breaks the confirmation of
    `docs/boat-runtime.md:186-188` and the test
    `terminal_capture_completes_when_an_outside_process_holds_the_pty`
    (`crates/sandbox-boat/tests/trusted_runtime/terminal_capture_tests.rs:76-98`).
  - Extend the drain window. It changes the close budget, and the same check
    still runs at the end of the longer window.
  - Ask `FIONREAD` again after a sleep, or in a retry loop. It makes the race
    smaller, but it does not remove it.
  - A bounded final sweep after the window. It is a longer window in another
    form. It changes the documented close bound, so it needs the user. It
    also still needs the check of C when the pipe is full.
  - A PTY check by the supervisor after the recorder exits. It counts output
    that an outside holder writes after the recorder exits, so it reports a
    false `Failed`. It also splits one end condition over two processes.
  - A doc sentence that only the readable queue counts. The false `Exited`
    stays, and a documented guarantee becomes weaker.
- **Wider fix:** C. It gives normal capture and the deadline check the same
  way to decide whether output remains.
- **Previous examples:** None found for this kernel queue mismatch.
- **Related:**
  - `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: the same code
    and the same fixture. Both are about the deadline branch after a pipe
    wait (`terminal_pty.py:125-134`).
    - The regression test here needs its recorder-only fake clock and its
      close case. Build that item first or in the same branch.
    - Its close case expects `Failed` with a chunk still held. Every option
      here keeps that result, so the options do not conflict.
    - One branch can carry both items.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the same
    completion path. This item decides when the recorder may send the
    completion result. That item decides how the supervisor publishes the
    complete mark after the result and the transcript sync. The options do
    not conflict, and neither item waits for the other.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: it holds the only
    record of the close decision of 22 September 2026, which **Background**
    here copies. Its fix adds that decision to the terminal identity
    paragraph of the contract. Neither item waits for the other.
- **Recommendation:** C. One read helper decides both capture and the end
  condition, and C builds the documented condition. A is the direct fix. B
  depends on the poll path as well as the read path.
- **Action:** fix after merge, apply C, because the owner's third fix round
  has ended and the finding is not critical.
