# InstaBox one-shot idle suspend reads Failed

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`: review round 1
  finding 52 and the merge of the primary branch.
- **Location:** `crates/sandbox-instabox/src/backend/wake.rs:73-92`
  (`wakes`, with the `idle` rule at `:89`),
  `crates/sandbox-instabox/src/backend/mapping.rs:62-97`
  (`sandbox_state_with_wake`), the tests
  `stopped_or_non_waking_one_shot_fails_without_exec`
  (`crates/sandbox-instabox/tests/instabox_control/runtime_access_tests.rs:169`),
  `managed_inventory_reports_an_idle_suspended_one_shot_as_failed`
  (`crates/sandbox-instabox/tests/instabox_control/one_shot_transition_tests.rs:20`),
  and `one_shot_inspection_uses_the_latest_operation_for_wake_evidence`
  (`crates/sandbox-instabox/tests/instabox_control/one_shot_suspend_tests.rs:18`),
  `docs/instabox-runtime.md:95-115`, section Suspend And Resume, and
  `crates/sandbox-instabox/README.md:104-118`.
- **Reason:** The owner's brief and the orchestrator's design call of
  3 December 2026 count `idle` as a suspend that wakes, while `docs/instabox-runtime.md` and the tested code
  give `Failed`.

- **Terms:**
  - **Suspend trigger:** the `trigger` field of an InstaBox operation, such
    as `memory_pressure` or `idle`, which InstaBox sets when it starts the
    operation itself.
  - **Wake on use:** InstaBox resumes a suspended machine when a runtime
    request reaches it, and the processes and the deadline stay.
  - **One-shot machine:** an InstaBox machine with the shared one-shot
    lifetime, which keeps its original deletion deadline, and which an
    adapter never pauses, resumes, or wakes.
  - **Lifetime evidence:** the provider settings that a one-shot machine
    must report: `autoSuspendAfterSeconds: null`, `maxRunMinutes: -1`, and a
    `deleteAt` within its maximum lifetime.
  - **Host-pause decision:** the user decision of 3 December 2026 that a
    provider may suspend a one-shot sandbox for host reasons and wake it on
    use.
- **Background:**
  - The owner's brief of 3 December 2026 for this branch said: "InstaBox
    inspection maps a one-shot machine that InstaBox suspended for
    `memory_pressure` or `idle` (read from the `trigger` of the machine's
    last operation) to `Paused`, and any other suspend or stop of a one-shot
    machine, or an unknown trigger, to `Failed`."
  - The host-pause decision is recorded in the deleted InstaBox adapter
    plan
    (<https://github.com/futex-ai/sandbox/blob/f87375d3ebf3d51b680fc1067555c71bc83d7fd7/plans/instabox-adapter.md#L105-L111>).
    The rule in force is in `docs/sandbox-contract.md`, section Sandbox Lifetimes, and in
    `docs/instabox-runtime.md`, section Suspend And Resume. The decision
    says that "a provider may suspend one for host reasons and wake it on use
    when the processes and the original deadline stay", and: "InstaBox
    reports a memory-pressure pause as `Paused` and a pause that does not
    wake as `Failed`." It does not name `idle`.
  - A design call of the orchestrator of the same day
    (<https://github.com/futex-ai/sandbox/blob/f87375d3ebf3d51b680fc1067555c71bc83d7fd7/plans/instabox-adapter.md#L338-L342>)
    says: "Only `memory_pressure` and `idle` count as a suspend that wakes on
    use." Commit `b6cb0f4` of 3 December 2026 built that rule on this
    branch: an `idle` suspend of a one-shot machine gave `Paused`. The merged
    code does not follow this
    call for `idle`. So under option A the call no longer holds. The plan
    that recorded the call is deleted, so option A edits no plan.
    `docs/instabox-runtime.md` and the crate README already state the rule
    of option A.
  - The branch `calummoore/instabox-sandbox-provider-egfl` built the same
    state in its runtime base milestone, with the rule in `backend/wake.rs`.
    On 4 December 2026 the merge commit `4d3acae` kept that rule and removed
    the rule of commit `b6cb0f4`, by a call of the orchestrator: the
    InstaBox adapter plan gave the feature to that milestone, its rule is
    merged and tested, and it matches `docs/instabox-runtime.md` and the text
    of the host-pause decision.
  - Under the kept rule, `idle` wakes only an `IdleAutoPause` machine
    (`wake.rs:89`), while `memory_pressure` wakes a machine with any complete
    lifetime (`wake.rs:86-88`). So a one-shot machine that InstaBox
    suspended with the trigger `idle` reads `Failed` in inspection, managed
    inventory, recovery, and resume, and the runtime access gate refuses it
    with `SandboxStateConflict { state: Failed }` and sends no exec. Three
    tests pin this: the access gate case of `("suspended", Some("idle"))`
    (`runtime_access_tests.rs:173`), the inventory test at
    `one_shot_transition_tests.rs:20`, and the inspection case "idle"
    (`one_shot_suspend_tests.rs:37-42`).
  - The resume case "resume after an idle suspend"
    (`one_shot_transition_tests.rs:156-162`) also expects `Failed`, because
    its log has no newer `resume` with the trigger `request`
    (`wake.rs:57-66`). It stays `Failed` under B. Before the merge it
    expected `Creating`.
  - `docs/instabox-runtime.md`, section Suspend And Resume, names only low
    host memory for a one-shot machine (`:95-102`), and its runtime access
    paragraph wakes "a machine that it suspended for idleness, and a
    one-shot machine that it suspended for low host memory" (`:104-115`).
    The crate README says the same (`crates/sandbox-instabox/README.md:104-118`).
  - The adapter creates a one-shot machine with
    `autoSuspendAfterSeconds: 0`, which turns idle suspend off
    (`crates/sandbox-instabox/src/backend/validation.rs:53-57`). A read of
    such a machine shows `null`, and the adapter requires
    `autoSuspendAfterSeconds: null` on every read (`mapping.rs:100-112`).
    So InstaBox idle-suspends a valid one-shot machine only after an outside
    change of that setting or a provider fault.
  - The InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that use
    requests may resume a sandbox paused for idleness, and of
    `memory_pressure`: "the next use wakes it, as after `idle`".
- **Problem:** A one-shot machine that InstaBox suspended with the trigger
  `idle` reads `Failed`, while the owner's brief for this branch asked for
  `Paused`. The merge of 4 December 2026 changed the result of this branch
  from `Paused` to `Failed`.
- **Impact if no action:** If the brief is right, a consumer destroys a
  one-shot machine that the next use could wake, and it loses the processes
  that InstaBox kept. If the doc and the tested code are right, nothing is
  wrong.
- **Root question:** What does a one-shot machine that InstaBox suspended
  with the trigger `idle` report?
- **Options:**
  - **A.** Keep `Failed`, the code of today. It matches the doc of today,
    and the host-pause decision speaks of a suspend "for host reasons". It
    fails closed when the provider breaks the one-shot settings. Cost: a
    consumer then destroys a machine that could wake. The design call
    (<https://github.com/futex-ai/sandbox/blob/f87375d3ebf3d51b680fc1067555c71bc83d7fd7/plans/instabox-adapter.md#L338-L342>)
    then no longer holds. The plan that recorded it is deleted, so no plan
    changes. `docs/instabox-runtime.md` and the crate
    README already state this rule. Effort: Small.
  - **B.** Report `Paused`, as for `memory_pressure`, as the brief said.
    Change `wakes` in `backend/wake.rs`, its tests, the section Suspend And
    Resume of `docs/instabox-runtime.md`, and the crate README. Cost: the
    runtime access gate then also lets a call wake such a machine, although
    InstaBox suspended it against its one-shot settings. Effort: Small.
- **Left out:**
  - `Paused` in inspection while the access gate refuses the machine: the
    state would promise a wake that the gate does not allow.
  - A wake by the adapter: the shared contract forbids an adapter to wake a
    one-shot sandbox.
  - A separate result for a one-shot machine without its lifetime evidence:
    such a machine is already `Failed` before any log read, by the user
    decision of 3 December 2026 on one-shot deadline evidence.
- **Wider fix:** None. One rule, `wakes` in `backend/wake.rs`, decides for
  every reader, so the answer changes one place.
- **Previous examples:** Commit `b6cb0f4` of 3 December 2026 built the state
  part of B on this branch, which had no runtime access gate then. The merge
  commit `4d3acae` of 4 December 2026 removed it.
- **Related:**
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: the
    same code, `backend/wake.rs`. That item decides the result of unreadable
    evidence, and this item decides whether `idle` wakes a one-shot machine.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`: the
    same wake rule. A change of the evidence source there keeps the trigger
    set that this item settles.
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: a weaker
    link, the same `WakeOnUse` gate rule and the same paragraph of
    `docs/instabox-runtime.md`. Under B here, a file read that passes
    `WakeOnUse` also wakes a one-shot machine that InstaBox suspended for
    `idle`, unless that item moves file reads to `ReadyOnly`. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`: the
    same access check. That item states the result of each port-ingress
    failure. Under B here, port ingress gives retryable `BackendUnavailable`
    for a one-shot machine that InstaBox suspended for `idle`, instead of
    `SandboxStateConflict { state: Failed }`. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: a weaker link,
    the same rule. `wakes` in `backend/wake.rs` decides which suspended
    machines the access gate admits. Option B there gives each admitted call
    on a suspended machine a wake allowance, so a change of `wakes` here
    also changes which calls get it. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: the same
    function, `sandbox_state_with_wake`, and the wake read. An expired
    one-shot machine reads as `Destroying` before the wake rule applies.
    Whichever change lands second keeps that expiry check. Neither item waits
    for the other.
- **Recommendation:** A. It keeps the code and the doc of today, and it
  needs no code change. The host-pause decision speaks of a suspend "for
  host reasons", while an `idle` suspend of a one-shot machine means that
  the provider did not keep the `autoSuspendAfterSeconds: 0` of the create.
- **Decision:** Cal decided on 5 December 2026 to apply option A, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because the owner's brief and the
  orchestrator's design call of 3 December 2026 count `idle` as a suspend
  that wakes, and `docs/instabox-runtime.md`
  and the tested code give `Failed`.
