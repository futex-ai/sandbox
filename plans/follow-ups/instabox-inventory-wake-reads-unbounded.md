# Inventory wake reads run outside the list budget

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 8, and
  review round 2, finding 70, a repeat of finding 8. Options D and E come
  from the check of finding 8.
- **Location:** `crates/sandbox-instabox/src/backend/lifecycle.rs`
  (`list_managed_sandboxes` and `list_by_label`),
  `crates/sandbox-instabox/src/control/inventory.rs` (`LIST_BUDGET` and
  `list`), `crates/sandbox-instabox/src/control/api.rs`
  (`InstaboxControlApi::list_machines`),
  `crates/sandbox-instabox/src/backend/wake.rs` (`read`),
  `crates/sandbox-instabox/src/control/machine.rs` (`Machine`), and
  `crates/sandbox-instabox/tests/instabox_control/inventory_tests.rs`.
- **Reason:** Its work waits for the answer of the open decision item
  `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`, which
  decides what a failed or stopped log read gives.

- **Terms:**
  - **Managed inventory:** `list_managed_sandboxes`, the list of the
    sandboxes of one deployment.
  - **One-shot machine:** an InstaBox machine with the `OneShot` lifetime. It
    keeps its original deletion deadline, and the adapter never pauses,
    resumes, or wakes it.
  - **Wake evidence:** the operations in `GET /v1/machines/{id}/logs` that
    show why InstaBox suspended or resumed a machine.
- **Background:**
  - `inventory::list` reads every page of `GET /v1/machines` inside one
    60-second budget, `LIST_BUDGET`. Commit `95f3f6d` added it. When the
    budget ends, the list returns `Error::Unavailable`, which the backend
    maps to retryable `BackendUnavailable`. No test covers that budget.
  - The control trait method `InstaboxControlApi::list_machines` takes no
    deadline. Create recovery reads the same list through `list_by_label`.
    `InstaboxSandboxBackend::with_clients` accepts an injected control client
    with no request timeout of the adapter, so only a backend deadline also
    bounds that client.
  - After the list, `list_managed_sandboxes` awaits `wake::read` for each
    machine of the deployment, one after the other, outside that budget.
  - `wake::read` sends a log request only for a one-shot machine that is
    `suspended`, `suspending`, or `resuming`. Each request has the limits of
    the control client: a 35-second read timer and a 60-second request
    timeout.
  - Under the current rule, a log read that its read timer stops gives
    `Wake::No`, so that one-shot row is `Failed`.
  - On 3 December 2026 the user decided how InstaBox reports a host pause of
    a one-shot machine. A pause for low host memory is `Paused`. A pause
    that does not wake is `Failed`. An orchestrator call of the same day
    applies one rule in inspection, inventory, and recovery. So inventory
    must never guess `Paused` or `Failed`.
  - Inventory returns every row or an error, never a partial list.
    `BackendManagedSandbox.state` is a required `SandboxState` with no
    unknown value.
  - The InstaBox OpenAPI document of 3 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) gives each
    machine row `revision`, `autoSuspendedAt`, `cooldownUntil`, and
    `cooldownReason`. It says that `revision` increases with each accepted
    change. No row field separates a memory-pressure pause from other
    automatic pauses. The list route filters only by metadata. The Rust
    `Machine` decodes none of these four fields today.
  - The crate already uses `futures-util`
    (`crates/sandbox-instabox/Cargo.toml:23`), which gives ordered, bounded
    concurrency with no new crate.
  - The fake server can hold a reply until the test releases it: `Reply::held`
    and `ReplyHold` in
    `crates/sandbox-instabox/tests/instabox_control/support/wire.rs`.
  - The open decision item
    `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md` may
    make `wake::read` return an error for unavailable evidence. The deadline
    of this item must then fail the whole call, and it must never turn a
    stopped read into `Wake::No`.
- **Problem:** The wake reads run one after the other after the 60-second
  list budget. Two valid log reads of 31 seconds each already pass that
  bound, also when every page returns at once.
- **Impact if no action:** A provider slowdown can keep inventory pending for
  one request timeout for each relevant machine. A caller can time out
  before it gets any row.
- **Root question:** How does managed inventory classify every relevant
  sandbox within one bounded wait?
- **Options:**
  - **A.** Put one deadline around the whole backend inventory call, and
    return retryable `BackendUnavailable` when it ends. Keep the reads one
    after the other. Effort: Small.
    - Cost: when the total read time passes the budget, every inventory call
      fails and returns no rows while the log route stays slow. It also
      shortens the time that a large list has today.
  - **B.** Put a separate deadline over the log reads in the backend, and run
    them with ordered, bounded concurrency. Effort: Medium.
    - Keep the 60 seconds of `LIST_BUDGET` for the pages, so that a large
      list keeps the time that it has today. Wrap the log reads in the
      backend, so that the control trait, its mock, and the client keep
      their shape, and an injected client is bounded too.
    - Choose the values in the fix, for example 60 seconds for the log reads
      and at most 8 reads at a time.
    - An expiry fails the whole call with `BackendUnavailable`. Keep the
      output order, and never report a partial list as complete.
    - Test the deadline with several held log replies in `inventory_tests.rs`.
      Add a test for the existing `LIST_BUDGET`.
    - Cost: the inventory call can now take up to the list budget plus the
      log budget. More log reads run at the same time against the control
      API.
  - **C.** Ask InstaBox to put the suspend reason in the inventory rows. One
    request per machine then goes away. Effort: Large.
    - Cost: a provider change with no date. It is the same provider request
      as option C of the wake evidence item.
  - **D.** At the deadline, return every row. Mark each row whose evidence
    is late or unreadable as unresolved, with a new shared state value or an
    optional state in `BackendManagedSandbox`. The caller then inspects only
    those rows. Effort: Large.
    - Cost: it changes the shared contract, the interface, E2B, Boat, and
      each consumer, so the user must decide it. It is the same change as
      option D of the wake evidence item.
  - **E.** Add to B a cache of verified wake evidence for `suspended` and
    `resuming` rows, keyed by the machine ID, the state, and `revision`.
    Keep the evidence that a call resolved before its deadline, so that a
    later call completes. Effort: Medium.
    - E must add `revision` to the Rust `Machine`.
    - Cost: backend state, pruning, and trust in the `revision` rule of the
      OpenAPI document. It is safe only when the cache keeps successful
      reads alone, which needs the split of verified and unreadable evidence
      of the wake evidence item.
- **Left out:**
  - Per-request timeouts alone, or shorter ones for log reads. They fail the
    goal, because the total still grows with the count of relevant machines.
  - A skipped lookup that reports a verified reason. It breaks the user
    decision of 3 December 2026 on a host pause.
  - A prefilter on row fields, such as a future `cooldownUntil`. It fails the
    goal alone, because it removes reads for some rows only. It also adds an
    evidence rule that no call states.
  - A read of the active operation through `GET /v1/operations/{id}`. It
    fails the goal, because a `suspended` row has no active operation, and
    the read still costs one request for each row.
  - A deadline that changes the control trait. A deadline in the backend
    stops the request in flight at the same instant, and it also bounds an
    injected client.
  - One shared deadline for every multi-request control call. Inspection,
    recovery, and the access gate make a fixed number of reads, so that part
    fixes no current defect.
  - A deadline that the caller sets. The caller can already drop this
    read-only future, but it then gets no rows and no retryable error, and a
    caller budget needs a contract change for every adapter.
  - The `sandbox.suspended` webhook. It needs a public receiver and a durable
    store that this library does not own, and a lost delivery still needs
    the log read.
- **Wider fix:** B. It bounds each part of the call: `LIST_BUDGET` bounds
  the list pages, and the new deadline bounds the reads for each machine. So
  the whole call ends within the sum of the two budgets, for any count of
  machines. Only A puts one bound over the whole call, and A fails every
  large list.
- **Previous examples:** Commit `95f3f6d` added the whole-list budget
  `LIST_BUDGET`. No earlier per-machine read was found.
- **Related:**
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: the
    open decision item that this work waits for. Do B after that answer, or
    with its fix. Its options B and E make `wake::read` return an error that
    the concurrent loop of B must pass on.
  - `plans/follow-ups/instabox-large-snapshot-inventory.md`: a weaker link,
    the same file, `control/inventory.rs`. That item cites the page bound of
    `inventory::list`, which B keeps. The changes do not conflict.
  - `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`: a weaker
    link. That item changes the one-shot state rule that inventory applies to
    each row. The changes do not conflict.
- **Recommendation:** B. It keeps the list deadline, and its concurrency
  limit divides the read time, so several slow log reads cannot use up the
  bound one after the other. D and E stay later choices if live use shows
  that the bound of B still fails calls.
- **Action:** ask the user, because the work depends on the answer of the
  open wake evidence item, and before that answer no handling of a failed
  log read is clearly best.
