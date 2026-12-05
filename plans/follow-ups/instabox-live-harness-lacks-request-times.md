# InstaBox live harness prints no request times

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 2, finding 8. It
  holds the wider fix of that finding, its option C, which the branch split
  off. The branch applied option B of the finding: the item
  `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md` now
  names timestamped live output as the source of its read times.
- **Location:** `crates/sandbox-instabox/tests/live_instabox/transport.rs:41-99`
  (`LiveTransport`) and `:140-149` (`report_runtime`),
  `crates/sandbox-instabox/tests/live_instabox/terminal_budget_tests.rs:85-98`
  (`report_budget`), and the live output sentences in the Development
  section of `crates/sandbox-instabox/README.md` (`:535-538` and
  `:565-576`).
- **Reason:** The fix changes only the ignored live target and one README
  section, and the branch that found the gap gave the manual workaround.

- **Terms:**
  - **Live target:** the `live_instabox` test target, which the
    `live-instabox` feature compiles. Each of its tests has `#[ignore]` and
    calls the real InstaBox API with `INSTABOX_API_KEY`, so a run costs
    money.
  - **`LiveTransport`:** the test transport of the live target. It wraps the
    production transport and prints one stderr line when each request
    returns.
  - **Execution cutoff:** the completion deadline of a terminal call less
    its 6-second termination reserve. A helper reply or a chunk download
    after the cutoff fails the call.
- **Background:**
  - `LiveTransport` prints the method, the route template, and the HTTP
    status of each control request, for example
    `GET /v1/machines/{id}: HTTP 200`. For each runtime request it prints
    `exec: ok`, `SSE exec: ok`, `staged upload: ok`, or
    `chunk download: ok`, or the error. It prints no time.
  - `report_budget` prints the time of a whole terminal call after the call
    ends, in the form `InstaBox <stage>: <seconds>s, adapter budget
    <budget>s`. Only the test
    `live_instabox_terminal_read_without_wait_completes_within_budget` uses
    it. No line marks the start of a call.
  - The README states the output rule of the live tests
    (`crates/sandbox-instabox/README.md:572-576`): "The tests print IDs,
    HTTP statuses, sizes, and times." They never print the key, a port
    token, an upstream URL, a command, process output, file bytes, or
    terminal bytes. A duration is a time, so it fits the rule.
  - Several decisions need the time of single requests:
    - The item `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`
      grades its likelihood again from a read without a wait. It compares
      the time to the reply of the helper exec, and the time to the last
      chunk download, with the execution cutoff 13.9 seconds after the
      start of the read. It times the staging cleanup apart.
    - Option B of `plans/follow-ups/reconcile-limits-too-short.md` needs the
      time of a reconcile exec of a large file on InstaBox. No live test
      reaches a reconcile exec today. The adapter sends one only after a
      write that fails or gives no clear result (`reconcile` and
      `resolved_cleanup` in `crates/sandbox-instabox/src/files/write.rs`),
      and every live write succeeds.
      `plans/follow-ups/instabox-process-result-waits-for-cleanup.md` uses
      the time of cleanup execs, 1.86 to 2.00 seconds in the live run of
      4 December 2026.
    - A design call of 5 December 2026 sized the InstaBox terminal budgets
      on at least 6 seconds for a bootstrap exec and 3 seconds for any other
      exec, plus a margin. It said that live reruns confirm the values. A
      rerun confirms that sizing only with the time of each bootstrap exec
      and each other exec.
    - `plans/follow-ups/instabox-terminal-wake-allowance.md` needs the time
      of a first exec that wakes a suspended machine.
      `plans/follow-ups/instabox-large-terminal-read-misses-cutoff.md` needs
      the time of a chunk download.
  - Today a person gets these times only with an outside tool. The person
    pipes the general live command of the README through a tool that puts a
    timestamp on each line, such as `ts '%.s'` from moreutils, and subtracts
    the timestamps of the lines. The start of a call is the timestamp of its
    `report_budget` line less the printed time.
- **Problem:** `LiveTransport` prints no duration for a request, and no line
  marks the start of a timed call. So the output of a paid live run gives
  only the time of each whole terminal call. The time of one exec or one
  chunk download needs an outside tool and manual subtraction.
- **Impact if no action:** Each regrade or budget check that needs request
  times needs a person to timestamp and subtract the output, or a second paid
  run. A run without that step cannot confirm the 6-second and 3-second exec
  sizing.
- **Root question:** How does a paid InstaBox live run record the time of
  each request, so that a reader can check each phase of a budget from its
  output?
- **Options:**
  - **A.** Print the duration of each request on its existing line, and mark
    the start of each timed call. Effort: Small.
    - In `LiveTransport`, take an `Instant` before each delegated call, and
      add the elapsed time to the line that it prints, for example
      `exec: ok, 2.31s`. Print no command text, as today.
    - In `report_budget`, print one line when the call starts.
    - The `SSE exec` line prints when the stream opens
      (`transport.rs:85-90`), so its time covers only the open of the
      stream, not the run of the command.
    - The change is about ten lines in the ignored live target. Update the
      live output sentences of the Development section of
      `crates/sandbox-instabox/README.md` (`:535-538` and `:565-576`) to
      say that the output gives the time of each request.
    - Cost: longer output lines.
  - **B.** Keep the code, and timestamp the stderr lines with an outside
    tool. Effort: Small.
    - Add `2>&1 | ts '%.s'`, or an equivalent, to the live command, and
      subtract the timestamps of adjacent lines.
    - Cost: no code, but each reader must do it and must know the line order
      of each call. A timestamp marks when the line reaches the tool, not
      when the request starts.
- **Left out:**
  - Durations from the production transport, for example a `tracing` span
    for each request. It adds production diagnostics for a need of the live
    tests, and each new diagnostic needs a check for secret exposure.
  - A separate live test that only times execs. It costs another paid run,
    and A gets the same times from the runs that already happen.
- **Wider fix:** A. Every later live run then records the time of each
  request, so no regrade depends on a manual step.
- **Previous examples:**
  - Review finding 8 of branch `calummoore/instabox-terminal-budgets-8jhk`,
    5 December 2026: the item
    `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md` asked
    to compare the whole read time with the 13.9-second window. That time
    includes the staging cleanup, which can run past the cutoff. The live
    output gave no time for each request, so no better comparison was at
    hand.
- **Related:**
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: the
    regrade that needs these times. A here gives it the time of the helper
    reply, of each chunk download, and of the cleanup. Neither item waits
    for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: its option B needs
    the time of a reconcile exec of a large file on InstaBox. No live test
    sends a reconcile exec today, so that measurement needs a new live case.
    A here then prints the time of that exec. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: it uses
    the time of cleanup execs. A here prints the time of each cleanup exec in
    the next live run. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: its options B
    and C need the time of a first exec that wakes a suspended machine. A
    here prints it once a live test uses a terminal on a machine that
    InstaBox suspended for idleness. No live test does that today. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-large-terminal-read-misses-cutoff.md`: its
    options A and C need the time of a chunk download. A here prints it.
    Neither item waits for the other.
  - `plans/follow-ups/live-loggers-print-raw-provider-codes.md`: a weaker
    link, the same file, `transport.rs`. Its options B and C change the code
    label of the InstaBox control lines, and A here adds a duration to the
    same lines. Its option A changes only the Boat live logger. The changes
    do not conflict. Neither item waits for the other.
- **Recommendation:** A. It gives every later live run the time of each
  request for about ten lines of test code, with no manual step.
- **Action:** fix after merge, apply A, because it changes only the ignored
  live target and its README section, and the branch that found the gap
  documented the manual workaround.
