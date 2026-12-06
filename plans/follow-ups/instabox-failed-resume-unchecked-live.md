# InstaBox failed resume operation unchecked live

- **Severity:** Low. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Post-merge task.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, the live run of the InstaBox
  adapter.
- **Location:** `crates/sandbox-instabox/src/control/transition.rs:108-123`
  (`completed`), `crates/sandbox-instabox/src/control/refusal.rs:80-98`
  (`failed_resume_refusal`), `crates/sandbox-instabox/src/backend/mapping.rs:62-106`
  (`sandbox_state_with_wake` and `is_starting`),
  `crates/sandbox-instabox/tests/instabox_control/support/resumable.rs:95-117`
  (`observe`), and `docs/instabox-runtime.md:85-93`.
- **Reason:** No live test makes an accepted resume operation fail, and the
  failures that a run could cause without a provider fault, such as a
  billing, plan, or quota refusal, need a changed account and add cost.

- **Terms:**
  - **Resume operation:** the InstaBox record of one accepted
    `POST /v1/machines/{id}/resume`, which ends `succeeded`, or `failed` with
    an `error` object.
  - **`restore_failed`:** the operation error code for a resume that ran but
    could not restore the machine.
  - **Live run:** a run of the ignored `live-instabox` tests against the real
    InstaBox API, which can cost money.
  - **Fake server:** the local TLS server of the default tests, which acts out
    the InstaBox API from the adapter's exact requests.
- **Background:**
  - `docs/instabox-runtime.md:85-93` requires this. When an accepted resume
    operation fails, its error gets the same mapping as an immediate refusal,
    with the HTTP status that the InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) gives its code.
    `restore_failed` comes first and gives `SandboxStateConflict` with the
    `Failed` state, and the machine keeps its files.
  - `completed` (`control/transition.rs:108-123`) applies this rule. It maps
    `restore_failed` to the adapter error `RestoreFailed`, which the backend
    returns as the `Failed` state conflict. It maps each code that
    `failed_resume_refusal` (`control/refusal.rs:80-98`) lists to the typed
    start refusal of an immediate refusal: billing, plan, cooldown, rate,
    quota, capacity, and template codes. A temporary refusal keeps the retry
    timing of the error body, and a billing or plan refusal has no timing.
    Every other failed operation gives retryable `BackendUnavailable`
    (`control/transition.rs:122`).
  - The operation error decodes as `InstaboxProviderError`
    (`crates/sandbox-instabox/src/control/payload.rs:12-23`, used by
    `crates/sandbox-instabox/src/control/operation.rs:27`). `code` and
    `retryable` are required, and `reason`, `retryAfterSeconds`, and
    `operationId` are optional. So an error without `retryable` fails the
    decode of the whole operation.
  - The fake-server tests pin each mapping:
    `resume_restore_failure_reports_failed_state`,
    `resume_uses_the_shared_start_refusal_classifier`, and
    `resume_cooldown_keeps_body_or_header_retry_timing`, all in
    `crates/sandbox-instabox/tests/instabox_control/resumable_error_tests.rs`.
    The fake decides the machine state after a failure by itself
    (`support/resumable.rs:95-117`). After `restore_failed`, it sets the
    machine to `stopped` and not ready. After any other failed resume, it
    keeps the machine `resuming`.
  - Since commit `d0db5fe` of 4 December 2026, every read path reports a
    `stopped` or `stopping` machine as `Creating` when it has a non-null
    `operationId` and `desiredState: running`, and as `Failed` otherwise
    (`backend/mapping.rs:88-106`). The live image test found that a machine
    created from a snapshot first reads that way.
  - The live run of 4 December 2026 passed both resumable tests, so each
    resume succeeded. No test makes a resume fail. The crate README lists a
    failed resume operation under the cases that the live suite does not
    cover (`crates/sandbox-instabox/README.md:584-586`).
  - The live logger prints only an error `code` from a fixed list
    (`crates/sandbox-instabox/tests/live_instabox/transport.rs:16-39`). It
    never prints `retryable`, `reason`, `retryAfterSeconds`, or the machine
    fields. So the facts of this task need direct reads.
- **Task:** When a live run, a consumer, or InstaBox support can produce a
  failed resume operation, read it with `GET /v1/operations/{id}` and the
  machine with `GET /v1/machines/{id}`, and find three facts. First, the
  exact `error` fields of the failed operation, and whether
  `InstaboxProviderError` decodes them. Second, the machine `state`,
  `desiredState`, and `operationId` after the failure, for `restore_failed`
  and for one refusal code, such as `no_capacity`. Third, the shared state
  that inspection then reports. Record the facts as fake-server behaviour:
  change `observe` in `support/resumable.rs` and the error bodies in
  `resumable_error_tests.rs` to match them. Check that inspection after
  `restore_failed` still reports `Failed` and not `Creating`. Change the
  adapter and `docs/instabox-runtime.md` only when a fact breaks a
  requirement there. Print no secret, command, or output in any log. If no
  fault can be produced, ask InstaBox to document the machine state after
  each failed resume and the error fields of a failed operation.
- **Impact if no action:** If InstaBox leaves another state or other error
  fields after a failed resume, a caller can get `BackendUnavailable`
  instead of the documented typed result, or a later inspection can report
  `Creating` or `Paused` for a machine whose restore failed.
- **Needs:** A key in `INSTABOX_API_KEY` and a failed resume operation:
  a provider fault, a capacity shortage, an account change that refuses a
  resume, or an InstaBox answer.
- **Done when:** The three facts come from a live failure or an InstaBox
  document, and the fake server, its tests, and the adapter match them.
- **Related:**
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: the same
    failed resume operation, for a call that joins another call's resume.
    Its fix relies on the same machine state after a failed resume, so the
    facts of this task can change its tests.
  - `plans/follow-ups/instabox-refusals-ignore-reason.md`: the same refusal
    mapping, which a failed resume operation uses.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: its
    fix changes the same transition code, and it must keep the `completed`
    mapping that this task can change.
  - `plans/follow-ups/live-loggers-print-raw-provider-codes.md`: it decides
    what the live logger may print. This task reads the error fields
    directly instead.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: it
    covers the `BackendUnavailable` result that an unmapped failed resume
    code gives.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: the same
    function, `sandbox_state_with_wake`. Keep its expiry check before the wake
    rule. Neither item waits for the other.
