# Terminal budgets assume an awake InstaBox machine

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 2, finding 5. It
  holds the wider fix of that finding, which the review listed as its option
  D and which the branch split off. The branch applied option B of the
  finding, and option A here keeps that fix. The options here keep the
  letters that the fix round of that review gave them, so they are not in
  effort order.
- **Location:** `crates/sandbox-instabox/src/backend/access_gate.rs:11-16`
  (`RuntimeAccess`) and `:45-66` (`check_runtime`, which computes `wakes` at
  `:51-54`), `crates/sandbox-instabox/src/terminal/attempt.rs`
  (`COMMAND_BUDGET`, `TERMINATION_RESERVE`, `TerminalAccess`,
  `TerminalAccess::open`, and `execution_cutoff`),
  `crates/sandbox-instabox/src/terminal/record.rs` (`IDENTITY_READ_LIMIT`
  and `resolve`), `crates/sandbox-instabox/src/terminal/operations.rs`
  (`inspect`), `crates/sandbox-instabox/src/terminal/input.rs` (`write`),
  `crates/sandbox-instabox/src/terminal/output.rs` (`READ_ALLOWANCE` and
  `read`), `crates/sandbox-instabox/src/terminal/create.rs` (`create` and
  `recover`), `crates/sandbox-instabox/tests/live_instabox/terminal_tests.rs`
  (`suspend_resume`), and the budget sentence of the Terminals section of
  `docs/instabox-terminals-images-and-screens.md`.
- **Reason:** The recommended option changes budgets that a protocol doc
  states, and it needs the time of a wake on use from a paid live run, which
  no run has measured yet.

- **Terms:**
  - **Wake on use:** InstaBox resumes a machine that it suspended for
    idleness, or a one-shot machine that it suspended for low host memory,
    when a runtime call uses it. A manually suspended machine does not wake
    on use (`docs/instabox-runtime.md`, section Suspend And Resume).
  - **Access gate:** `open_runtime` and `check_runtime` in
    `crates/sandbox-instabox/src/backend/access_gate.rs`. The gate reads the
    exact machine before the first exec of a call. It admits a suspended
    machine only with wake evidence from the operation log of the machine.
  - **Bootstrap exec:** the first exec of each trusted attempt, from
    `Attempt::prepare` in
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`.
  - **Completion deadline and execution cutoff:** the completion deadline is
    the time by which a terminal call returns. The execution cutoff is
    6 seconds earlier (`TERMINATION_RESERVE`). A record read or an output
    read whose helper has not replied by the cutoff fails with
    `BackendUnavailable`.
  - **Record read:** one call of the `terminal-identity` helper that reads
    the terminal record (`record::read`). It needs a bootstrap exec and a
    helper exec.
- **Background:**
  - Each terminal call opens runtime access with `AccessPolicy::WakeOnUse`
    (`TerminalAccess::open`). `check_runtime` sets `wakes` when the policy
    allows a wake, the machine is `Suspended`, and the newest log entry shows
    a suspend that wakes on use (`access_gate.rs:51-54`). The gate then
    admits the call. `RuntimeAccess` keeps only the machine, the controller,
    and the lifetime (`:11-16`), so the call does not know that it wakes the
    machine.
  - So the first exec of the call, the bootstrap exec of its first attempt,
    wakes the machine inside its own request. Every later exec of the call
    runs on an awake machine.
  - A design call of 5 December 2026, on branch
    `calummoore/instabox-terminal-budgets-8jhk`, sized each terminal budget
    for an awake machine. Each budget assumes at least 6 seconds for a
    bootstrap exec and 3 seconds for any other exec, plus a margin. In the
    live run of 4 December 2026, each exec took 1.84 to 5.44 seconds.
  - The budgets of that call:
    - Create, recovery, input, and close have 45 seconds
      (`COMMAND_BUDGET`).
    - An inspection has 20 seconds (`IDENTITY_READ_LIMIT`). The record read
      before an input gets at most 20 seconds from its own start
      (`record::resolve`). The record reads after a launch share at most
      20 seconds after the launch (`create`).
    - An output read has the wait plus 19.9 seconds: `READ_ALLOWANCE`,
      20 seconds, less `HELPER_RETURN_RESERVE`, 100 milliseconds.
    - Restored cleanup has 300 seconds.
    - Each execution cutoff is 6 seconds before the completion deadline.
  - So an inspection and a read without a wait have about 14 seconds from
    their start to the cutoff, 13.9 for the read. In that time they need the
    gate read, a first exec that may wake the machine, and a helper exec of
    about 3 seconds. A read also needs its chunk downloads.
  - An input runs its gate read under its 45-second deadline. Its record
    read then gets about 14 seconds from its own start for a first exec that
    may wake the machine and a helper exec.
  - A read with a wait runs its first exec inside the wait, so it has the
    wait plus about 14 seconds. Close has 39 seconds to its cutoff.
  - Review finding 5 of 5 December 2026, Medium and Rare, found this limit
    on create and recovery. InstaBox create and recovery no longer ran the
    `terminal-init` helper, so their first record read was the first exec of
    the call, under the 20-second limit. Boat still runs `terminal-init`.
    The review estimated the longest wake that recovery survives: about 16
    to 19 seconds on the base branch, and about 11 to 12 seconds under the
    20-second limit.
  - The branch applied option B of that finding. The first record read of
    create and recovery now uses the 45-second deadline of its call. So
    recovery, and a create that finds its record, survive a wake of about
    37 seconds. The 20-second limit stays for inspection, the record read
    before an input, and the record reads after a launch. A round 2 test in
    `crates/sandbox-instabox/tests/instabox_control/terminal_budget_tests.rs`
    delays the bootstrap execs of a recovery and of a repeated create.
  - A new create also needs its launch and its record reads after a launch,
    before the same 39-second cutoff. At the exec times that the comment of
    `COMMAND_BUDGET` assumes, its execs use 30 of those 39 seconds. So a new
    create keeps a margin of only about 9 seconds for a slow wake.
  - Nobody has measured a wake on use. The ignored live test
    `live_instabox_terminals_keep_transcript_and_work_after_resume`
    (`crates/sandbox-instabox/tests/live_instabox/terminal_tests.rs:24`)
    suspends the machine with `pause_sandbox` and resumes it with
    `resume_sandbox` before it uses a terminal again (`suspend_resume`,
    `:43-102`). A manual suspend does not wake on use, so a measurement needs
    a machine that InstaBox suspended for idleness. The live tests give
    `IdleAutoPause` machines an idle timeout of 600 seconds.
  - No default test gives the first exec of an inspection, an input, or a
    read more than the assumed 6 seconds.
  - The Terminals section of `docs/instabox-terminals-images-and-screens.md`
    states the budgets: "Create, recovery, input, and close each have a
    45-second budget. An inspection has 20 seconds, an output read has the
    wait plus 20 seconds, and restored cleanup has 300 seconds."
  - `docs/sandbox-process-contract.md:62` says: "The absolute budget begins
    before sandbox connection." So a process call cannot start or extend its
    budget after a wake.
- **Problem:** Every terminal call can wake a suspended machine inside its
  first exec, but each budget assumes an awake machine. An inspection, the
  record read before an input, and a read without a wait keep only about
  14 seconds before the cutoff for that exec and their own work, and a new
  create keeps a margin of about 9 seconds. Nobody has measured how long a
  wake on use takes.
- **Impact if no action:** A wake that takes longer than about 11 seconds
  fails an inspection, an input, or a read without a wait with
  `BackendUnavailable`, although the machine wakes. A slower wake also fails
  a new create. The input is not delivered, and a failed create can be
  recovered, so each slow wake costs one failed call.
- **Root question:** How does a terminal call that wakes a suspended machine
  keep the time that its own work needs?
- **Options:**
  - **A.** Keep the fix of review finding 5: only the first record read of
    create and recovery absorbs a wake. Effort: Small.
    - Cost: an inspection, an input, a read without a wait, and a new create
      keep failing on a slow wake.
  - **B.** Carry the wake result of the gate into the call, and extend the
    call by a named wake allowance on a suspended machine. Effort: Medium.
    - Add a field for `wakes` to `RuntimeAccess` (`access_gate.rs:11-16`).
      Set it in `check_runtime` from the value at `:51-54`, and expose it
      through `TerminalAccess`.
    - When the field is true, move the completion deadline of the call later
      by a named constant, for example `WAKE_ALLOWANCE`. The execution cutoff
      moves with it. Size the constant from a measured wake time plus a
      margin.
    - Extend the 20-second cap of `record::resolve` by the same allowance.
      The record read of an inspection or an input wakes the machine, and it
      runs under that cap, which starts after the gate read.
    - Update the budget sentence of the Terminals section of
      `docs/instabox-terminals-images-and-screens.md`, because a call on a
      suspended machine then has more time.
    - Cost: it changes budgets that the doc states. It needs a measured
      wake time from a paid live run on a machine that InstaBox suspended
      for idleness. A suspend between the gate read and the first exec gets
      no allowance.
  - **C.** Run one empty wake exec under its own bound before the budget of
    the call starts, when the gate admits a suspended machine. Effort:
    Medium.
    - The budget of the call then starts on an awake machine, so every
      budget keeps its present sizing.
    - Other `WakeOnUse` paths with a budget that the adapter sets can reuse
      it: file calls (`crates/sandbox-instabox/src/files/attempt.rs`),
      screens (`crates/sandbox-instabox/src/backend/screens.rs`), port
      ingress (`crates/sandbox-instabox/src/backend/ingress/mod.rs`), and the
      image scrub (`crates/sandbox-instabox/src/backend/image_scrub.rs`).
      Process calls cannot, because their absolute budget begins before the
      sandbox connection.
    - Cost: one more exec, and one more slot of the shared exec pool, for
      each wake. The bound of the wake exec also needs a measured wake time.
  - **D.** Raise `IDENTITY_READ_LIMIT` for every record read. Effort: Small.
    - Cost: every stalled record read then fails later, also on an awake
      machine. It does not help a read without a wait, whose budget comes
      from `READ_ALLOWANCE`, or a new create.
- **Left out:**
  - Raise `READ_ALLOWANCE` and `COMMAND_BUDGET` for every call. Like D, it
    makes every stalled call fail later. B gives the extra time only to a
    call on a suspended machine.
  - Send `resume` or `wake` before the first exec. The section Suspend And
    Resume of `docs/instabox-runtime.md` says that the adapter never sends
    `wake` or `resume` by itself.
  - Refuse a terminal call on a suspended machine. It breaks the rule of the
    same section that a runtime call wakes a machine that InstaBox suspended
    for idleness.
- **Wider fix:** B. It puts the wake result into `RuntimeAccess`, which every
  runtime call gets from the gate. So each `WakeOnUse` path with a budget
  that the adapter sets can give a wake the same named allowance. A process
  call cannot extend its budget, because its absolute budget begins before
  the sandbox connection.
- **Previous examples:**
  - Review finding 5 of branch `calummoore/instabox-terminal-budgets-8jhk`,
    5 December 2026: the first record read of create and recovery had only
    the 20-second limit. That branch fixed it with option B of the finding.
- **Related:**
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: the
    source of the measurement. Its option A prints the time of each request,
    so a live run can show the time of a first exec that wakes a machine.
    B and C here still need a live test that uses a terminal on a machine
    that InstaBox suspended for idleness. Neither item waits for the other.
  - `plans/follow-ups/instabox-large-terminal-read-misses-cutoff.md`: the
    same read window. Its option A also moves the completion deadline of a
    read later, by the size of the range. If both land, the two extensions
    add up for a large read on a suspended machine. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: a
    weaker link, the same window. A read without a wait fits its gate read,
    its first exec, its helper exec, and its chunk downloads into the
    13.9 seconds before its cutoff, and a wake uses the same seconds. Option
    B there changes how the adapter waits for the reply inside the same
    budget. Neither item waits for the other.
  - `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`: a
    weaker link, the same time on a suspended machine. On a suspended
    machine, the gate also reads the operation log before the first exec
    (`wake::read`, `crates/sandbox-instabox/src/backend/wake.rs:27-71`),
    under the deadline of the call. The allowance of B must cover that read
    too. Neither item waits for the other.
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: a
    weaker link, the same value. B here reads the `wakes` value of
    `check_runtime`, which comes from `wake::read`. That item changes what
    the gate does when the log is unreadable. Whichever change lands second
    keeps the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md`: a
    weaker link, the same rule. It changes `wakes` in
    `crates/sandbox-instabox/src/backend/wake.rs`, which decides which
    suspended machines the gate admits, and so which calls get the allowance
    of B. Neither item waits for the other.
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: a weaker
    link, the same access policy. File reads are another `WakeOnUse` path
    (`crates/sandbox-instabox/src/files/attempt.rs:24`), and that item asks
    whether a file read may wake a machine at all. If file reads keep
    waking, C here can serve them too. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: a weaker
    link, the same rule for process calls. That item tests that the absolute
    budget of a process call begins before the sandbox connection, which
    keeps process calls out of C here. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: a weaker
    link. It removes the `terminal-init` call that Boat still runs before its
    first identity read. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: the same
    code, `RuntimeAccess`, `check_runtime`, and the terminal `COMMAND_BUDGET`.
    Its option B caps that budget at the one-shot deletion deadline. Whichever
    change lands second keeps the other. Neither item waits for the other.
- **Recommendation:** B, after a live measurement of a wake on use. It gives
  the extra time only to a call that wakes a machine, so a stalled call on
  an awake machine still fails at its present budget.
- **Action:** ask the user, because B changes the budgets that the
  Terminals section of `docs/instabox-terminals-images-and-screens.md`
  states, and no recorded user decision covers that change. B also needs
  the time of a wake on use from a paid live run.
