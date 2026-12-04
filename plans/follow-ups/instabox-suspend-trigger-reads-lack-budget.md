# InstaBox suspend-trigger reads lack call budgets

- **Severity:** Medium. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Performance.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 1:
  the wider fix and the two throughput options that the check of finding
  51 split off. That branch applied the direct fix: one 60-second budget
  for the whole managed inventory call.
- **Location:** `crates/sandbox-instabox/src/backend/observation.rs:21-50`
  (`observed_state`, with the trigger read at `:37`),
  `crates/sandbox-instabox/src/backend/lifecycle.rs:56-80`
  (`recover_sandbox_create`), `:82-105` (`list_managed_sandboxes`, with its
  budget at `:24` and `:101-104`), and `:107-111` (`inspect_sandbox`),
  `crates/sandbox-instabox/src/control/inventory.rs:19` and `:29-37` (the
  budget of the machine list), and
  `crates/sandbox-instabox/src/transport/settings.rs:9` (the limit of one
  request).
- **Reason:** Inspection and recovery each add only one fixed read, and
  the budget of each path and the number of parallel reads need their own
  choice and check.

- **Terms:**
  - **Suspend trigger:** the `trigger` field of an InstaBox operation, such
    as `memory_pressure` or `idle`, which InstaBox sets when it starts the
    operation itself.
  - **Trigger read:** the request `GET /v1/machines/{id}/logs?tail=1`, which
    returns the last 20 operations of a machine
    (`crates/sandbox-instabox/src/control/client.rs:73-79`).
  - **Call budget:** one deadline for a whole adapter call, over all of its
    provider requests.
  - **Managed inventory:** `list_managed_sandboxes`, the list of the
    machines of one deployment, each with its shared state.
- **Background:**
  - A machine read does not show the suspend trigger. So the adapter sends
    a trigger read for a one-shot machine, a machine of the shared one-shot
    lifetime, that has its lifetime evidence and is `suspending`,
    `suspended`, or `resuming` (`observation.rs:26-36`). It takes the
    trigger of the newest `suspend` operation of the reply.
  - `memory_pressure` or `idle` lets the machine wake on use, so it is
    `Paused`, or `Creating` while it resumes. Any other trigger, or none,
    gives `Failed`. Decision 9 of 3 December 2026, the host pause of a
    one-shot sandbox, chose option C, and it says: "InstaBox reports a
    memory-pressure pause as `Paused` and a pause that does not wake as
    `Failed`."
  - A failed trigger read gives retryable `BackendUnavailable`
    (`observation.rs:37-39`). Commit `b6cb0f4` of 3 December 2026 records
    this design call and its reason: `Failed` "makes the caller destroy a
    machine that may be healthy". An older design call in
    `plans/instabox-adapter.md` still says that an unreadable trigger gives
    `Failed`. The commit narrows "unreadable trigger" to "a list that was
    read but holds no usable trigger".
  - Four paths read the trigger in normal use. Resume reads it at
    `crates/sandbox-instabox/src/backend/resumable.rs:78`, under its call
    budget of 180 seconds (`resumable.rs:21`, `:35-36`). Recovery
    (`lifecycle.rs:79`), managed inventory (`lifecycle.rs:96`), and
    inspection (`lifecycle.rs:110`) read it too. Pause returns
    `BackendUnavailable` for a one-shot machine before any trigger read
    (`resumable.rs:49-51`).
  - Each control request has a limit of 60 seconds
    (`transport/settings.rs:9`, `:33`), as
    `crates/sandbox-instabox/README.md:143` says. The machine list has one
    60-second budget for all its pages (`control/inventory.rs:19`, `:33`).
  - Managed inventory runs under one 60-second budget for the whole call,
    the machine list included (`lifecycle.rs:24`, `:86-104`), as
    `crates/sandbox-instabox/README.md:143-145` states. After the list, it
    reads the triggers one by one (`lifecycle.rs:92-98`). The test
    `inventory_deadline_includes_listing_and_pending_history`
    (`crates/sandbox-instabox/src/backend/_tests_/inventory_budget_tests.rs:25`)
    holds a trigger read until the deadline, and expects
    `BackendUnavailable` after 60 seconds.
  - Inspection and recovery have no call budget.
  - The InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that a
    logs read never wakes the machine and works in every state. It gives the
    logs route no rate limit and no `429` reply. Its `rate_limited` code
    covers only creates and starts.
  - The `Machine` schema of that document has a `revision` field, which the
    adapter does not decode. The document says: "`revision` increases with
    each accepted change. An operation's results are written only if the
    sandbox's revision still equals the operation's."
- **Problem:** Inspection sends a machine read and a trigger read, so its
  worst case grew from 60 to 120 seconds. Recovery sends the machine list,
  a read by name, and a trigger read, so its worst case grew from 120 to
  180 seconds. Managed inventory fails with `BackendUnavailable` when the
  machine list and its trigger reads together need more than 60 seconds,
  each retry reads every trigger again, and one failed trigger read fails
  the whole inventory.
- **Impact if no action:** A caller that inspects or recovers a suspended
  one-shot machine can wait up to 120 or 180 seconds, and no doc states
  that bound. A deployment with many suspended one-shot machines, or a slow
  logs route, gets no managed inventory, so status and cleanup that use it
  stop.
- **Root question:** How does each InstaBox path that reads a suspend
  trigger give an exact state within a stated time, also when many machines
  need a trigger read?
- **Options:**
  - **A.** Give inspection, recovery, and managed inventory a call budget
    each, as resume has. One helper applies the budget. Add a virtual-time
    test for each path, as the test of managed inventory above does, and
    state each budget in the crate README. Cost: managed inventory still
    reads the triggers one by one, so an inventory whose reads need more
    than its budget fails on every retry. Effort: Medium.
  - **B.** A, and read the triggers of managed inventory in parallel, a
    small fixed number at a time, under the same deadline. Keep the row
    order, and drop the pending reads at the deadline. The crate then needs
    `futures-util`, which `sandbox-boat`, `sandbox-e2b`, and
    `sandbox-interface` already use, or the `rt` feature of `tokio`. Its
    normal `tokio` dependency has only `time`
    (`crates/sandbox-instabox/Cargo.toml`). Cost: parallel load on the
    InstaBox API. The OpenAPI document gives the logs route no rate limit,
    so only a live run can show whether InstaBox slows or refuses parallel
    reads. Effort: Medium.
  - **C.** A, and keep the wake result of each machine in a cache by its
    ID and `revision`. A later inventory then reads only the triggers of
    changed machines, and a retry after a deadline keeps the reads that
    finished. The adapter must decode `revision`. Cost: nobody checked that
    a suspend that InstaBox starts by itself raises `revision`. If it does
    not, the cache gives a stale state. The cache also needs a size limit
    and the removal of deleted machines. Effort: Medium.
  - **D.** Ask InstaBox to show the suspend trigger in the machine read and
    in each row of the machine list. The trigger reads then go away. Cost:
    it depends on a provider change. Effort: Large.
- **Left out:**
  - A separate timeout for each trigger read: each request already has a
    60-second limit, and the sum can still pass the call budget.
  - A partial inventory, or a row without a state, when a trigger read
    fails or the budget ends: each `BackendManagedSandbox` row needs a
    `state` (`crates/sandbox-interface/src/backend.rs:49`), and a guessed
    state can make the caller destroy a healthy machine or keep one that
    does not wake.
  - A state from the fields of a machine row: no field of a row separates
    `memory_pressure` from another suspend.
- **Wider fix:** A. One helper gives every path that reads a trigger a
  stated time bound. B, C, and D each add throughput on top of it.
- **Previous examples:** Resume already runs its machine reads and its
  trigger read under one call budget (`resumable.rs:35-36`). Commit
  `b6cb0f4` of 3 December 2026 added the trigger read. The review of that
  commit found that the 60-second timer of managed inventory covered only
  the machine list, and the same branch then put the whole call under that
  budget.
- **Related:**
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: it states the
    trigger set, `memory_pressure` and `idle`, in the docs, and its option
    B lets only `memory_pressure` wake. A change of the trigger source in C
    or D keeps the trigger set that it settles. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`:
    both items touch `backend/resumable.rs` and its pause and resume
    budgets. Its option C runs the first-read decision again only after a
    `409` conflict on a dispatch, which a one-shot machine never reaches,
    so the two changes do not conflict.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: its
    option A names the main causes of `BackendUnavailable`. This item adds
    a failed trigger read and an expired call budget, which are a failed
    provider read and a local deadline. Neither item waits for the other.
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: it
    adds a wait for a named resume operation to `resume`, whose budget of
    180 seconds this item keeps. The changes do not conflict.
- **Recommendation:** B. It bounds every path, and it lets an inventory of
  many suspended one-shot machines finish in one budget, without the
  unchecked `revision` rule of C or the provider change of D.
- **Action:** fix after merge, apply B, because inspection and recovery
  each add only one fixed read, and the budget values and the parallel
  limit need their own choice and check.
