# InstaBox pause retries after a concurrent stop

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 14.
- **Location:** `crates/sandbox-instabox/src/control/transition.rs:71-106`
  (`dispatch`), `crates/sandbox-instabox/src/control/polling.rs:20-35`
  (`wait_for_conflict`), `crates/sandbox-instabox/src/backend/resumable.rs:43-98`
  (`pause` and `resume`), and the tests
  `transition_conflict_waits_for_terminal_then_sends_one_fresh_post` and
  `a_second_transition_conflict_does_not_dispatch_again` in
  `crates/sandbox-instabox/tests/instabox_control/resumable_conflict_tests.rs:12-110`.
- **Reason:** The defect needs a stop that starts between the read and the
  suspend, and a fresh pause call already reports the settled state.

- **Terms:**
  - **`operation_conflict`:** the InstaBox `409` error code for a machine
    with another active operation. Its `operationId` names that operation.
    It has no `operationId` when the transition is not allowed.
  - **`SandboxStateConflict`:** the shared error that tells a caller which
    sandbox state prevents the requested action.
  - **Transition:** a suspend or a resume request of the InstaBox control
    client.
- **Background:** Pause reads the machine and sends one
  `POST /v1/machines/{id}/suspend` only when the machine is ready
  (`backend/resumable.rs:48-63`). Resume reads the machine and sends one
  `POST /v1/machines/{id}/resume` only when it is suspended (`:77-96`). For a
  `409 operation_conflict` that names an operation, the control client's
  `dispatch` waits until that operation ends and then sends the same
  transition once more (`control/transition.rs:88-95`,
  `control/polling.rs:20-35`). For a resume, `resume_refusal` then maps
  `machine_cooldown` and the shared start refusals
  (`control/transition.rs:96-101`). Every other
  non-`202` reply goes through `acknowledgment::mutation_status`, which maps
  `409` to `InvalidRequest`, and the backend reports that as
  `Error::Internal`.
- **Problem:** A stop can start after the ready read. The first suspend then
  gets `409 operation_conflict` with the ID of the stop. After the stop ends,
  `dispatch` sends suspend again to the stopped machine. The second `409`
  becomes `InvalidRequest`, so pause returns `Error::Internal` in place of
  `SandboxStateConflict` with the new state. A `409 operation_conflict`
  without an operation ID gives `Error::Internal` on the first dispatch too.
- **Impact if no action:** The caller gets an extra failed request and an
  internal error, and it loses the state that explains why the pause failed.
- **Root question:** When another operation changes the machine after pause
  or resume read it, how does the call decide from the new state and return
  that state as a typed result?
- **Options:**
  - **A.** After the conflicting operation ends, read the machine and return
    its state when it cannot suspend. Cost: it repeats part of the first
    state check. Effort: Small.
  - **B.** Make the conflict wait return control to the backend state check,
    and use that check for the first dispatch and the one retry. Test a stop
    that ends between the two dispatches. Cost: a `409 operation_conflict`
    without an operation ID still gives `Error::Internal`. Effort: Medium.
  - **C.** B for every transition refusal. The control methods send one
    transition and return each `409 operation_conflict` as a typed conflict.
    The backend owns the loop: it waits for a named operation, reads the
    machine, and runs its first-read decision again, with at most two
    dispatches inside the existing budgets (120 seconds for pause, 180
    seconds for resume). Add regression tests for a stop that ends between
    the dispatches and for a stored `stopped` machine behind a one-time
    `running` read. Two tests change their expected values on purpose:
    `a_second_transition_conflict_does_not_dispatch_again` pins
    `Error::Internal` with `InvalidRequest` and gets the typed state
    conflict, and `transition_conflict_waits_for_terminal_then_sends_one_fresh_post`
    pins a request list with no machine read between the dispatches. Cost:
    it changes the public control API, which only the backend
    (`backend/resumable.rs:60`, `:88`) and the tests of this crate use.
    Effort: Medium.
  - **D.** A new adapter error for each `409 operation_conflict` that the
    control client does not wait for. Pause and resume answer it with one
    read. Cost: the second dispatch after a conflict wait still decides
    without a fresh read. Effort: Small.
  - **E.** Drop the conflict wait, and return the conflict after one read.
    Cost: a pause during a short operation fails where it succeeds today.
    Effort: Small.
- **Left out:** A conditional suspend needs a provider feature that the API
  does not have. A mapping of a transition `409` to `BackendUnavailable`
  gives no state. A decision from the type of the conflicting operation
  guesses the end state.
- **Wider fix:** C, because one backend loop then decides from a fresh read
  before each mutation.
- **Previous examples:** The pause path already waits until a `suspending`
  read settles before it reports a completed pause
  (`backend/resumable.rs:104-124`, tests in
  `tests/instabox_control/pause_settlement_tests.rs`). The existing conflict
  test `transition_conflict_waits_for_terminal_then_sends_one_fresh_post`
  uses a create that leaves the machine in the same state, so it does not
  reach this case.
- **Related:** A refused resume and a failed resume operation already map
  through `crates/sandbox-instabox/src/control/refusal.rs`.
  `machine_cooldown` gives `RateLimited`, or `AbuseLock` with an `abuse_`
  reason, and the shared start refusals apply too. A failed operation with
  `restore_failed` gives a state conflict with the `Failed` state, and the
  adapter sends no `start` after it (`control/transition.rs:108-123`). C
  must keep these mappings on each dispatch.
  `plans/follow-ups/instabox-refusals-ignore-reason.md` changes the
  `start_refusal` mapping that resume also uses, so C must keep that change
  too. `InstaboxSandboxBackend::machine_state` reports a one-shot machine
  without its lifetime evidence as `Failed`, and the first-read decision of
  C runs it again (`backend/resumable.rs:52`, `:78`).
  `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`
  gives the other paths that read wake evidence a call budget, as pause and
  resume have here. C runs its first-read decision again only after a
  `409` conflict on a dispatch, which a one-shot machine never reaches, so
  the two changes do not conflict.
  `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md` changes
  the same code and shares the wider fix: one backend wait for each named
  operation, which also serves a resume call that joins another call's
  resume. The options conflict: C here must not send the resume again after
  a named resume operation fails. Build both together.
  `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md` changes the
  evidence rule of `mapping::has_lifetime_evidence`, which the first-read
  decision of C runs again through `machine_state`. The changes do not
  conflict.
  `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`, a
  weaker link, changes the result of `machine_state` when a log read fails,
  and the first-read decision of C uses that result. The changes do not
  conflict.
- **Recommendation:** C. It also covers the conflict without an operation
  ID, and it puts each mutation decision after a fresh read.
- **Action:** fix after merge, apply C, because the defect needs a stop that
  starts between the read and the suspend, and a fresh pause call reports
  the settled state.
