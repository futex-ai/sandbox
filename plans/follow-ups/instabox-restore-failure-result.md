# InstaBox restore failure promises retry timing

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 19.
- **Location:** `docs/instabox-adapter.md:204-205` (Pause And Resume, the
  sentence "`restore_failed` and `machine_cooldown` map to typed errors that
  keep any supplied retry timing."), its status line at `:3-13`,
  `crates/sandbox-instabox/src/control/transition.rs:109-135` (`completed`
  and `resume_refusal`), and `crates/sandbox-instabox/src/backend/mapping.rs:29-31`
  (`RestoreFailed` to `SandboxStateConflict`).
- **Reason:** The recommended text narrows an explicit guarantee of the
  protocol doc, and no recorded user decision covers the change.

- **Terms:**
  - **`restore_failed`:** the InstaBox error code of a resume operation that
    could not restore the memory of a suspended machine. The machine stays
    stopped and keeps its files.
  - **`machine_cooldown`:** the InstaBox `409` refusal of a start or a resume
    while the machine rests after its maximum runtime or an abuse lock. It
    gives `retryAfterSeconds` and a `Retry-After` header.
  - **`SandboxStateConflict`:** the shared error that tells a caller which
    sandbox state prevents the requested action. It has no retry timing.
- **Background:** A resume sends `POST /v1/machines/{id}/resume` and waits for
  its operation. A `409 machine_cooldown` reply becomes a temporary start
  refusal with the reason `RateLimited` and the supplied retry timing
  (`control/transition.rs:123-135`). A resume operation that fails with
  `restore_failed` becomes the adapter error `RestoreFailed`
  (`:109-121`), which the backend maps to `SandboxStateConflict` with the
  state `Failed` (`backend/mapping.rs:29-31`). The test
  `resume_restore_failure_reports_failed_state` in
  `crates/sandbox-instabox/tests/instabox_control/resumable_error_tests.rs`
  pins that result. The InstaBox OpenAPI document of 1 December 2026
  (`https://instabox.sh/docs/api-reference/openapi.yaml`) lists the codes
  that carry retry timing, and `restore_failed` is not one of them. It
  documents `restore_failed` as an operation error after which the machine
  is stopped with its files kept. Two other places of the protocol doc
  describe a second case: a resume that cannot restore memory boots the
  machine fresh with its files, reports `processesPreserved: false`, and
  still succeeds (`docs/instabox-adapter.md:27`, Remaining Gaps, and
  `:201-204`).
- **Problem:** The protocol doc promises that `restore_failed` keeps any
  supplied retry timing. The mapping discards the provider error fields, and
  the shared state conflict has no timing field. The status line of
  `docs/instabox-adapter.md` names this gap and the current result.
- **Screenshot:** The rendered InstaBox adapter contract showed the Pause And
  Resume sentence "`restore_failed` and `machine_cooldown` map to typed
  errors that keep any supplied retry timing." in a box.
- **Impact if no action:** A caller can wait for retry timing that a restore
  failure never gives.
- **Root question:** What does a resume give the caller when InstaBox cannot
  restore memory and leaves the machine stopped with its files, and how does
  the protocol doc state that result?
- **Options:**
  - **A.** Replace the sentence with two rules that agree with the
    fresh-boot case: a resume that InstaBox refuses before it runs gives a
    typed start refusal that keeps any supplied retry timing,
    `machine_cooldown` included; a resume whose operation ends in
    `restore_failed` gives a state conflict with the `Failed` state, and the
    machine keeps its files. A resume that boots fresh still succeeds.
    Remove the status-line entry. Cost: the protocol guarantee becomes
    narrower, and only the primary branch may edit the doc body.
    Effort: Small.
  - **B.** Add retry timing to the shared state conflict and keep it when
    the provider supplies it. Cost: a change of the shared error shape in
    `crates/sandbox-interface` for timing that InstaBox does not send.
    Effort: Large.
  - **C.** Bring the machine back with a fresh start. After a resume
    operation fails with `restore_failed`, read the machine. When it is
    `stopped`, send one `POST /v1/machines/{id}/start` with a fresh
    `Idempotency-Key` and `{"vault": false}`, wait for that operation, and
    read until the machine is ready inside the 180-second resume budget. The
    resume then succeeds with a fresh boot and the files, as a resume with
    `processesPreserved: false` does. A refusal of the start maps through the
    existing resume refusal function. Cost: a new mutation and route,
    fake-server work, new regression tests, and new behaviour at the
    boundary. Effort: Medium.
- **Left out:** A start refusal for `restore_failed` breaks the shared rule
  that a temporary start refusal confirms that the refused start did not run
  (`docs/sandbox-contract.md:74-76`); this resume ran and lost the
  processes. Deleting the restore-failure clause gives the caller no result;
  A is better. A new shared resume-failure variant changes the requirement
  as A does and gives the caller no new next step.
- **Wider fix:** None, because the `documentation` skill already requires
  the contract and the error behaviour to agree.
- **Previous examples:** Boat states its resume state conflicts without
  timing (`docs/boat-runtime.md:117-118`,
  `crates/sandbox-boat/src/backend/resumable.rs:98-101`).
  `plans/follow-ups/backend-unavailable-doc-names-only-outage.md` records
  another mismatch between the documented meaning of an error and its
  results.
- **Related:**
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: its
    fresh state check is the check that the `start` of option C must use.
  - `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md` asks the
    result of the other failed resume operations in the same function.
  - `plans/follow-ups/instabox-refusals-ignore-reason.md` changes the
    `machine_cooldown` half of the same sentence and `resume_refusal`; the
    two texts must agree.
  - `docs/instabox-adapter.md` has 310 lines, past the 250-line target of
    the `documentation` skill, so the first change that edits its body
    splits it into linked pages. The effort grades leave that split out.
    These items also change that doc:
    `plans/follow-ups/instabox-size-selection-unspecified.md`,
    `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
    `plans/follow-ups/instabox-refusals-ignore-reason.md`,
    `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
    `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`,
    `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`,
    and `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** A. The code, its test, and the OpenAPI document already
  agree with it, and Boat states its resume conflicts the same way. Use C
  when the user wants a resume to bring back a machine that InstaBox left
  stopped with its files.
- **Action:** ask the user, because A narrows an explicit guarantee of the
  protocol doc, and no recorded user decision covers the change.
- **Done when:** The status line of `docs/instabox-adapter.md` no longer
  names retry timing for a resume whose memory restore fails.
