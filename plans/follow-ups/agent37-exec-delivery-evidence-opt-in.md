# Agent37 exec delivery evidence is opt-in

- **Severity:** Low. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Code structure.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of finding 202, option C. The direct fix of that finding,
  commit `8afca9a`, gives delivery evidence to the terminal input action and
  the file write step only.
- **Location:** `crates/sandbox-agent37/src/transport/exec.rs:64-203`,
  `crates/sandbox-agent37/src/transport/exec.rs:230-240`,
  `crates/sandbox-agent37/src/transport/dispatch.rs`,
  `crates/sandbox-agent37/src/transport/exec_wire.rs:105-123`,
  `crates/sandbox-agent37/src/runtime/session.rs:63-163`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:76-91`,
  `crates/sandbox-agent37/src/runtime/terminal_action.rs:53-69`,
  `crates/sandbox-agent37/src/runtime/file.rs:131-151`,
  `crates/sandbox-agent37/src/backend/terminal_operations.rs:94-101`,
  `crates/sandbox-agent37/src/backend/screens.rs:99`,
  `crates/sandbox-agent37/src/backend/screens.rs:131-133`.
- **Reason:** The wider fix changes a rule of the adapter contract for more
  exec steps, and it changes the exec transport API and every caller of
  it.

- **Terms:**
  - **Exec:** one Agent37 request that runs one command in a sandbox. The
    adapter resends an exec with the same name after a lost answer.
  - **Delivery evidence:** what the adapter knows about the sends of one
    exec: no send left the adapter, every answer proved that the command
    did not start, or a send may have run.
  - **Proven non-delivery:** delivery evidence that no send of an exec ran.
    Examples are a first-send `402 instance_suspended` and a resend window
    that ended after only `503 try_again` answers.
  - **Resend window:** the 299 seconds after the first send of an exec in
    which the adapter may send it again (`RESEND_WINDOW`,
    `crates/sandbox-agent37/src/transport/exec.rs:27`). It ends before the
    five minutes in which Agent37 keeps the result of a named exec.
  - **Mutating exec:** an exec whose command changes the sandbox, such as a
    process launch, a release, a terminal launch, a terminal input, or a
    file write.
- **Background:**
  - `ExecClient::send` (`crates/sandbox-agent37/src/transport/exec.rs:111-203`)
    knows the delivery evidence of each exec. It keeps the evidence in a
    local flag, and it writes it only into an optional `ExecDispatch` record
    (`crates/sandbox-agent37/src/transport/dispatch.rs`).
  - `run_tracked` passes a record (`exec.rs:77-96`), and `start` passes the
    record that its caller gives (`exec.rs:98-109`). `run` passes none
    (`exec.rs:64-75`).
  - Three steps opt in and map a proven non-delivery to its typed result:
    the resize release (`session.rs:119-137`, only for a resize), the
    terminal input action (`terminal_action.rs:53-69`), and the file write
    step (`crates/sandbox-agent37/src/runtime/file.rs:131-151`). For
    example, terminal input keeps a first-send billing refusal, and returns
    `BackendUnavailable` after only never-started answers
    (`crates/sandbox-agent37/src/backend/terminal_operations.rs:94-101`).
    The resize uses the record also after its outer deadline, through
    `close_if_unsent` (`screens.rs:99`, `:131-133`).
  - Since commit `a52a943` of 3 December 2026, the process launch also
    passes a record (`session.rs:67-93`). The reader uses it only after a
    wake refusal blocks the cleanup: a launch that may have been sent then
    keeps its supervisor slot until the process deadline plus 3 seconds
    (`session.rs:95-98`). The launch error itself still carries no
    evidence.
  - Every other mutating exec returns only an error, and the error does not
    carry the evidence:
    - `send` returns a typed refusal, such as `402 instance_suspended`,
      also after an earlier send that may have run (`exec.rs:154-169`).
    - An answer that `exec_wire::classify` does not know gives
      `Unavailable`, also when the command may have run
      (`exec_wire.rs:121`). A resend window that ends after only
      never-started answers also gives `Unavailable` (`exec.rs:126-128`,
      `:135`, `:230-240`).
    - The call deadline gives `DeadlineExpired` whether or not an earlier
      send may have run
      (`crates/sandbox-agent37/src/transport/exec_target.rs:58-69`,
      `exec.rs:125`, `:134`).
  - Cases that this costs today:
    - The terminal launch keeps its launch bundle in private staging after
      every start error, a proven non-delivery included, until the instance
      is deleted (`crates/sandbox-agent37/src/runtime/terminal.rs:86-90`).
      The bundle holds the working directory and the terminal identity.
    - A terminal launch that gets `402` after a lost answer returns the
      billing refusal (`crates/sandbox-agent37/src/backend/terminals.rs:132`),
      although the first send may have started a supervisor. A later create
      of the same operation finds that terminal.
    - The process launch, and the release, acknowledgment, and termination
      of an ordinary process, use `start` and `run` (`session.rs:67-93`,
      `:119-163`). The process reader then treats a refused launch like any
      transport failure (`crates/sandbox-agent37/src/process/reader.rs:196-206`,
      `:250-255`). So the reader cannot tell a launch that provably never
      ran from one that may have run. This item does not cover the billing
      reason of a process stream. `ProcessStreamOutcome` has no billing
      variant (`crates/sandbox-interface/src/process_stream.rs:88-108`), so
      a read-only exec returns `BackendUnavailable` also for a proven
      billing refusal of its launch.
  - `docs/agent37-adapter.md:547-549`, section "Processes And Files", says:
    "An exec answer `402 instance_suspended` returns a billing refusal. The
    write step of a file write and the input action of a terminal input
    return it only when no earlier send of that step may have run."
- **Problem:** Delivery evidence reaches a caller only when the caller
  passes a record, through `run_tracked` (`exec.rs:77-96`) or the record
  argument of `start` (`exec.rs:98-109`). `run` takes none
  (`exec.rs:64-75`), and the terminal launch passes `None` to `start`
  (`crates/sandbox-agent37/src/runtime/terminal.rs:90`). So every other
  mutating exec, and each new one, cannot tell a proven non-delivery from a
  send that may have run.
- **Impact if no action:** A caller can keep staging that it could remove,
  or report a typed refusal for an exec that may have run. Each new
  mutating exec repeats the gap unless its author knows to opt in.
- **Root question:** How does each caller of a mutating exec learn whether
  any send of that exec may have run?
- **Options:**
  - **A.** Opt in the remaining non-idempotent mutating execs one by one:
    the process launch, the ordinary release, and the terminal launch.
    Effort: Medium. A new mutating exec still gets no evidence unless its
    author opts in.
  - **B.** Return the evidence with every exec result. `run` and `start`
    return the result together with a delivery value: not sent, refused
    before start, or possibly run. Remove `run_tracked` and the optional
    `ExecDispatch` argument of `send`, and migrate every caller to map the
    value. A read-only exec, such as a poll or a download, can ignore it.
    Effort: Large.
    - The resize release needs more than a value. `send` calls
      `ExecDispatch::begin` before each send and refuses to send after the
      resize closed the record with `close_if_unsent` at its outer deadline
      (`exec.rs:147-149`, `dispatch.rs`, `screens.rs:131-133`). Keep that
      fence, for example as an optional record for the release only.
    - Extend the rule of `docs/agent37-adapter.md:547-549` to each step
      that B migrates: a mutating exec returns a typed refusal only when no
      earlier send of it may have run. The doc has 964 lines, so this edit
      comes with its split, unless
      `plans/follow-ups/agent37-adapter-doc-split.md` lands first.
  - **C.** Put the evidence into the transport error. Each error of `send`
    gets a delivery class, proven not run or may have run, so that a caller
    that matches only on the error sees the class. Effort: Large. Every
    exhaustive match on the adapter error changes, for example
    `TerminalAccess::result`
    (`crates/sandbox-agent37/src/backend/terminal_access.rs:126-165`), and
    a success still has no class.
- **Left out:**
  - A transport rule that turns every failure after an uncertain send into
    `ExecAmbiguous`. An unknown first answer still gives `Unavailable` and
    the call deadline still gives `DeadlineExpired`, whether or not a send
    may have run, so callers still need the evidence. The rule also changes
    the error of every caller without the typed evidence of B.
  - A billing outcome for process streams. It changes the shared type
    `ProcessStreamOutcome` of every adapter, as option C of
    `plans/follow-ups/contract-sandbox-absence-not-found.md` does for a
    missing sandbox, and it needs a shared contract decision.
- **Wider fix:** B. Every mutating exec then carries its evidence, so a new
  caller cannot forget it.
- **Previous examples:** Review round 1 of 2 December 2026 found that
  terminal input reported a proven billing refusal as `DeliveryUnknown`,
  and the file write step sent a proven refusal to reconciliation. Commit
  `8afca9a` opted both steps in. The record started as the resize release
  record, which that commit renamed to `ExecDispatch`.
- **Related:**
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: both
    change the cleanup choices of `Reader::run`. Evidence for the release
    here decides whether its cleanup worker abandons or delegates. Neither
    item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: its Agent37
    facts include the terminal launch bundle that stays after a start
    error. Evidence from B lets the launch remove a bundle that no send
    delivered. Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`: the same send
    loop, `ExecClient::send`. Its option A adds a read before each resend
    of a no-wake call. The changes do not conflict.
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: the same code
    (`reader.rs:250-255`, `terminal_access.rs:126-166`) and the same limit
    of the stream outcome type. Option C here would change the exhaustive
    match of `TerminalAccess::result` that the absence rule relies on.
    Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: B edits the doc that
    it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-slot-limits-reset.md`: the launch record
    (`session.rs:91-98`) decides there whether a supervisor may have
    started, and option B here returns that evidence with every exec
    result. Neither item waits for the other.
- **Recommendation:** B. It makes the evidence part of every exec result,
  so no caller has to opt in.
- **Action:** ask the user, because B extends the rule of
  `docs/agent37-adapter.md:547-549`, a typed refusal only when no earlier
  send may have run, to the launch and release steps, and no user decision
  covers that change of the contract.
