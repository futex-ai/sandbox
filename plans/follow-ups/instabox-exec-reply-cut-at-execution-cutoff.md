# InstaBox drops helper replies at the execution cutoff

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-terminals-4o56`,
  review round 1, finding 3 and its finding check. The branch applied the
  check's option D, and this item holds the wider fix B. The options keep
  the letters of the finding and its check. Updated 2026-12-04, from the
  same branch, after review round 2. File and function citations replace
  the line numbers that a later fix of the branch moved. The item now links
  the item on the mapping of a refused exec and the item on a read that
  waits out a missing transcript. Updated 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 1, finding 3.
  The item now gives the InstaBox terminal budgets of 5 December 2026, the
  renamed timing test, and the live exec latency of 4 December 2026. After
  the regrade that the item asked for, the likelihood stays Rare. The
  confidence is now High, because the renamed test shows the lost reply.
  Updated again on 5 December 2026, from the same branch, review round 2,
  finding 8. The next regrade now compares the helper reply and the last
  chunk download of a read with the 13.9-second window, apart from the
  cleanup, and the item names the source of those times. The item also links
  the new items on live request times, on a wake on use, and on large reads.
- **Location:** `crates/sandbox-instabox/src/transport/runtime.rs:79-88`
  (`RuntimeRequest` and its single `timeout`),
  `crates/sandbox-instabox/src/transport/runtime.rs:90-98` (`ExecBody`),
  `crates/sandbox-instabox/src/transport/runtime.rs:141-195`
  (`runtime_request` and `runtime_response`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`
  (`Attempt::prepare_terminal_read` and `AbandonAttempt::clean`),
  `crates/sandbox-instabox/src/terminal/attempt.rs` (`execution_cutoff`,
  `bounded`, and `TerminalAccess::run_helper`),
  `crates/sandbox-instabox/src/terminal/transcript.rs` (`read`,
  `read_range`, and `download`),
  `crates/sandbox-instabox/src/trusted_runtime/budget.rs:42-52`
  (`Budget::classify`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37`
  (`CLEANUP_TIMEOUT`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:213-237`
  (`Attempt::run_prepared` and `Attempt::prepare_helper`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:246-252`
  (`bounded_cleanup`),
  `crates/sandbox-instabox/tests/instabox_control/terminal_timing_tests.rs:73`,
  `crates/sandbox-e2b/src/process/helper_run.rs:82-107`.
- **Reason:** The failure needs a helper reply near the execution cutoff,
  and the fix changes the shared InstaBox exec transport and its callers.

- **Terms:**
  - **Exec:** the InstaBox API call `POST /v1/machines/{id}/exec`, which runs
    one command for at most the `timeoutSeconds` of its body.
  - **Trusted helper:** a command that the adapter runs as root inside the
    machine through exec.
  - **Attempt:** one trusted runtime call with a random ID: a bootstrap exec,
    then helper execs and chunk transfers under one deadline, and then a
    cleanup under its own `CLEANUP_TIMEOUT` (`Attempt` in
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`).
  - **Shared exec pool:** the InstaBox pool of concurrent exec and file
    requests across every machine that an API key reaches. It holds 32
    requests on Free, 64 on Pro, and 256 on Builder and above
    (`docs/instabox-runtime.md`, Processes And Files).
  - **Completion deadline:** the time by which a terminal call returns to its
    caller.
  - **Execution cutoff:** the completion deadline less the 6-second
    `TERMINATION_RESERVE`, by which a helper must stop running. The reserve
    holds one cleanup exec under the 5-second `CLEANUP_TIMEOUT`, reply
    included, and a 1-second margin.
  - **Return window:** the 6 seconds between the execution cutoff and the
    completion deadline.
- **Background:**
  - For an output read, the completion deadline is the end of the requested
    wait plus 19.9 seconds: `READ_ALLOWANCE`, 20 seconds, less
    `HELPER_RETURN_RESERVE`, 100 milliseconds
    (`crates/sandbox-instabox/src/terminal/output.rs:17`, `:19`, `:45-46`).
    So its execution cutoff is the wait end plus 13.9 seconds
    (`execution_cutoff` in `crates/sandbox-instabox/src/terminal/attempt.rs`).
  - A design call of 5 December 2026, made by the orchestrator of branch
    `calummoore/instabox-terminal-budgets-8jhk`, set these values. The
    Terminals section of `docs/instabox-terminals-images-and-screens.md`
    gives the budget of each terminal call.
    - In the live run of 4 December 2026, each InstaBox exec took 1.84 to
      5.44 seconds. Under the budgets of that day, a read without a wait
      failed after 3.90 seconds.
    - The call raised `READ_ALLOWANCE` from 5 to 20 seconds and
      `TERMINATION_RESERVE` from 3 to 6 seconds. So the cutoff moved from 1.9
      to 13.9 seconds after the wait end.
    - Boat keeps the wait plus 5 seconds and its 3-second reserve.
  - The terminal contract says
    (`docs/sandbox-terminal-screen-contract.md:70-73`): "During bounded
    output polling, the identity helper receives an absolute completion
    deadline earlier than the outer deadline. The provider transport derives
    its execution cutoff by reserving the full termination window, and the
    remaining gap lets the completed helper result return to the caller."
  - An InstaBox output read runs one helper exec: the shared
    `terminal-identity` action with its read argument
    `<offset>:<max_bytes>:<budget_ms>`. The helper waits for new output,
    checks the record, opens the transcript under the storage lock, and
    exports the range into staging chunks. The adapter then downloads the
    chunks and cleans the attempt (`crates/sandbox-instabox/src/terminal/transcript.rs`).
  - The read gives the attempt the execution cutoff as its deadline
    (`transcript::read`). The adapter then uses that one instant for the
    run of the helper and for its reply:
    - `Attempt::prepare_helper` sets the request timeout to the time left
      until the cutoff (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:226-237`).
      `runtime_response` gives that timeout to the HTTPS request through
      `runtime_request` (`crates/sandbox-instabox/src/transport/runtime.rs:167`,
      `:153`). It also sends the same timeout, rounded up to whole seconds,
      as `timeoutSeconds` (`:171-173`).
    - `bounded(cutoff, ...)` stops the wait for the reply at the cutoff
      (`bounded` in `crates/sandbox-instabox/src/terminal/attempt.rs`). The
      read uses it for the helper exec, through the runner
      `TerminalAccess::run_helper`, which it shares with
      `TerminalAccess::helper`. It also uses it for each chunk download
      (`read_range` and `download` in
      `crates/sandbox-instabox/src/terminal/transcript.rs`).
    - `Attempt::run_prepared` checks the reply with `Budget::classify`
      (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:213-217`,
      `crates/sandbox-instabox/src/trusted_runtime/budget.rs:42-52`). A reply
      at or after the deadline gives `StepError::Expired`, unless it is a
      proven pre-start refusal.
  - The rounding shows in the test
    `terminal_output_reads_and_downloads_one_attempt_with_or_without_a_wait`
    (`crates/sandbox-instabox/tests/instabox_control/terminal_output_tests.rs`).
    A read without a wait sends `timeoutSeconds` 14 for an execution budget
    of 13.9 seconds. A read with a 30-second wait sends 44 for 43.9 seconds.
  - `prepare_terminal_read` computes the budget argument as the time left
    until the wait end. The helper adds that budget to its own clock when
    it starts (`terminal_arguments` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:34-46`).
    So its wait ends later than the adapter's wait end, by the time that the
    exec takes to start it. That start includes the HTTPS hop through the
    InstaBox API, the controller's login shell, `sudo`, and Python.
  - So the 13.9 seconds after the wait end hold the start of the helper, its
    final check, its export, and its reply. A read without a wait also fits
    its machine read and its bootstrap exec into them.
  - Before the change of branch `calummoore/instabox-terminals-4o56` of
    4 December 2026, the read ran a separate identity exec whose cutoff was
    0.9 seconds after the wait end. That branch put the identity check and
    the export in one helper exec with the read's own cutoff, then 1.9
    seconds after the wait end.
  - The paused-clock test
    `terminal_output_accepts_a_reply_after_the_wait_only_before_the_cutoff`
    (`crates/sandbox-instabox/tests/instabox_control/terminal_timing_tests.rs:73`)
    holds the helper reply of a read with a 5-second wait. A reply 13,899
    milliseconds after the wait end succeeds. A reply 13,900 milliseconds
    after the wait end fails with `BackendUnavailable`, although 6 seconds
    of the completion budget remain. The test
    `terminal_output_stops_dispatch_at_the_execution_cutoff` (`:22`) shows
    that the read sends nothing after the cutoff.
  - After the download, the read runs `AbandonAttempt::clean`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`).
    It runs `clean` until the earlier of the completion deadline and the
    5-second `CLEANUP_TIMEOUT` of `bounded_cleanup`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37`,
    `:246-252`). If `clean` does not succeed, the drop of the guard runs the
    abandon helper once, in a spawned task.
  - The likelihood depends on the exec latency of a live InstaBox machine.
    The live run of 4 December 2026 measured 1.84 to 5.44 seconds for each
    exec. The ignored live test
    `live_instabox_terminal_read_without_wait_completes_within_budget`
    (`crates/sandbox-instabox/tests/live_instabox/terminal_budget_tests.rs:23`)
    prints the time of each terminal call beside its budget. It does not
    time each exec. The regrade after the live run of 4 December 2026:
    - After the wait end, a read with a wait needs the start and the reply
      of its helper exec, and then its chunk downloads. A read without a
      wait also needs its machine read and its bootstrap exec before the
      cutoff.
    - Even at 5.44 seconds for each exec, the two execs of a read without a
      wait use 10.9 of the 13.9 seconds. So only requests about as slow as
      the slowest measured exec, or slower, can meet the cutoff.
    - So the likelihood stays Rare. On 5 December 2026, no live run had used
      the new budgets yet. Grade the likelihood again after such a run.
    - For that regrade, time the read without a wait of that live test from
      its start, which is also its wait end. Compare two times with the
      13.9-second window: the time to the reply of its helper exec, and the
      time to the reply of its last chunk download. Record the time of its
      staging cleanup apart from them.
    - Do not compare the whole read time that the test prints with the
      13.9 seconds. That time includes the staging cleanup. The cleanup runs
      after the last chunk download, and it can run past the cutoff for up to
      the 5-second `CLEANUP_TIMEOUT`, until the completion deadline.
    - Take the times from the stderr lines of the live command, with a
      timestamp on each line. For example, add `2>&1 | ts '%.s'` to the
      general live command in the Development section of
      `crates/sandbox-instabox/README.md`. `ts` comes from moreutils, and an
      equivalent tool also works. Each timestamp marks when the line reaches
      the tool, just after its request returns.
    - `LiveTransport` (`crates/sandbox-instabox/tests/live_instabox/transport.rs`)
      prints one line when each control request, exec, and chunk download
      returns, with no duration. The read prints these lines in order:
      `GET /v1/machines/{id}: HTTP 200` for its machine read, `exec: ok` for
      its bootstrap exec, `exec: ok` for its helper exec, `chunk download: ok`
      for each chunk, and `exec: ok` for its cleanup. Then `report_budget`
      prints `InstaBox read terminal without waiting: <seconds>s, adapter
      budget 20s`. The start of the read is the timestamp of that line less
      the printed time.
  - E2B already gives a bounded helper two deadlines in its transport.
    `run_helper_before` (`crates/sandbox-e2b/src/process/helper_run.rs:82-107`)
    derives the execution deadline from the completion deadline less the
    3-second `KILL_DEADLINE`, and passes both deadlines to `collect_before`
    (`crates/sandbox-e2b/src/process/connect_helpers.rs`). That function
    reads the event stream until the execution deadline. It uses the time
    until the completion deadline only to kill a process that has not ended.
    E2B sends no execution limit to its provider. So E2B is the precedent
    for two deadlines in one transport, but it does not read a reply after
    the execution deadline.
- **Problem:** The InstaBox exec transport stops waiting for a helper's reply
  at the execution cutoff, and the provider `timeoutSeconds` comes from the
  same value. So a helper that finishes near the cutoff loses its reply, and
  the call returns `BackendUnavailable` although up to 6 seconds of its
  completion budget remain. The test
  `terminal_output_accepts_a_reply_after_the_wait_only_before_the_cutoff`
  shows it, and the terminal contract keeps that gap for the completed
  result.
- **Impact if no action:** An output read whose helper finishes late in its
  window, for example on a slow machine, fails with `BackendUnavailable`
  although the output is ready. A read that the caller sends again meets the
  same window.
- **Root question:** How can the adapter enforce the execution cutoff of a
  helper and still receive its completed reply, inside the unchanged read
  budget?
- **Options:**
  - **A.** Give only the output read separate execution and reply limits.
    Effort: Medium.
    - The read path sends a provider limit that ends at the execution
      cutoff. It waits for the reply until a later reply limit, and it checks
      that reply itself. Account for the whole-second rounding of
      `timeoutSeconds` in this request.
    - The single `timeout` of `RuntimeRequest`, `Attempt::run_prepared`, and
      `Budget::classify` stay as they are for every other request.
    - Cost: the shared transport gets a second exec path, or an override of
      `timeoutSeconds`, for one caller. Each later helper that waits until
      its cutoff needs its own copy, and the copies can drift apart.
  - **B.** Give every bounded InstaBox helper request separate execution and
    reply limits in the shared transport. Effort: Medium.
    - Replace the single `timeout` of `RuntimeRequest`
      (`crates/sandbox-instabox/src/transport/runtime.rs:79-88`) with two
      fields: an execution limit and a reply limit. Compute the
      `timeoutSeconds` of `ExecBody` (`:90-98`) from the execution limit
      only. Keep the provider limit inside the 6-second termination reserve:
      today the rounding up can add up to 1 second.
    - Move these checks from the execution limit to the reply limit: the
      HTTPS request limit (`runtime_request` and `runtime_response` in
      `crates/sandbox-instabox/src/transport/runtime.rs`), the `bounded`
      cutoff (`crates/sandbox-instabox/src/terminal/attempt.rs`), and the
      deadline check of `Budget::classify`
      (`crates/sandbox-instabox/src/trusted_runtime/budget.rs`). The chunk
      downloads of an output read use the same cutoff today, so they move
      too.
    - Each caller sets both fields. A helper that stops well before its
      cutoff gets a reply limit equal to its execution limit, as today. The
      output read gets a later reply limit.
    - `Attempt::attach` is the one other helper that runs until its cutoff.
      When 540 seconds or less of its budget remain, its attach window
      equals its request timeout
      (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:136-148`). It
      is an SSE stream that reconnects, and that last window ends at the
      stream deadline, where the process reader stops anyway. So the effect
      is small, and attach can keep equal limits.
    - End the reply limit before the completion deadline, less the time that
      the chunk downloads and the cleanup of the attempt need. That cleanup
      takes at most the 5-second `CLEANUP_TIMEOUT`. A reply limit that leaves
      less time can cut the cleanup, and the guard then falls back to the
      abandon helper.
    - Test, on a paused clock, a reply that arrives inside the return
      window. Today the test
      `terminal_output_accepts_a_reply_after_the_wait_only_before_the_cutoff`
      expects `BackendUnavailable` for a reply 13,900 milliseconds after the
      wait end. Under B, that reply succeeds, and a reply after the reply
      limit fails.
    - E2B is the precedent. Its transport already keeps two deadlines for
      each bounded helper (`run_helper_before`), and B adds the reply limit
      to that shape.
    - B keeps the read budget and the provider's execution limit. Only the
      time that the adapter waits for a finished helper's reply grows,
      inside the return window of the same budget. An orchestrator call of
      4 December 2026 ruled for that reason that B does not raise an
      existing timeout.
    - Cost: the HTTPS request of an output read then lasts up to its reply
      limit, longer than today, inside the unchanged read budget. Every
      caller of `RuntimeRequest` changes.
  - **C.** Have InstaBox enforce an absolute execution deadline and a
    separate completion deadline. This needs provider support. Effort:
    Large.
  - **E.** Keep every limit, and end the wait inside the machine earlier,
    with an allowance for the start of the helper and for its reply.
    Effort: Small.
    - E suits a reader who wants no request limit to grow: each HTTPS
      request keeps its limit of today.
    - Cost: a read without new output then returns before the end of the
      requested wait. The allowance must cover the start and the reply of
      one exec. The live run of 4 December 2026 measured 1.84 to 5.44
      seconds for each exec, so a read can end several seconds early.
  - **F.** Run the waiting helper on the SSE exec route with status lines,
    so that the adapter's clock ends the wait. Effort: Large.
    - Cost: a new status line protocol in the shared `terminal-identity`
      action, and an SSE reader in the output read. InstaBox kills a command
      when its stream closes (`docs/instabox-runtime.md`, Processes And
      Files), so the adapter must not close the stream while the helper
      exports.
  - The letter D is not used here. It named the change that branch
    `calummoore/instabox-terminals-4o56` already made: one waiting helper
    with the read's own execution cutoff. The other options keep the letters
    of their source, so they are not in effort order.
- **Left out:**
  - A longer HTTPS timeout alone. `timeoutSeconds` comes from the same
    value, so the provider would let the helper run past the execution
    cutoff, into the termination reserve that the contract requires.
  - A still larger `READ_ALLOWANCE` or reserve. It fails the goal, because
    it lengthens the read budget again, and a reply after the cutoff is
    still lost.
    - The design call of 5 December 2026 already raised both InstaBox values
      to fit the measured exec latency, as **Background** says. Boat keeps
      the wait plus 5 seconds.
    - An earlier limit, the user's instruction of 4 December 2026 not to
      raise an existing timeout, applied to the InstaBox terminal branch
      `calummoore/instabox-terminals-4o56`. The InstaBox adapter plan then
      said that the live run of the InstaBox tests checks the budgets.
      Options B and E raise no existing timeout, so that instruction does
      not decide between them.
  - A smaller termination reserve. The contract reserves the full
    termination window before the completion deadline. The InstaBox reserve
    of 6 seconds holds one cleanup exec under its 5-second `CLEANUP_TIMEOUT`,
    reply included, and a 1-second margin. Boat and E2B use 3 seconds.
  - An outer poll of short execs. Each poll sends several requests to the
    shared exec pool, which the Terminals section of
    `docs/instabox-terminals-images-and-screens.md` rejects.
  - An idle `Ready` result after a missed reply. The read would report a
    state and a size that it did not observe. The Terminals section of
    `docs/instabox-terminals-images-and-screens.md` requires that the state,
    the size, and the bytes of one read come from one check of the terminal.
  - A clock offset from the bootstrap reply, which gives the helper an
    absolute end time. The latency of each reply is unknown and changes, so
    the offset cannot protect a later reply.
- **Wider fix:** B. The transport applies each limit to its own phase for
  every bounded helper, through the two new fields of `RuntimeRequest`: the
  execution limit and the reply limit.
- **Previous examples:**
  - Boat also stops the wait for a terminal helper reply at the execution
    cutoff: `timeout_at(cutoff, attempt.run(action))` in
    `TerminalAccess::helper`
    (`crates/sandbox-boat/src/runtime/configured/terminals.rs:84`).
  - E2B is not an earlier case. Its `run_helper_before` is the precedent
    for option B, as the Background says.
- **Related:**
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    weaker link, the same completion deadline. `AbandonAttempt::clean` of
    each terminal call runs `clean` until the earlier of the completion
    deadline and the 5-second `CLEANUP_TIMEOUT`, so the reply limit of B
    must leave the time that this cleanup needs. Neither item waits for the
    other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same transport
    rule. `bounded_cleanup` in
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs` uses
    `CLEANUP_TIMEOUT` as the provider timeout and as the local timeout, so a
    cleanup reply near that limit is lost too. That item gives
    reconciliation its own longer limit and keeps `CLEANUP_TIMEOUT` for
    `clean`. If B lands first, cleanup requests can use its separate limits.
    Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    a weaker link, the same kind of read window on Boat, which keeps its
    cutoff at the wait end plus 1.9 seconds. The Boat read cleans the
    identity attempt before its transcript export, and both share that
    cutoff. Boat also stops the wait for a helper reply at the execution
    cutoff (`terminals.rs:84`). Neither item waits for the other.
  - `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`: a
    weaker link, the same exec body, `ExecBody` in
    `crates/sandbox-instabox/src/transport/runtime.rs:90-98`. Its option B
    adds a provider flag to the exec body of read-only calls, and B here
    computes the `timeoutSeconds` of the same body from the new execution
    limit. The changes do not conflict.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    code. Both items change the shared runner `TerminalAccess::run_helper`.
    Option E there moves the mapping of a confirmed exec refusal into one
    function next to `Budget::classify`, and it keeps `Budget::classify` as
    it is. B here moves the deadline check of `Budget::classify` to the
    reply limit. B must keep the rule that a confirmed refusal keeps its
    cause after the deadline, because the mapping of E there depends on it.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-read-waits-on-missing-transcript.md`:
    a weaker link, the same read exec and the same wait. That item changes
    how each poll of the wait judges a missing transcript, inside the helper
    (`terminal_identity`). Option E here ends the same wait earlier, for
    example with a smaller budget from `Attempt::prepare_terminal_read`,
    which `terminal_arguments` turns into the cutoff of the wait. The
    changes do not conflict. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    InstaBox attempt functions. Its option B sends a budget with the
    InstaBox `release`, which runs through `Attempt::prepare_helper` and
    `Attempt::run_prepared`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:213-237`) that
    option B here changes. Its option D must stay inside the 5-second
    `CLEANUP_TIMEOUT` (`attempt.rs:37`). Whichever item lands second keeps
    the change of the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: the same
    request field. B here replaces the single `timeout` of `RuntimeRequest`
    with an execution limit and a reply limit. Option A there asserts the
    `timeout` of the attach request, and option B there checks the
    `timeoutSeconds` that comes from it. The item that lands second changes
    its test or its fields to match. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: the same
    function, `bounded_cleanup`, with its `CLEANUP_TIMEOUT` (`attempt.rs:37`
    and `:246-252`), which both **Location** lines cite, and the same class:
    a deadline that a reply wait crosses. There the result of a process call
    waits for its cleanup requests, so a resize with `deadline_at` can return
    after that deadline. Its option D sends the result before the cleanup.
    B here keeps the cleanup of a terminal read inside its completion
    deadline. The fixes are separate. Neither item waits for the other.
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: the
    source of the times of the next regrade. Its option A prints the time of
    each request on its live output line, so a reader no longer needs a
    timestamp tool to time the helper reply, the chunk downloads, and the
    cleanup. Neither item waits for the other.
  - `plans/follow-ups/instabox-large-terminal-read-misses-cutoff.md`: the
    same read window. A large range needs up to 64 chunk downloads before the
    execution cutoff. B here moves the chunk downloads to the later reply
    limit, which gives them more time, but still a fixed time. Its options
    size the window by the range or return a shorter range. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: a weaker link,
    the same window. A read without a wait on a suspended machine wakes the
    machine inside its bootstrap exec, so the wake also uses the
    13.9 seconds before the execution cutoff. Neither item waits for the
    other.
- **Recommendation:** B. It keeps the read budget and the provider's
  execution limit, and it lets the adapter take a finished helper's reply
  inside the return window.
- **Action:** fix after merge, apply B, because the failure needs a reply
  near the cutoff, and the wider fix reaches the shared exec transport.
