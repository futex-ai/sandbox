# InstaBox wake-evidence reads lack call budgets

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-03, from two branches. The branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 1:
  the wider fix and two throughput options that the check of finding 51
  split off. The branch `calummoore/instabox-runtime-base-ip5a`, review
  round 1, finding 8, and review round 2, finding 70, a repeat of finding
  8, as the item `instabox-inventory-wake-reads-unbounded.md`. The check of
  finding 8 gave option F and the evidence cache of option D. On
  4 December 2026 the merge of the two branches merged the two items into
  this one.
- **Location:** `crates/sandbox-instabox/src/backend/wake.rs:27-71`
  (`read`), `crates/sandbox-instabox/src/backend/lifecycle.rs:24`
  (`MANAGED_INVENTORY_BUDGET`), `:56-81` (`recover_sandbox_create`),
  `:83-106` (`list_managed_sandboxes`), `:108-113` (`inspect_sandbox`),
  `:126-133` (`machine_state`), and `:154-161` (`list_by_label`),
  `crates/sandbox-instabox/src/control/inventory.rs:19` and `:29-37`
  (`LIST_BUDGET` and `list`), `crates/sandbox-instabox/src/control/api.rs:25`
  (`InstaboxControlApi::list_machines`),
  `crates/sandbox-instabox/src/control/machine.rs:13-43` (`Machine`),
  `crates/sandbox-instabox/src/transport/settings.rs:9` and `:32-33` (the
  limits of one request),
  `crates/sandbox-instabox/src/backend/_tests_/inventory_budget_tests.rs`,
  and `crates/sandbox-instabox/tests/instabox_control/inventory_tests.rs`.
- **Reason:** Its work waits for the answer of the open decision item
  `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`, which
  decides what a failed or stopped log read gives.

- **Terms:**
  - **Wake evidence:** the operations in `GET /v1/machines/{id}/logs` that
    show why InstaBox suspended or resumed a machine.
  - **Log read:** one request for the wake evidence of a machine, through
    the control method `machine_logs`
    (`crates/sandbox-instabox/src/control/client.rs:74-76`).
  - **Call budget:** one deadline for a whole adapter call, over all of its
    provider requests.
  - **Managed inventory:** `list_managed_sandboxes`, the list of the
    machines of one deployment, each with its shared state.
  - **One-shot machine:** an InstaBox machine with the shared one-shot
    lifetime, which keeps its original deletion deadline.
- **Background:**
  - A machine read does not show why InstaBox suspended the machine. So
    `wake::read` sends a log read for a one-shot machine with its lifetime
    evidence that is `suspended`, `suspending`, or `resuming`, and for any
    suspended machine on a runtime access path that may wake it, under
    `AccessPolicy::WakeOnUse` (`wake.rs:33-47`,
    `crates/sandbox-instabox/src/backend/access_gate.rs:46-47`). Only the
    newest entry decides, or for a `resuming` machine the newest two.
  - A failed log read gives `Wake::No` (`wake.rs:45-47`), so the one-shot
    machine is `Failed`. Each log read has the limits of the control client:
    a 35-second read timer and a 60-second request timeout
    (`transport/settings.rs:32-33`), as `crates/sandbox-instabox/README.md:331-332`
    says. A read that a timer stops also gives
    `Wake::No`.
  - Five paths get the state through `machine_state`
    (`lifecycle.rs:126-133`): recovery (`:79`), managed inventory (`:97`),
    inspection (`:111`), and the pause and resume results
    (`crates/sandbox-instabox/src/backend/resumable.rs:52`, `:65`, `:78`,
    and `:135`). Pause reaches no log read for a one-shot machine, because
    it returns `BackendUnavailable` before (`resumable.rs:49-51`). The
    runtime access gate reads the log too
    (`crates/sandbox-instabox/src/backend/access_gate.rs:43-47`), under the
    deadline of its runtime call (`:27-41`).
  - Resume runs under a call budget of 180 seconds (`resumable.rs:21`,
    `:35-36`). Inspection and recovery have no call budget.
  - The machine list reads every page of `GET /v1/machines` inside one
    60-second budget, `LIST_BUDGET` (`control/inventory.rs:19`, `:33`).
    Commit `95f3f6d` added it, and no test covers it. When it ends, the list
    returns `Error::Unavailable`, which the backend maps to retryable
    `BackendUnavailable`.
  - The whole managed inventory call, the list and the log reads, runs
    under one 60-second budget, `MANAGED_INVENTORY_BUDGET`
    (`lifecycle.rs:24`, `:102-105`). The review of 3 December 2026 found
    that the first timer covered only the list, and the branch
    `calummoore/instabox-shared-types-and-control-fixes-hp8m` put the whole
    call under it, as `crates/sandbox-instabox/README.md:332-334` states.
    The test
    `inventory_deadline_includes_listing_and_pending_history`
    (`crates/sandbox-instabox/src/backend/_tests_/inventory_budget_tests.rs:25`)
    holds a log read until the deadline and expects `BackendUnavailable`
    after 60 seconds. After the list, inventory still reads the logs one
    after the other (`lifecycle.rs:93-99`).
  - The control trait method `InstaboxControlApi::list_machines` takes no
    deadline. Create recovery reads the same list through `list_by_label`
    (`lifecycle.rs:61-63`). `InstaboxSandboxBackend::with_clients` accepts
    an injected control client with no request timeout of the adapter, so
    only a backend deadline bounds that client.
  - On 3 December 2026 the user decided how InstaBox reports a host pause
    of a one-shot machine: a pause for low host memory is `Paused`, and a
    pause that does not wake is `Failed`. An orchestrator call of the same
    day applies one rule in inspection, inventory, and recovery. So
    inventory must never guess
    `Paused` or `Failed`. Inventory returns every row or an error, never a
    partial list, and `BackendManagedSandbox.state` is a required state with
    no unknown value (`crates/sandbox-interface/src/backend.rs:49`).
  - The open decision item
    `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md` may
    make `wake::read` return an error for unavailable evidence. A deadline
    of this item must then fail the whole call, and it must never turn a
    stopped read into `Wake::No`.
  - The InstaBox OpenAPI document of 3 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) gives each
    machine row `revision`, `autoSuspendedAt`, `cooldownUntil`, and
    `cooldownReason`. No row field separates a memory-pressure pause from
    other automatic pauses, and the list route filters only by metadata.
    The Rust `Machine` decodes none of these four fields. The document says
    that a log read never wakes the machine and works in every state, and
    it gives the log route no rate limit and no `429` reply. Its
    `rate_limited` code covers only creates and starts. It also says:
    "`revision`
    increases with each accepted change. An operation's results are written
    only if the sandbox's revision still equals the operation's."
  - The crate already uses `futures-util`
    (`crates/sandbox-instabox/Cargo.toml:23`), which gives ordered, bounded
    concurrency with no new crate. The fake server can hold a reply until
    the test releases it, with `Reply::held` and `ReplyHold` in
    `crates/sandbox-instabox/tests/instabox_control/support/wire.rs`.
- **Problem:** The log reads of managed inventory run one after the other
  inside the 60-second budget of the whole call. Two valid log reads of 31
  seconds each already use it up, so a deployment whose reads need more
  than 60 seconds together gets `BackendUnavailable` on every retry.
  Inspection and recovery have no call budget: inspection sends a machine
  read and a log read, up to 120 seconds, and recovery sends the list, a
  read by name, and a log read, up to 180 seconds.
- **Impact if no action:** A deployment with many suspended one-shot
  machines, or a slow log route, gets no managed inventory, so status and
  cleanup that use it stop. A caller that inspects or recovers a suspended
  one-shot machine can wait up to 120 or 180 seconds, and no doc states that
  bound.
- **Root question:** How does each InstaBox path that reads wake evidence
  give an exact state within a stated time, also when many machines need a
  log read?
- **Options:**
  - **A.** Give inspection and recovery a call budget each, as resume and
    managed inventory have, through one helper. Add a virtual-time test for
    each path, as the inventory test above does, and state each budget in
    the crate README. Cost: inventory still reads the logs one after the
    other, so an inventory whose reads need more than its budget fails on
    every retry. The review of the primary branch left out one shared
    deadline for every multi-request call, because inspection and recovery
    make a fixed number of reads. Effort: Medium.
  - **B.** A, and read the logs of managed inventory with ordered, bounded
    concurrency, for example at most 8 at a time, under the whole-call
    budget in force. Keep the row order, drop the pending reads at the
    deadline, and fail the whole call with `BackendUnavailable` when it
    ends. Test the deadline with several held log replies in
    `inventory_tests.rs`, and add a test for `LIST_BUDGET`. Cost: more log
    reads run at the same time against the control API. The OpenAPI
    document gives the log route no rate limit, so only a live run can show
    whether InstaBox slows or refuses parallel reads. Effort: Medium.
  - **C.** As B, but replace the whole-call budget with two budgets: keep
    `LIST_BUDGET` for the pages, so that a large list keeps the time that it
    had before, and put a separate deadline over the log reads in the
    backend, for example 60 seconds. The control trait, its mock, and the
    client keep their shape, and an injected client is bounded too. Cost:
    the call can take up to the list budget plus the log budget, and the
    same load as B. Effort: Medium.
  - **D.** Add to B or C a cache of verified wake evidence for `suspended`
    and `resuming` rows, keyed by the machine ID, the state, and `revision`.
    Keep the evidence that a call resolved before its deadline, so that a
    later call completes, and a later inventory reads only the logs of
    changed machines. The adapter must decode `revision`. Cost: backend
    state, pruning, the removal of deleted machines, and trust in the
    `revision` rule: nobody checked that a suspend that InstaBox starts by
    itself raises `revision`, and a stale cache gives a wrong state. It is
    safe only when the cache keeps successful reads alone, which needs the
    split of verified and unreadable evidence of the wake-evidence item.
    Effort: Medium.
  - **E.** Ask InstaBox to show the suspend reason in the machine read and
    in each row of the machine list. The log reads then go away. Cost: a
    provider change with no date. It is the same provider request as option
    C of the wake-evidence item. Effort: Large.
  - **F.** At the deadline, return every row, and mark each row whose
    evidence is late or unreadable as unresolved, with a new shared state
    value or an optional state in `BackendManagedSandbox`. The caller then
    inspects only those rows. Cost: it changes the shared contract, the
    interface, E2B, Boat, and each consumer, so the user must decide it. It
    is the same change as option D of the wake-evidence item. Effort: Large.
- **Left out:**
  - Per-request timeouts alone, or shorter ones for log reads: the total
    still grows with the count of relevant machines.
  - A skipped lookup that reports a verified reason: it breaks the user
    decision of 3 December 2026 on a host pause.
  - A partial inventory or a guessed state without a contract change: each
    row needs a state, and a guessed state can make the caller destroy a
    healthy machine or keep one that does not wake.
  - A state from the fields of a machine row, or a prefilter on them such
    as a future `cooldownUntil`: no row field separates a memory-pressure
    pause, so it removes reads for some rows only and adds an evidence rule
    that no call states.
  - A read of the active operation through `GET /v1/operations/{id}`: a
    `suspended` row has no active operation, and the read still costs one
    request for each row.
  - A deadline that changes the control trait: a deadline in the backend
    stops the request in flight at the same instant, and it also bounds an
    injected client.
  - A deadline that the caller sets: the caller can already drop this
    read-only future, but it then gets no rows and no retryable error, and a
    caller budget needs a contract change for every adapter.
  - The `sandbox.suspended` webhook: it needs a public receiver and a
    durable store that this library does not own, and a lost delivery still
    needs the log read.
- **Wider fix:** A. One helper gives every path that reads wake evidence a
  stated time bound. B and C add throughput on top of it. C bounds the list
  pages and the log reads apart, as the review of the primary branch
  proposed, but it gives up the whole-call budget in force.
- **Previous examples:** Resume already runs its machine reads and its log
  read under one call budget (`resumable.rs:35-36`). Commit `95f3f6d` added
  `LIST_BUDGET` for the whole list. The review of 3 December 2026 found that
  this timer did not cover the log reads of inventory, and the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m` then put the
  whole call under one budget.
- **Related:**
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: the
    open decision item that this work waits for. Do B or C after its answer,
    or with its fix. Its options B and E make `wake::read` return an error
    that the concurrent loop must pass on.
  - `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md`: the
    same wake rule. A change of the evidence source in D or E keeps the
    trigger set that it settles.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`:
    both items touch `backend/resumable.rs` and its pause and resume
    budgets. Its option C runs the first-read decision again only after a
    `409` conflict on a dispatch, which a one-shot machine never reaches, so
    the two changes do not conflict.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: its
    option A names the main causes of `BackendUnavailable`. This item adds
    an expired call budget, which is a local deadline. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: it
    adds a wait for a named resume operation to `resume`, whose budget of
    180 seconds this item keeps. The changes do not conflict.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: a weaker link,
    the same time on a suspended machine. The runtime access gate reads the
    log under the deadline of its terminal call, before the first exec. The
    wake allowance of option B there must cover that log read too. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: a weaker
    link, the same call budgets, which its option B caps at the one-shot
    deletion deadline. Neither item waits for the other.
- **Recommendation:** B. It bounds every path, keeps the whole-call budget
  in force, and its concurrency limit divides the read time, so several slow
  log reads cannot use up the bound one after the other. C keeps more page
  time for a large list, and D and F stay later choices if live use shows
  that the bound of B still fails calls.
- **Decision:** Cal decided on 5 December 2026 to apply option B, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because the work depends on the answer of the
  open wake-evidence item, and before that answer no handling of a failed
  or stopped log read is clearly best.
