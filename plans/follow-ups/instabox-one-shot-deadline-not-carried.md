# InstaBox calls ignore the one-shot deletion deadline

- **Severity:** High. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 55
  and its finding check. The final call fixed the admission case in the
  branch with option A, and split off this wider fix, option B. Options D
  and E come from the check.
- **Location:** `crates/sandbox-instabox/src/backend/access_gate.rs`
  (`RuntimeAccess`, `open_runtime`, and `check_runtime`),
  `crates/sandbox-instabox/src/backend/mapping.rs`
  (`sandbox_state_with_wake`, `one_shot_expired`, and
  `deadline_within_lifetime`), `crates/sandbox-instabox/src/backend/clock.rs`
  (`InstaboxClock`), the callers of `open_runtime`:
  `crates/sandbox-instabox/src/process/execution.rs:62`,
  `crates/sandbox-instabox/src/files/attempt.rs` (`prepare`),
  `crates/sandbox-instabox/src/terminal/attempt.rs:51`,
  `crates/sandbox-instabox/src/backend/ingress/mod.rs:33`, and
  `crates/sandbox-instabox/src/backend/image_scrub.rs:133`, and
  `docs/instabox-adapter.md:124-155` (section Lifetimes).
- **Reason:** The fix carries one deadline through every InstaBox runtime
  capability and changes the budget of each one, which is wider than the
  admission fix of the branch that found it.

- **Terms:**
  - **`deleteAt`:** the deletion deadline that InstaBox reports for a
    machine. A one-shot create sends `deleteAfterSeconds`, and InstaBox
    deletes the machine at that deadline in any state.
  - **Runtime admission:** `open_runtime` in `access_gate.rs`. It reads the
    machine, checks its lifetime evidence and state, and returns
    `RuntimeAccess` before the first runtime request of a call.
  - **Capability budget:** the deadline that one runtime call gives its
    own work, for example the 300-second `FILE_BUDGET` of a file call.
- **Background:**
  - InstaBox queues deletion at `deleteAt` after any active provider
    operation finishes. A machine can still read as running while the
    deletion waits
    (<https://instabox.sh/docs/api-reference/openapi.yaml>).
  - The lifetime evidence check, `has_lifetime_evidence` in `mapping.rs`,
    requires a `deleteAt` no later than `createdAt` plus the maximum
    lifetime plus 60 seconds (`deadline_within_lifetime`). It never compares
    `deleteAt` with the current time.
  - The admission fix, option A, landed on 5 December 2026 in the branch
    that found this problem:
    - `InstaboxClock` (`clock.rs`) is a testable wall clock. The backend
      uses `SystemClock` unless a caller sets another clock.
    - `sandbox_state_with_wake` reports a one-shot machine whose `deleteAt`
      has passed as `Destroying`, and keeps its machine ID for cleanup.
      The check is not in `has_lifetime_evidence`, because recovery
      adoption also calls that function. An expired machine must stay an
      adopted candidate in recovery, not a conflicting one.
    - The wake read sends no log request for an expired machine, so an
      expired suspended machine does not wake on use.
    - So inspection and managed inventory report an expired one-shot
      machine as `Destroying`, recovery adopts it as `Destroying`, and
      runtime admission refuses it with `SandboxStateConflict`.
  - Admission checks the deadline only once, at the start of a call. Each
    call then runs under its own capability budget, which does not know
    `deleteAt`. `RuntimeAccess` carries the machine, the controller account,
    and the lifetime, but no deadline. The budgets are:
    - process calls: up to 300 seconds for a collected or read-only call
      (`PROCESS_RUN_MAX_DEADLINE`,
      `crates/sandbox-interface/src/process_run.rs:20`), and up to 3,600
      seconds for a stream (`PROCESS_STREAM_MAX_DEADLINE`,
      `crates/sandbox-interface/src/process_stream.rs:12`)
    - file calls: `FILE_BUDGET`, 300 seconds
      (`crates/sandbox-instabox/src/files/attempt.rs`)
    - terminal calls: `COMMAND_BUDGET`, 45 seconds
      (`crates/sandbox-instabox/src/terminal/attempt.rs:32`), and
      `RESTORE_BUDGET`, 300 seconds
      (`crates/sandbox-instabox/src/terminal/operations.rs:21`)
    - screens: `ENSURE_TIMEOUT`, 300 seconds, and a resize of at most 18
      seconds, the 15-second `COMMAND_TIMEOUT` plus the 3-second
      `TERMINATION_ALLOWANCE`
      (`crates/sandbox-instabox/src/backend/screens.rs:28-30`)
    - port ingress: `CALL_BUDGET`, 60 seconds
      (`crates/sandbox-instabox/src/backend/ingress/mod.rs:20`)
    - image scrub: `SCRUB_TIMEOUT`, 300 seconds
      (`crates/sandbox-instabox/src/backend/image_scrub.rs:25`)
  - All options compare `deleteAt` with the local wall clock, because
    InstaBox gives no server-time field. A clock that runs ahead reports
    `Destroying` early, which is the safe direction. A small margin can
    cover a clock that runs behind.
  - The one-shot test fixtures use `deleteAt` values in the past, for
    example `2026-12-01T12:02:00Z` in
    `crates/sandbox-instabox/tests/instabox_control/support/one_shot.rs:15`.
    Tests of a new deadline rule need the fixed clock of `InstaboxClock`.
  - Agent37 already does what option B asks. Its admission caps the call
    deadline at the one-shot end and returns it in `Access.deadline`
    (`crates/sandbox-agent37/src/backend/access.rs:111-131`). Its file,
    terminal, and ingress calls then run under that capped deadline
    (`crates/sandbox-agent37/src/backend/files.rs:97-115`,
    `terminals.rs:113`, and `ingress.rs:46` in the same folder). It also
    maps an expired instance before any other state
    (`crates/sandbox-agent37/src/backend/mapping.rs:114-117`).
- **Problem:** A call admitted just before `deleteAt` keeps its full
  capability budget after the deadline. A stream admitted ten minutes
  before the deadline can run for up to an hour on a machine whose deletion
  is due.
- **Impact if no action:** Work that starts before the deadline runs into
  the provider deletion. The deletion cuts it, and the caller gets a
  transport failure or `BackendUnavailable` instead of a clear end at the
  deadline.
- **Root question:** How does one InstaBox one-shot deadline govern both
  the admission and the execution of every runtime call?
- **Options:**
  - **B.** Carry the validated `deleteAt` from the provider read through
    state mapping and `RuntimeAccess` into every one-shot runtime call. Cap
    each capability budget at that deadline. This reaches every runtime
    capability and its tests. Effort: Large.
  - **C.** Use a provider-enforced expiry that refuses new work at the
    deadline while deletion waits. This needs a provider guarantee beyond
    queued deletion. Effort: Large.
  - **D.** In `open_runtime`, refuse a call whose own deadline is later than
    `deleteAt`, or reduce the admission deadline to `deleteAt`. Do not pass
    the reduced deadline on to execution. This guards dispatch without a
    change to each capability budget. Execution
    that starts before the deadline is still not capped, and a stream that
    reconnects after admission outlives the check. Effort: Medium.
  - **E.** Add a shared clock trait and a one-shot expiry rule to
    `sandbox-interface`. An expired one-shot maps to `Destroying` before
    any other state mapping. Move Agent37 and InstaBox to the shared rule,
    and check E2B and Boat against it. This changes the shared API and four
    adapters. A future adapter then cannot leave out the check. Effort:
    Large.
- **Left out:**
  - Option A of the finding, the expiry check in state mapping. It is done.
  - Check only that a deletion timestamp exists. Work stays eligible after
    that timestamp.
  - Change nothing. Admitted work keeps running into the deletion.
- **Wider fix:** B within InstaBox. E is the form of the same class across
  adapters. Weigh it when B is planned.
- **Previous examples:** Agent37 checks expiry before it maps the provider
  state, and carries the capped deadline into execution
  (`crates/sandbox-agent37/src/backend/mapping.rs:114-117`,
  `crates/sandbox-agent37/src/backend/access.rs:111-131`).
- **Related:**
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: the same
    function, `has_lifetime_evidence` in `mapping.rs`. That item decides
    which state a machine with no complete lifetime reports. This item
    caps calls on a machine with a known one-shot deadline. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md`: the
    same function, `sandbox_state_with_wake`, and the wake read. Whichever
    change lands second keeps the expiry check that runs before the wake
    read. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: the same code,
    `RuntimeAccess`, `check_runtime`, and the terminal `COMMAND_BUDGET`,
    which B caps. Whichever change lands second keeps the other. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md` and
    `plans/follow-ups/instabox-failed-resume-unchecked-live.md`: the same
    function, `sandbox_state_with_wake`. Keep the expiry check before the
    wake rule. Neither item waits for the other.
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: the same
    functions, `open_runtime` and `check_runtime`. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`,
    `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`, and
    `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`:
    weaker links, the budgets of process, wake-evidence, and port-ingress
    calls that B caps. Neither item waits for the other.
  - `plans/follow-ups/agent37-one-shot-deadline-contract.md`: option E here
    adds a shared expiry rule. That item adds a shared rule for adapters
    that end one-shot work at the deadline themselves. Write both rules in
    one change if both are chosen. Neither item waits for the other.
- **Recommendation:** B. One deadline then governs admission and execution
  in every InstaBox capability, which D does not reach. E best protects
  future adapters.
- **Action:** fix after merge, apply B, because carrying the deadline
  through execution reaches several capability budgets and their tests. B
  changes only InstaBox code. E is not applied without the user, because it
  adds a shared rule and a shared API to four adapters.
