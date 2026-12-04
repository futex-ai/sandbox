# Unreadable wake evidence reports a paused sandbox failed

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 5, and a
  new problem from the check of finding 5. Review round 2, finding 67, a
  repeat of finding 5, added the fifth reader. Option D comes from the check
  of finding 5, and option E comes from the check of finding 67.
- **Location:** `crates/sandbox-instabox/src/backend/wake.rs` (`Wake` and
  `read`), `crates/sandbox-instabox/src/backend/mapping.rs`
  (`sandbox_state_with_wake`, and the wrappers `sandbox` and
  `sandbox_state`), `crates/sandbox-instabox/src/backend/access_gate.rs`
  (`check_runtime`), `crates/sandbox-instabox/src/backend/lifecycle.rs`
  (`inspect_machine`, `recover_sandbox_create`, and
  `list_managed_sandboxes`), `crates/sandbox-instabox/src/backend/resumable.rs`
  (`resume`), `crates/sandbox-instabox/src/control/logs.rs`
  (`MachineLogs`),
  `crates/sandbox-instabox/tests/instabox_control/runtime_access_tests.rs`
  (`missing_or_failed_operation_log_does_not_prove_a_wake_on_use_suspend`),
  `crates/sandbox-instabox/tests/instabox_control/resumable_tests.rs:169`
  (`one_shot_and_unknown_lifetimes_only_verify_a_ready_machine`),
  `docs/instabox-runtime.md`, section Suspend And Resume, and the runtime
  access and inspection bullets of `crates/sandbox-instabox/README.md`.
- **Reason:** The recommended option adds a result at the boundary that no
  requirement covers, and it changes a recorded call of 3 December 2026.

- **Terms:**
  - **One-shot sandbox:** a sandbox with the `OneShot` lifetime. It keeps
    its original deletion deadline, and an adapter never pauses, resumes, or
    wakes it.
  - **Wake on use:** InstaBox resumes a suspended machine when a runtime
    request reaches it. The processes and the deadline stay.
  - **Wake evidence:** the operations in `GET /v1/machines/{id}/logs` that
    show why InstaBox suspended or resumed a machine.
  - **Trigger:** the field of an InstaBox operation that names why InstaBox
    started it, such as `idle`, `memory_pressure`, or `request`. A client
    request has no trigger.
- **Background:**
  - On 3 December 2026 the user chose option C for a host pause of a
    one-shot sandbox. A provider may suspend a one-shot sandbox for host
    reasons and wake it on use when the processes and the original deadline
    stay. InstaBox reports a memory-pressure pause as `Paused` and a pause
    that does not wake as `Failed`. `docs/sandbox-contract.md:142-149` and
    the section Suspend And Resume of `docs/instabox-runtime.md` state it.
  - A machine read does not show why InstaBox suspended the machine. So
    `wake::read` reads the machine log. Its `operations` hold the last 20
    operations, oldest first.
    - For a `suspending` or `suspended` machine, the newest entry decides.
    - For a `resuming` machine, two entries decide. The newest must be a
      `resume` with the trigger `request`, and the entry before it must be a
      suspend that wakes on use.
  - The InstaBox OpenAPI document of 3 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) names only `idle`
    and `memory_pressure` as suspends that the next use wakes. An absent
    trigger means a client request, such as a manual suspend.
  - An orchestrator design call of 3 December 2026 set this rule: "Only
    `memory_pressure` and `idle` count as a suspend that wakes on use. An
    unknown or unreadable trigger counts as a suspend that does not wake, so
    a one-shot machine is `Failed`." It is not a user decision. No protocol
    doc states the result for unreadable or unchecked evidence.
  - `wake::read` returns `Wake::No` in each of these cases:
    - the log request fails
    - `operations` is absent or longer than 20
    - the log names another machine
    - the list is empty
  - `Wake::No` is also the `#[default]` value. So one value means both "no
    wake" and "no evidence".
  - `sandbox_state_with_wake` maps a one-shot machine that is `suspending`
    or `suspended` to `Paused` only with `Wake::Suspended`. It maps a
    `resuming` one to `Creating` only with `Wake::Resuming`. It maps every
    other case to `Failed`.
  - Five readers use this rule:
    - inspection, create recovery, and managed inventory (`lifecycle.rs`)
    - the access gate, which refuses with `SandboxStateConflict { state }`
      and sends no exec (`check_runtime`)
    - `resume` in `resumable.rs`, which maps the machine through
      `mapping::sandbox_state`
  - The wrappers `mapping::sandbox` and `mapping::sandbox_state` pass
    `Wake::No` on purpose. `resumable.rs` calls them in `pause`, `resume`,
    and `read_until_ready`. So `resume` reads no log, and it refuses every
    suspended one-shot machine with `SandboxStateConflict { state: Failed }`,
    also one that InstaBox suspended for low host memory.
  - Two tests pin today's results.
    `missing_or_failed_operation_log_does_not_prove_a_wake_on_use_suspend`
    expects `Failed` from the access gate for a log reply of `503` and for a
    log reply without `operations`.
    `one_shot_and_unknown_lifetimes_only_verify_a_ready_machine` expects the
    `Failed` refusal of `resume` with no log read.
  - When the call deadline ends during the same log read, the access gate
    already gives a deadline result or `BackendUnavailable`. So only a fast
    failed reply gives `Failed`.
  - `SandboxState::Failed` means "The resource cannot continue normally"
    (`crates/sandbox-interface/src/states.rs`). The section Lifetimes of
    `docs/instabox-adapter.md` reports a one-shot machine without lifetime
    evidence as `Failed` "so that the caller can destroy it".
  - `docs/sandbox-transport-safety.md:28` says: "An invalid inventory row is
    retryable provider unavailability."
  - In the OpenAPI document, `MachineLogs` has a required `state` field:
    "The sandbox's state, as on Machine." The Rust `MachineLogs` decodes only
    `machine_id` and `operations` today.
  - The fake server answers a log request with an empty operation list when
    a test sets no log
    (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs`).
- **Problem:** A failed log request, for example `503 host_unavailable`,
  gives the same `Failed` as a confirmed spend-cap suspend. A resume that
  starts between the machine read and the log read also gives `Failed`, with
  no outage. The newest entry is then a `resume` for a machine that the first
  read saw as `suspended`. `resume` gives `Failed` for a one-shot machine
  that InstaBox paused for low host memory, also when its log is readable.
- **Impact if no action:** A caller can stop its recovery, or destroy a
  healthy one-shot sandbox that InstaBox paused for low host memory, because
  one read failed or raced, or because it called `resume`. That loses the
  processes that InstaBox kept. In inventory, the race window grows with
  each earlier log read, because the reads run one after the other.
- **Root question:** How does each reader report `Paused` or `Failed` for a
  one-shot sandbox only from checked wake evidence, while runtime access
  stays closed without that evidence?
- **Options:**
  - **A.** Return retryable `BackendUnavailable` from inspection, inventory,
    and recovery when the log request fails. Keep today's classification for
    a decoded reply. Effort: Small.
    - Cost: the access gate and `resume` still give `Failed`. The race
      between the two reads stays.
  - **B.** Separate unreadable evidence from a verified reason in the
    classification path of inspection, recovery, inventory, and the access
    gate. Effort: Medium.
    - `wake::read` returns a verified wake, a verified suspend that does not
      wake, or unavailable evidence.
    - Unavailable evidence: a failed log request, an absent `operations`
      field or one with more than 20 entries, a log that names another
      machine, or a log `state` that differs from the machine read. A decoded
      list that is empty, or whose deciding entries show no suspend that
      wakes on use, is a verified suspend that does not wake. An empty list
      is a complete provider answer, and a retry can get the same answer, so
      a retryable error could fail each later call for that machine. The
      design call of 3 December 2026 also counts an unknown reason as a
      suspend that does not wake.
    - Each of these readers returns retryable `BackendUnavailable` for
      unavailable evidence. A decoded reason that does not wake keeps
      `Failed` and the typed state conflict.
    - The check also decodes the `state` field of `MachineLogs` and compares
      it with the machine read. A resume between the two reads then gives
      unavailable evidence.
    - Cost: `resume` keeps its `Failed` refusal, because the wrappers still
      pass `Wake::No`. It changes the call of 3 December 2026 for unreadable
      evidence.
  - **C.** Ask InstaBox to put the reason of the current suspend in the
    machine reply. One reply then holds both facts, so the race and the
    separate log read go away. Effort: Large.
    - Cost: a provider contract change with no date.
  - **D.** Add a shared unresolved result for a sandbox whose wake evidence
    the adapter cannot read or check: a new `SandboxState` value, or an
    optional state in `BackendSandbox` and `BackendManagedSandbox`. Effort:
    Large.
    - Inspection and recovery then return a value. During a log outage,
      inventory keeps every other row instead of a failure of the whole list.
    - Cost: it changes the shared contract, the interface, E2B, Boat, and
      each consumer, so the user must decide it.
  - **E.** B for every reader, with no default. Effort: Medium.
    - `wake::read` returns the result of B, and that type has no default.
      Remove the `Wake::No` default, and stop `mapping::sandbox` and
      `mapping::sandbox_state` from passing it for a one-shot machine.
    - `resume` then also reads the evidence of a suspended or resuming
      one-shot machine. It refuses with the evidence state, such as `Paused`
      for a host pause, or with retryable `BackendUnavailable`.
    - Decode the `state` field of `MachineLogs`, and give unavailable
      evidence when it differs from the machine read.
    - Every reader returns `BackendUnavailable` for unavailable evidence, and
      runtime dispatch stays blocked.
    - Change the expected results of the two tests above. Make the fake add
      the `state` of the machine to each log reply: the default reply, which
      today holds only `machineId`, an empty `operations` list, and
      `console`, and each log that a test sets
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:15-26`).
      The empty default list then stays a verified suspend that does not
      wake, so the tests that rely on it keep their results. One is
      `inspection_maps_every_state_for_both_lifetimes`
      (`crates/sandbox-instabox/tests/instabox_control/inventory_tests.rs:26-64`),
      which expects `Failed` for one-shot `suspending`, `suspended`, and
      `resuming` rows with no log. Add a regression test for `resume` of a
      host-paused one-shot sandbox. Update the runtime access and inspection
      bullets of the crate README, and the section Suspend And Resume where
      it needs it.
    - Cost: one more log read when `resume` meets a suspended or resuming
      one-shot machine, and more test fixtures change than with B.
- **Left out:**
  - Access after a failed read. It breaks the section Suspend And Resume,
    because it can send exec to a manually suspended machine.
  - A retry inside the call alone. It still needs a truthful result after
    the last try. A bounded retry of the log read can join B or E.
  - `Paused` for unreadable evidence. It breaks the user decision on a host
    pause for a pause that does not wake.
  - A doc sentence that an InstaBox `Failed` can be temporary. It fails the
    goal, because `Failed` means that the sandbox cannot continue, and the
    adapter doc tells callers to destroy such a sandbox.
  - A read of the active operation that `Machine.operationId` names. It
    fails the goal alone, because a `suspended` machine has no active
    operation.
  - A cache of verified evidence across calls. It fails the goal alone,
    because a cold cache still needs the result of E.
  - The machine fields `cooldownReason` and `autoSuspendedAt`. They fail the
    goal alone: they can prove some suspends that do not wake, but no field
    proves a memory-pressure suspend.
  - The `sandbox.suspended` webhook with its `reason`. It needs a public
    receiver and a durable store that this library does not own, and a lost
    delivery still needs the log read.
- **Wider fix:** E. With no default "no wake" value, no reader can turn a
  missing, failed, or stale read into a one-shot state. B is structural only
  for the four readers that it names.
- **Previous examples:** Commit `e4fe057` fixed a neighbouring false `Failed`
  for a machine that InstaBox was still suspending for memory pressure. Its
  message records the risk that a consumer destroys a machine that wakes on
  use.
- **Related:**
  - `plans/follow-ups/instabox-inventory-wake-reads-unbounded.md`: the same
    inventory loop and `wake::read`. Its work waits for the answer of this
    item. Its concurrent reads must pass on the evidence error of B or E, and
    a read that its deadline stops must never become `Wake::No`.
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: the
    same access gate. If file reads get the ready-only policy, their refusal
    takes its state from the evidence result that this item chooses. The
    ready-only policy of read-only exec, which review round 2 added, does the
    same. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`: the same
    state mapping in `mapping.rs`. The user decision of 3 December 2026 on
    one-shot deadline evidence (choice G) also gives `Failed`. An
    orchestrator call of the same day puts that check ahead of the wake
    rule. Whichever item lands second keeps the rule of the other. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: a
    weaker link, the same file, `resumable.rs`. Its fix changes `pause` and
    `resume`, and option E here changes the state mapping of `resume`. The
    changes do not conflict.
- **Recommendation:** E. The first recommendation was B. E is the only
  option without a provider or interface change that removes an unproven
  `Failed` from all five readers, `resume` included. It keeps `Failed` for a
  decoded reason that does not wake.
- **Action:** ask the user, because E adds a result at the boundary that no
  requirement covers, and it changes the recorded call of 3 December 2026.
  E replaces a returned state with a retryable error in inspection,
  inventory, recovery, and `resume`.
