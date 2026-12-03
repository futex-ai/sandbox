# Agent37 no-wake resends skip the state read

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, found the deleting-sandbox
  case in the shared exec transport, which it could not change. Review
  round 1 of the same day added option D of finding 104, one state map for
  the access read, the wake check, and each resend, as the wider fix. On
  2026-12-03, review round 2 (findings 402 and 403, commit `a52a943`) built
  that state map for each read after a wake refusal. This item now keeps
  only the resends before the first wake refusal of a call.
- **Location:** `crates/sandbox-agent37/src/transport/exec.rs:111-203`,
  `crates/sandbox-agent37/src/transport/exec_target.rs:71-109`,
  `crates/sandbox-agent37/src/transport/exec_wire.rs:105-123`,
  `crates/sandbox-agent37/src/backend/mapping.rs:55-95`,
  `docs/agent37-adapter.md:467-493`, `docs/agent37-adapter.md:530-542`.
- **Reason:** The case needs a sleep that starts between two sends of one
  exec, and the adapter contract already accepts the same race for each
  first send of an exec.

- **Terms:**
  - **No-wake call:** a call that must not wake the instance: a read-only
    exec, image preparation, a screen resize with a caller deadline, and
    every call on a one-shot sandbox.
  - **Resend:** a second send of the same named exec, with the same body,
    within five minutes of the first send. The adapter resends after a lost
    answer, after `504 try_again`, and after `503 try_again`.
  - **Wake refusal:** an exec answer that shows that the instance is not
    running: `503 wake_failed`, `503 wake_timeout`, or
    `400 invalid_request`.
- **Background:**
  - Agent37 exec wakes a sleeping instance, and Agent37 has no exec that
    refuses a sleeping instance. A control read, such as
    `GET /v1/instances/{id}`, does not wake the instance.
  - `docs/agent37-adapter.md`, section "Pause, Resume, And Wakes", says
    that a sleep can start after the first read of a call and before any
    exec of the call, and that this exec then wakes the instance. The
    contract accepts that race. After a wake refusal, a no-wake call sends
    that exec no more, reads the instance once, and returns the mapped
    state. Each later exec of the call, cleanup included, goes out only
    after a new read shows `running`.
  - Since commit `a52a943` of 3 December 2026, `ExecTarget::confirm_running`
    records the refusal and reads the instance with `RuntimeStateCheck`,
    the state map of the access read, with the lifetime, the one-shot
    deadline, and settings drift (`exec_target.rs:93-109`,
    `crates/sandbox-agent37/src/backend/mapping.rs:68-95`). `ExecClient::send`
    checks `wake_refused` before each send of the call
    (`exec.rs:137-141`). The wake check of a call that may wake uses the
    same map (`exec.rs:205-227`). A `deleting` instance returns
    `SandboxStateConflict { state: Destroying }`, and a `deleted` instance
    returns `NotFound` (`mapping.rs:55-65`).
  - Before the first wake refusal of a call, `send` resends the same exec
    after a lost answer or `504 try_again` (`Retry::Ambiguous`), and after
    `503 try_again` (`Retry::NotStarted`), with no control read
    (`exec.rs:124-202`, `exec_wire.rs:105-123`). For a no-wake call, a
    resend can reach a sleeping instance. When the first send did not run,
    the resend runs as a new command, and it wakes an instance that started
    to sleep after the first send.
- **Problem:** Before its first wake refusal, a no-wake call resends an
  exec without a state read: the loop of `exec.rs:124-202` sends again after
  `Retry::Ambiguous` or `Retry::NotStarted`, and the read at
  `exec.rs:137-141` runs only after a refusal. So a resend can wake an
  instance that started to sleep after the first send.
- **Impact if no action:** A read-only call, an image step, a resize with a
  caller deadline, or a call on a one-shot sandbox can wake a sleeping
  instance. Compute billing then starts again, and a wake that boots fresh
  loses the processes and the memory of the instance.
- **Root question:** How does each resend of a no-wake call keep the rule
  that the call must not wake the instance?
- **Options:**
  - **A.** Before each resend of a no-wake call, read the instance, and
    resend only on `running`. Return the mapped state otherwise, and keep
    `ExecAmbiguous` after an uncertain send. Add one sentence to the wake
    rule of the doc. Effort: Small.
    - Cost: `confirm_running` sets the refusal flag before it reads
      (`exec_target.rs:99`). So if A reuses it, each later send of the call
      also needs a read (`exec.rs:137-141`), not only each resend. A read
      that does not set the flag keeps the cost at one read for each
      resend.
  - **B.** Change nothing, and let the doc name the resend in the accepted
    race. Effort: Small. A resend after a sign of trouble then wakes the
    instance as a first send can.
  - **C.** Read the instance before every exec of a no-wake call, not only
    before a resend. Effort: Small. It doubles the requests of each no-wake
    call, and the race between the read and the send stays.
- **Left out:** An atomic running-only exec: the Agent37 exec API has none.
- **Wider fix:** None. Since commit `a52a943`, one target check decides
  every exec after a wake refusal, and A applies the same check to the
  resends before it.
- **Previous examples:** Review round 1 of 2 December 2026 found that the
  exec client retried wake errors for no-wake calls, fixed in commit
  `8afca9a`. Review round 2 of 3 December 2026 found that a cleanup exec
  after a wake refusal could wake the instance, and that the refusal
  reported a guessed state, both fixed in commit `a52a943`.
- **Related:**
  - `plans/follow-ups/agent37-adapter-doc-split.md`: A and B edit the doc
    that it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: the same
    send loop, `ExecClient::send`. Its option B returns delivery evidence
    with every exec result. The changes do not conflict, and A here keeps
    `ExecAmbiguous` after an uncertain send in either form.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: its
    option B moves cleanup execs into a worker, and those execs go through
    the same send loop and target check. A read before a resend here also
    applies to a resent cleanup exec. Neither item waits for the other.
- **Recommendation:** A. It applies the existing target check to the one
  send path that still skips it, for one control read per resend.
- **Action:** fix after merge, apply A, because the case needs a sleep
  between two sends of one exec, and the contract accepts the same race
  for each first send.
