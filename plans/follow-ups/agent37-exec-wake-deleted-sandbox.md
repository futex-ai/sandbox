# Agent37 no-wake calls can still wake the instance

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, found the deleting-sandbox
  case in the shared exec transport, which it could not change. Review
  round 1 of the same day added option D of finding 104, one state map for
  the access read, the wake check, and each resend, as the wider fix. On
  2026-12-03, review round 2 (findings 402 and 403, commit `a52a943`) built
  that state map for each read after a wake refusal. The item then kept
  only the resends before the first wake refusal of a call. On 2026-12-05,
  review round 1 of the branch `calummoore/instabox-sandbox-provider-egfl`
  listed the same resend gap outside its scope
  (`crates/sandbox-agent37/src/transport/exec.rs:137`). Its finding 49, a
  first exec or an issued link that wakes a one-shot sandbox with a fresh
  boot, was also moved outside the scope and joined this item. The options
  A, B, and C of finding 49 are the options D, E, and F here. The grades
  rose from Low and Small to the grades of finding 49.
- **Location:** `docs/sandbox-contract.md:133-145`,
  `docs/agent37-adapter.md:404-410`, `docs/agent37-adapter.md:445-446`,
  `docs/agent37-adapter.md:450-493`, `docs/agent37-adapter.md:530-542`,
  `docs/agent37-adapter.md:858-859`,
  `crates/sandbox-agent37/src/backend/access.rs:80-108`,
  `crates/sandbox-agent37/src/transport/exec.rs:111-203`,
  `crates/sandbox-agent37/src/transport/exec_target.rs:71-109`,
  `crates/sandbox-agent37/src/transport/exec_wire.rs:105-123`,
  `crates/sandbox-agent37/src/backend/mapping.rs:55-95`,
  `crates/sandbox-agent37/src/backend/ingress.rs:63-68`.
- **Reason:** The recommended option removes Agent37 one-shot runtime and
  ingress functionality that is on `main`, and the Agent37 code is outside
  the scope of the branch that found the one-shot case.

- **Terms:**
  - **No-wake call:** a call that must not wake the instance: a read-only
    exec, image preparation, a screen resize with a caller deadline, and
    every call on a one-shot sandbox.
  - **One-shot sandbox:** a sandbox with a fixed lifetime. It runs until a
    caller destroys it or its original deadline ends it.
  - **Resend:** a second send of the same named exec, with the same body,
    within five minutes of the first send. The adapter resends after a lost
    answer, after `504 try_again`, and after `503 try_again`.
  - **Wake refusal:** an exec answer that shows that the instance is not
    running: `503 wake_failed`, `503 wake_timeout`, or
    `400 invalid_request`.
  - **Embed link:** the signed URL that Agent37 port ingress returns. A
    request to it reaches the instance.
- **Background:**
  - Agent37 exec wakes a sleeping instance, and Agent37 has no exec that
    refuses a sleeping instance. A request to an instance URL or an opened
    embed link also wakes it (`docs/agent37-adapter.md:450-451`). A control
    read, such as `GET /v1/instances/{id}`, does not wake the instance.
  - A wake that rebuilds the instance boots it fresh, with its files but
    without its processes (`docs/agent37-adapter.md:445-446`).
  - The shared contract (`docs/sandbox-contract.md:133-145`) says: "A
    stopped one-shot sandbox must not resume." A provider can wake a
    suspended one-shot sandbox on the next use "only when its processes and
    its original deadline stay". The InstaBox branch added the second rule.
    The first rule was already on `main`, so the Agent37 behaviour below
    broke it before that branch.
  - A one-shot create sends `auto_sleep: true` with an idle timeout of at
    least the lifetime, so the instance cannot sleep for idleness before
    its deadline. It can still sleep for another reason. Examples are a
    force-sleep for a negative workspace balance followed by a top-up, and
    a sleep by another client of the workspace.
  - Before its deadline, a one-shot sandbox that Agent37 reports as
    `sleeping`, `waking`, `stopping`, or `stopped` is `Failed`. The adapter
    sends no sleep or start to it (`docs/agent37-adapter.md:404-410`).
  - Each call reads the instance once before its first exec or link
    request, in `read_runtime`
    (`crates/sandbox-agent37/src/backend/access.rs:80-108`). This item
    calls that read the access read. It refuses a sleeping one-shot
    instance before any exec, because `allow_wake` is false for a one-shot
    sandbox (`access.rs:98`).
  - `docs/agent37-adapter.md`, section "Pause, Resume, And Wakes", says
    that a sleep can start after the first read of a call and before any
    exec of the call, and that this exec then wakes the instance. The doc
    accepts that race. After a wake refusal, a no-wake call sends that exec
    no more, reads the instance once, and returns the mapped state. Each
    later exec of the call, cleanup included, goes out only after a new
    read shows `running`.
  - The exec loop accepts an HTTP `200` at once (`exec.rs:151-155`). Nothing
    shows that the processes of the instance survived.
  - Port ingress mints an embed link after the access read
    (`crates/sandbox-agent37/src/backend/ingress.rs:63-68`). The doc says
    "One-shot ingress works, because a link changes neither the instance
    nor its deadline" (`docs/agent37-adapter.md:858-859`). A request to the
    link after a later sleep wakes the instance.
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
  - Each trusted bootstrap runs through root exec. On a one-shot sandbox,
    it starts the root watchdog that ends every workload process at the
    deadline (`docs/agent37-adapter.md:380-382`).
- **Problem:**
  - A one-shot sandbox can go to sleep after the access read. The first
    exec of the call then wakes it, a fresh boot can lose its processes,
    and the adapter reports the `200` as success. An embed link issued
    earlier can wake it in the same way.
  - Before its first wake refusal, a no-wake call also resends an exec
    without a state read: the loop of `exec.rs:124-202` sends again after
    `Retry::Ambiguous` or `Retry::NotStarted`, and the read at
    `exec.rs:137-141` runs only after a refusal.
- **Impact if no action:** A call can look successful after the sandbox lost
  its running work, and a one-shot workload that cannot restart must start
  over. A read-only call, an image step, or a resize with a caller deadline
  can also wake a sleeping instance, so compute billing starts again.
- **Root question:** How do Agent37 no-wake calls, and every access to a
  one-shot sandbox, avoid a wake that can rebuild the instance without its
  processes?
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
    - A does not cover the first exec of a call or an embed link.
  - **B.** Change nothing, and let the doc name the resend in the accepted
    race. Effort: Small. A resend after a sign of trouble then wakes the
    instance as a first send can. For a one-shot sandbox, B still breaks
    the shared contract unless option E is also chosen.
  - **C.** Read the instance before every exec of a no-wake call, not only
    before a resend. Effort: Small. It doubles the requests of each no-wake
    call, and the race between the read and the send stays.
  - **D.** Refuse the exec and ingress paths of a one-shot sandbox that can
    wake it. Keep the inspection, snapshot capture, and destruction paths,
    which do not wake it. Effort: Medium.
    - Cost: it suspends the normal runtime use of Agent37 one-shot
      sandboxes, which is on `main`: processes, files, terminals, screens,
      and port ingress.
    - D must also say how the deadline watchdog starts, because each
      trusted bootstrap that starts it runs through exec.
  - **E.** Keep the current Agent37 access, and add an explicit Agent37
    exception to the shared contract. Callers then accept that one-shot
    access can lose processes. Effort: Medium.
  - **F.** Use a provider-enforced exec and ingress that run only on a
    running instance, or a provider wake that keeps the processes and the
    deadline. Require that guarantee at the request boundary before the
    adapter enables one-shot access. Effort: Large. It needs Agent37
    support.
- **Left out:**
  - An atomic running-only exec within today's API: the Agent37 exec API
    has none. F asks the provider for it.
  - One more status read before the first exec. It still leaves a gap
    between the read and the exec, as C shows.
  - A check after the exec that the processes survived. It cannot prevent
    the wake or restore the lost processes.
- **Wider fix:** F. The provider enforces the rule at the point where a
  request can wake the instance. Since commit `a52a943`, one target check
  already decides every exec after a wake refusal, and A applies the same
  check to the resends before it.
- **Previous examples:** Review round 1 of 2 December 2026 found that the
  exec client retried wake errors for no-wake calls, fixed in commit
  `8afca9a`. Review round 2 of 3 December 2026 found that a cleanup exec
  after a wake refusal could wake the instance, and that the refusal
  reported a guessed state, both fixed in commit `a52a943`. Both commits are
  on the branch `calummoore/agent37-sandbox-provider-jnf8`. `main` holds
  them in the squash commit `8b80191` (#31).
- **Related:**
  - `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`:
    the same cause. The Agent37 adapter predates two contract rules of the
    InstaBox branch: the one-shot wake rule here and the snapshot operation
    proof there. The fixes do not depend on each other. If the user defers
    one of them with a documented deviation, the same choice should apply
    to the other.
  - `plans/follow-ups/agent37-one-shot-deadline-contract.md`: a weaker link,
    the same shared contract section on one-shot lifetimes, which Agent37
    already departs from. If the user chooses E here, write the exception in
    the same contract change. Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: A, B, D, and E edit the
    doc that it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: the same
    send loop, `ExecClient::send`. Its option B returns delivery evidence
    with every exec result. The changes do not conflict, and A here keeps
    `ExecAmbiguous` after an uncertain send in either form.
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: the same
    state map after a wake refusal, which maps a `deleted` instance to
    `NotFound` and a `deleting` instance to `Destroying`. Both items come
    from the deleting-sandbox case of the Agent37 terminal lane. If that
    item changes the result for a missing sandbox, the mapped state that
    option A here returns changes with it. Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-slot-limits-reset.md`: a weaker link,
    the same `ExecTarget` (`exec_target.rs:118-127` there). The changes do
    not conflict. Neither item waits for the other.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: its
    option B moves cleanup execs into a worker, and those execs go through
    the same send loop and target check. A read before a resend here also
    applies to a resent cleanup exec. Neither item waits for the other.
- **Recommendation:** D for one-shot sandboxes, with A for the resends of
  the other no-wake calls. D honours the shared contract with the provider
  behaviour of today, and A closes the one resend path that skips the
  target check. F best protects the codebase and keeps one-shot runtime
  access usable.
- **Action:** ask the user, because D removes Agent37 one-shot runtime and
  ingress functionality that is already on `main`.
