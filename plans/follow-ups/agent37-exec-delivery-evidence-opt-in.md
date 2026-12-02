# Agent37 exec delivery evidence is opt-in

- **Severity:** Low. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of finding 202, option C. The direct fix of that finding,
  commit `8afca9a`, gives delivery evidence to the terminal input action and
  the file write step only.
- **Location:** `crates/sandbox-agent37/src/transport/exec.rs:108-234`,
  `crates/sandbox-agent37/src/transport/exec.rs:268-274`,
  `crates/sandbox-agent37/src/transport/dispatch.rs`,
  `crates/sandbox-agent37/src/transport/exec_wire.rs:105-123`,
  `crates/sandbox-agent37/src/runtime/session.rs:65-153`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:77-91`,
  `crates/sandbox-agent37/src/runtime/terminal_action.rs:53-69`,
  `crates/sandbox-agent37/src/runtime/file.rs:130-150`,
  `crates/sandbox-agent37/src/backend/terminal_operations.rs:94-101`,
  `crates/sandbox-agent37/src/backend/screens.rs:102`,
  `crates/sandbox-agent37/src/backend/screens.rs:134-136`.
- **Reason:** The fix changes the exec transport API and every caller of
  it, and the cases that it closes today cost only a label or leftover
  staging.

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
  - `ExecClient::send` (`crates/sandbox-agent37/src/transport/exec.rs:154-234`)
    knows the delivery evidence of each exec. It keeps the evidence in a
    local flag, and it writes it only into an optional `ExecDispatch` record
    (`crates/sandbox-agent37/src/transport/dispatch.rs`).
  - Only `run_tracked` passes a record (`exec.rs:121-140`). `run` and
    `start` pass none (`exec.rs:108-119`, `:142-152`).
  - Three steps opt in: the resize release (`session.rs:110-128`, only for
    a resize), the terminal input action (`terminal_action.rs:53-69`), and
    the file write step (`crates/sandbox-agent37/src/runtime/file.rs:130-150`).
    Their callers map a proven non-delivery to its typed result. For
    example, terminal input keeps a first-send billing refusal, and returns
    `BackendUnavailable` after only never-started answers
    (`crates/sandbox-agent37/src/backend/terminal_operations.rs:94-101`).
    The resize uses the record also after its outer deadline, through
    `close_if_unsent` (`screens.rs:102`, `:134-136`).
  - Every other mutating exec returns only an error, and the error does not
    carry the evidence:
    - `send` returns a typed refusal, such as `402 instance_suspended`,
      also after an earlier send that may have run (`exec.rs:194-207`).
    - An answer that `exec_wire::classify` does not know gives
      `Unavailable`, also when the command may have run
      (`exec_wire.rs:121`). A resend window that ends after only
      never-started answers also gives `Unavailable` (`exec.rs:169-171`,
      `:178`, `:268-274`).
    - The call deadline gives `DeadlineExpired` whether or not an earlier
      send may have run (`exec.rs:46-59`, `:168`, `:177`).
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
      of an ordinary process, use `start` and `run` (`session.rs:65-89`,
      `:110-153`). The process reader then treats a refused launch like any
      transport failure (`crates/sandbox-agent37/src/process/reader.rs:195-205`,
      `:249-257`). So the reader cannot tell a launch that provably never
      ran from one that may have run. This item does not cover the billing
      reason of a process stream. `ProcessStreamOutcome` has no billing
      variant (`crates/sandbox-interface/src/process_stream.rs:88-108`), so
      a read-only exec returns `BackendUnavailable` also for a proven
      billing refusal of its launch.
  - `docs/agent37-adapter.md:487-489`, section "Processes And Files", says:
    "An exec answer `402 instance_suspended` returns a billing refusal. The
    write step of a file write and the input action of a terminal input
    return it only when no earlier send of that step may have run."
- **Problem:** Delivery evidence reaches a caller only when the caller opts
  in through `run_tracked`. Every other mutating exec, and each new one,
  cannot tell a proven non-delivery from a send that may have run.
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
      (`exec.rs:185-187`, `dispatch.rs`, `screens.rs:134-136`). Keep that
      fence, for example as an optional record for the release only.
    - Extend the rule of `docs/agent37-adapter.md:487-489` to each step
      that B migrates: a mutating exec returns a typed refusal only when no
      earlier send of it may have run. The doc has 890 lines, so this edit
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
- **Previous examples:** Finding 202 of review round 1 of 2 December 2026:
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
    loop, `ExecClient::send`. Its option D adds a read before each resend
    of a no-wake call. The changes do not conflict.
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: the same code
    (`reader.rs:249-257`, `terminal_access.rs:126-165`) and the same limit
    of the stream outcome type. Option C here would change the exhaustive
    match of `TerminalAccess::result` that the absence rule relies on.
    Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: B edits the doc that
    it splits. Do the split first, or in the same change.
- **Recommendation:** B. It makes the evidence part of every exec result,
  so no caller has to opt in.
- **Action:** fix after merge, apply B, because it extends to every
  mutating exec the delivery rule that the adapter contract already applies
  to two steps, and today's cases cost only a label or leftover staging.
