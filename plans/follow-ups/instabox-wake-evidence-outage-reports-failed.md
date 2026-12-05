# Unreadable wake evidence reports a paused sandbox failed

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 5, and a
  new problem from the check of finding 5. Review round 2, finding 67, a
  repeat of finding 5, added the fifth reader. Option D comes from the check
  of finding 5, and option E comes from the check of finding 67. On
  4 December 2026, after the merge commit `4d3acae`, the user asked to
  rewrite options B and E, the Wider fix, and the Recommendation for the
  merged code.
- **Location:** `crates/sandbox-instabox/src/backend/wake.rs` (`Wake` and
  `read`), `crates/sandbox-instabox/src/backend/mapping.rs`
  (`sandbox_state_with_wake`, and `sandbox`, which takes a state),
  `crates/sandbox-instabox/src/backend/access_gate.rs` (`check_runtime`),
  `crates/sandbox-instabox/src/backend/lifecycle.rs` (`machine_state`,
  `inspect_sandbox`, `recover_sandbox_create`, and
  `list_managed_sandboxes`), `crates/sandbox-instabox/src/backend/resumable.rs`
  (`pause`, `resume`, and `read_until_ready`),
  `crates/sandbox-instabox/src/control/logs.rs` (`MachineLogs`),
  `crates/sandbox-instabox/tests/instabox_control/runtime_access_tests.rs`
  (`missing_or_failed_operation_log_does_not_prove_a_wake_on_use_suspend`),
  `crates/sandbox-instabox/tests/instabox_control/resumable_tests.rs:172`
  (`one_shot_and_unknown_lifetimes_only_verify_a_ready_machine`),
  `crates/sandbox-instabox/tests/instabox_control/one_shot_suspend_tests.rs:181`
  (`failed_or_foreign_suspend_history_reports_a_failed_one_shot`),
  `docs/instabox-runtime.md`, section Suspend And Resume, and the runtime
  access and inspection bullets of `crates/sandbox-instabox/README.md`.
- **Reason:** The recommended option adds a result at the boundary that no
  requirement covers, and it changes the orchestrator's design call of
  3 December 2026 for a failed log read.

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
  - On 3 December 2026 the user decided how a host pause of a one-shot
    sandbox is reported. A provider may suspend a one-shot sandbox for host
    reasons and wake it on use when the processes and the original deadline
    stay. InstaBox reports a memory-pressure pause as `Paused` and a pause
    that does not wake as `Failed`. `docs/sandbox-contract.md:138-145` and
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
  - An orchestrator design call of 3 December 2026, in the InstaBox adapter
    plan
    (<https://github.com/futex-ai/sandbox/blob/f87375d3ebf3d51b680fc1067555c71bc83d7fd7/plans/instabox-adapter.md#L338-L342>),
    set this rule: "Only
    `memory_pressure` and `idle` count as a suspend that wakes on use. An
    unknown or unreadable trigger counts as a suspend that does not wake, so
    a one-shot machine is `Failed`." It is not a user decision. The code
    that the merge of 4 December 2026 kept differs for `idle`: it wakes only
    an `IdleAutoPause` machine (`wake.rs:89`), and
    `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md` holds
    that choice. No protocol doc states the result for unreadable or
    unchecked evidence.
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
    - inspection, create recovery, and managed inventory, through
      `machine_state` (`lifecycle.rs`)
    - the access gate, which refuses with `SandboxStateConflict { state }`
      and sends no exec (`check_runtime`)
    - `resume` in `resumable.rs`, also through `machine_state`
  - On the branch `calummoore/instabox-sandbox-provider-egfl`, before the
    merge of 4 December 2026, `resume` mapped the machine through the
    wrappers `mapping::sandbox` and `mapping::sandbox_state`, which passed
    `Wake::No` to `sandbox_with_wake` and `sandbox_state_with_wake`. So it
    read no log and refused every suspended one-shot machine with `Failed`.
    The merge removed `sandbox_state` and `sandbox_with_wake`, and `sandbox`
    now takes the mapped state (`mapping.rs:54-59`). Now `pause`, `resume`,
    and `read_until_ready` get the state from `machine_state`
    (`lifecycle.rs:126-133`). It reads the log for a `suspending`,
    `suspended`, or `resuming` one-shot machine with its lifetime evidence
    (`wake.rs:33-47`). So `resume` refuses a one-shot machine that InstaBox
    suspended for low host memory with
    `SandboxStateConflict { state: Paused }`, and one whose log read fails
    with `Failed`.
  - Three tests pin today's results.
    `missing_or_failed_operation_log_does_not_prove_a_wake_on_use_suspend`
    expects `Failed` from the access gate for a log reply of `503` and for a
    log reply without `operations`.
    `failed_or_foreign_suspend_history_reports_a_failed_one_shot`
    (`one_shot_suspend_tests.rs:180-232`) expects `Failed` from inspection
    for a log reply of `503 host_unavailable`, `404 not_found`, or
    `403 missing_scope`, for a log of another machine, and for `operations`
    that do not decode. Before the merge of 4 December 2026, the branch
    `calummoore/instabox-shared-types-and-control-fixes-hp8m` had this test
    as `failed_suspend_history_reads_are_retryable`, which expected
    `BackendUnavailable`.
    `one_shot_and_unknown_lifetimes_only_verify_a_ready_machine` expects the
    `Failed` refusal of `resume` for a suspended one-shot machine whose log,
    which it reads once, holds no operation (`resumable_tests.rs:172-222`).
  - The user decision of 3 December 2026 on one-shot deadline evidence makes
    a one-shot machine without its lifetime evidence `Failed` with its ID.
    That check runs before any log read (`wake.rs:42-44`) and before the
    state mapping (`mapping.rs:67-69`).
  - When the call deadline ends during the same log read, the access gate
    gives a deadline result or `BackendUnavailable`. A log read that fails
    before the call deadline gives `Failed`. This includes a fast error
    reply, and a read that the control client stops after its 35-second read
    timer or its 60-second request timeout
    (`crates/sandbox-instabox/src/transport/settings.rs:32-33`). A process
    call can last up to 3600 seconds
    (`crates/sandbox-interface/src/process_stream.rs:12`), and a file call
    up to 300 seconds (`crates/sandbox-instabox/src/files/attempt.rs:15`).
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
  read saw as `suspended`. Since the merge of 4 December 2026, `resume` has
  the same fault, because it reads the log through the same rule.
- **Impact if no action:** A caller can stop its recovery, or destroy a
  healthy one-shot sandbox that InstaBox paused for low host memory, because
  one read failed or raced. That loses the processes that InstaBox kept. In
  inventory, the race window grows with each earlier log read, because the
  reads run one after the other.
- **Root question:** How does each reader report `Paused` or `Failed` for a
  one-shot sandbox only from checked wake evidence, while runtime access
  stays closed without that evidence?
- **Options:**
  - **A.** Return retryable `BackendUnavailable` from inspection, inventory,
    and recovery when the log request fails. Keep today's classification for
    a decoded reply. Effort: Small.
    - Since the merge, these three readers get their state from
      `machine_state`, as `resume` does. So a change there also reaches
      `resume`.
    - Cost: the access gate still gives `Failed`. The race between the two
      reads stays.
  - **B.** Separate unreadable evidence from a verified reason in
    `wake::read`, which every reader uses. Effort: Medium.
    - `wake::read` returns a verified wake, a verified suspend that does not
      wake, or unavailable evidence.
    - Unavailable evidence: a failed log request, an absent `operations`
      field or one with more than 20 entries, a log that names another
      machine, or a log `state` that differs from the machine read. A decoded
      list that is empty, or whose deciding entries show no suspend that
      wakes on use, is a verified suspend that does not wake. An empty list
      is a complete provider answer, and a retry can get the same answer, so
      a retryable error could fail each later call for that machine. The
      orchestrator's design call of 3 December 2026 also counts an unknown
      reason as a suspend that does not wake.
    - The access gate and `machine_state` return retryable
      `BackendUnavailable` for unavailable evidence, and runtime dispatch
      stays blocked. `machine_state` serves inspection, recovery, inventory,
      and `resume`, so B reaches all five readers. A decoded reason that does
      not wake keeps `Failed` and the typed state conflict. So `resume`
      refuses a suspended or resuming one-shot machine with the evidence
      state, such as `Paused` for a host pause, or with retryable
      `BackendUnavailable`.
    - A machine that needs no evidence, and a one-shot machine without its
      lifetime evidence, get no log read and no unavailable result
      (`wake.rs:37-44`). A machine that no log entry can wake, such as one
      with an unknown lifetime, needs no log read either (`wake.rs:85-91`).
    - On a runtime access path that may wake a machine, the access gate also
      reads the log of a suspended `IdleAutoPause` machine (`wake.rs:38`).
      With unavailable evidence, such a machine then gets
      `BackendUnavailable` instead of
      `SandboxStateConflict { state: Paused }`.
    - The check also decodes the `state` field of `MachineLogs` and compares
      it with the machine read. A resume between the two reads then gives
      unavailable evidence.
    - Make the fake add the `state` of the machine to each log reply: the
      default reply, which today holds only `machineId`, an empty
      `operations` list, and `console`, and each log that a test sets
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:16-27`).
      The empty default list then stays a verified suspend that does not
      wake, so the tests that rely on it keep their results. One is
      `inspection_maps_every_state_for_both_lifetimes`
      (`crates/sandbox-instabox/tests/instabox_control/inventory_tests.rs:26-86`),
      which expects `Failed` for one-shot `suspending`, `suspended`, and
      `resuming` rows with no log. Another is
      `one_shot_and_unknown_lifetimes_only_verify_a_ready_machine`.
    - Change the expected results of
      `missing_or_failed_operation_log_does_not_prove_a_wake_on_use_suspend`
      and `failed_or_foreign_suspend_history_reports_a_failed_one_shot` to
      `BackendUnavailable`. Add a failed log read case for inventory,
      recovery, and `resume`, and a case for a log `state` that differs from
      the machine read. The `resume` case "host suspension"
      (`crates/sandbox-instabox/tests/instabox_control/one_shot_transition_tests.rs:144-155`)
      already expects `Paused`. Update the runtime access and inspection
      bullets of the crate README, and the section Suspend And Resume where
      it needs it.
    - Cost: it changes the orchestrator's design call of 3 December 2026,
      which the merge of 4 December 2026 applies to a failed log read. One unavailable
      row fails the whole inventory call, as
      `docs/sandbox-transport-safety.md:28` requires. A later reader can
      still build "no wake" without a read, from a default value or by name.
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
  - **E.** B, and only `wake.rs` can build a value of the result type of B.
    Effort: Medium.
    - Today `Wake` derives `Default`, with `No` as its default value
      (`crates/sandbox-instabox/src/backend/wake.rs:15-19`). The type is
      `pub(super)`, so each module of `backend` can also name `Wake::No`.
    - Before the merge of 4 December 2026, the wrappers in `mapping.rs`
      named `Wake::No` and read no log. They did not use the default.
    - Remove the derive and the default value. Give the result type a
      private field, so that code outside `wake.rs` reads a value through
      methods but cannot build one. Since the merge, only `wake::read` builds
      an evidence value.
    - Cost: one small type change more than B. Since the merge, E needs no
      other work than B.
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
- **Wider fix:** E. A later reader gets an evidence value only from
  `wake::read`, so it cannot get "no wake" without a read, from a default
  value or by name. B reaches all five readers of today through
  `wake::read`, but a later reader can still build "no wake" without a
  read.
- **Previous examples:** Commit `e4fe057` fixed a neighbouring false `Failed`
  for a machine that InstaBox was still suspending for memory pressure. Its
  message records the risk that a consumer destroys a machine that wakes on
  use. On 3 December 2026 the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m` built a second
  rule for the same state in commit `b6cb0f4`. In that rule, a failed log
  read gave retryable `BackendUnavailable` in inspection, inventory,
  recovery, and `resume`, by a design call of that day: "`Failed` makes the
  caller destroy a machine that may be healthy". That call read an
  "unreadable trigger" as a list that was read but holds no usable trigger.
  The merge commit `4d3acae` of 4 December 2026 removed that rule and kept
  `wake.rs`, so this item stays open.
- **Related:**
  - `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`: the
    same inventory loop and `wake::read`. Its work waits for the answer of
    this item. Its concurrent reads must pass on the evidence error of B or
    E, and a read that its deadline stops must never become `Wake::No`.
  - `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md`: the
    same code, `backend/wake.rs`. That item decides whether `idle` wakes a
    one-shot machine, and this item decides the result of unreadable
    evidence. Neither item waits for the other.
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: the
    same access gate. If file reads get the ready-only policy, their refusal
    takes its state from the evidence result that this item chooses. The
    ready-only policy of read-only exec, which review round 2 added, does the
    same. Neither item waits for the other.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: a
    weaker link, the same file, `resumable.rs`. Its fix changes `pause` and
    `resume`. Options A, B, and E here change the result that `resume` gets
    from `machine_state` (`resumable.rs:78`) when its log read fails. The
    changes do not conflict.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: the same
    lifetime check, `has_lifetime_evidence`, which runs before the log read
    (`wake.rs:42-44`), and the same test,
    `one_shot_and_unknown_lifetimes_only_verify_a_ready_machine`. Its option
    C makes an unknown lifetime fail that check. B and E keep the check
    before any evidence result, so such a machine stays `Failed` with no log
    read. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`:
    the same access gate. That item states the result of each port-ingress
    failure. Port ingress uses the access path that may wake a machine, so B
    and E here change its result for an idle-suspended machine with
    unavailable evidence, from `SandboxStateConflict { state: Paused }` to
    `BackendUnavailable`. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: a weaker link,
    the same value. Option B there carries the `wakes` value of
    `check_runtime` into each terminal call, and that value comes from
    `wake::read`, whose result for an unreadable log this item changes.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: the same
    function, `sandbox_state_with_wake`. An expired one-shot machine reads as
    `Destroying` before the wake rule applies. Keep that check first. Neither
    item waits for the other.
- **Recommendation:** E. The first recommendation was B. Since the merge of
  4 December 2026, B also removes an unproven `Failed` from all five readers,
  `resume` included, so E adds only a result type that only `wake.rs` can
  build. E stays the recommendation, because that type keeps a later reader
  from building "no wake" without a read, for one small type change. It
  keeps `Failed` for a decoded reason that does not wake.
- **Decision:** Cal decided on 5 December 2026 to apply option E, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because E adds a result at the boundary that no
  requirement covers, and it changes the orchestrator's design call of
  3 December 2026, which the merge of 4 December 2026 applies to a failed log
  read. E
  replaces a returned state with a retryable error in inspection,
  inventory, recovery, and `resume`.
