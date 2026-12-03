# InstaBox quota refusal does not name its limit

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 6.
- **Location:** `crates/sandbox-instabox/src/control/refusal.rs:34-36`
  (`start_refusal`), `crates/sandbox-instabox/src/control/snapshots.rs:103-112`
  (`capture_rejection`), `docs/instabox-adapter.md:174` (the refusal table),
  `crates/sandbox-interface/src/start_refusal.rs:57-58`
  (`AccountConcurrencyLimit`), and the snapshot path of
  `crates/sandbox-interface/src/conformance_resources/snapshots.rs:14-71`.
- **Reason:** The recommended fix adds a shared refusal type and waits for
  the open decision on InstaBox refusal codes with two meanings.

- **Terms:**
  - **`quota_exceeded`:** the InstaBox `429` refusal code for several account
    limits: the number of sandboxes, stored data, snapshots, API keys,
    execs, and terminals. Only the human-readable `message` says which.
  - **`AccountConcurrencyLimit`:** the shared temporary start-refusal reason
    for an exhausted account concurrency allowance.
  - **Delivery-ambiguous:** a create result that does not prove whether the
    provider made the resource, so the caller must run recovery.
- **Background:** The refusal table of `docs/instabox-adapter.md` maps
  "`concurrency_limit`, or `quota_exceeded` for the machine count" to a
  temporary refusal with `AccountConcurrencyLimit`. The doc says that the
  adapter maps errors by `code`, `retryable`, `reason`, and
  `retryAfterSeconds` and never copies `message`, and the error decoder does
  not decode `message` (`crates/sandbox-instabox/src/control/payload.rs:12-23`).
  The InstaBox OpenAPI document of 1 December 2026
  (`https://instabox.sh/docs/api-reference/openapi.yaml`) has no other field
  that names the limit. `start_refusal` maps every `429 quota_exceeded` to
  `AccountConcurrencyLimit`, for create and for resume.
- **Problem:** A create refused for the stored-data limit is reported as a
  concurrency limit (`refusal.rs:34-36`). A snapshot capture refused with
  `429 quota_exceeded` now gives `Error::Internal` with the adapter cause
  `AccountQuotaExceeded` (`control/snapshots.rs:103-112`). The shared
  snapshot create outcome has a refusal result,
  `BackendSnapshotCreateOutcome::Refused`, but InstaBox does not return it
  yet. So the reference caller, which runs recovery after every capture
  result except `Refused` (`conformance_resources/snapshots.rs:14-71`),
  still waits out its recovery budget for a capture that InstaBox refused.
- **Impact if no action:** A client can tell the user to wait for a free
  slot when the disk allowance blocks the create. A refused capture keeps the
  reference caller in recovery until its budget ends.
- **Root question:** When InstaBox refuses a sandbox create or a snapshot
  capture with `quota_exceeded`, and the reply does not name the limit,
  which result tells the caller that nothing started and gives a true
  cause?
- **Options:**
  - **A.** Treat an unqualified `quota_exceeded` as delivery-ambiguous, for a
    create and for a capture. Cost: recovery runs until the consumer's bound
    ends and finds nothing, and the caller gets no cause. Effort: Small.
  - **B.** Add a typed shared refusal for an account quota with an
    unspecified limit, keep the supplied retry timing, and keep
    `AccountConcurrencyLimit` for `concurrency_limit`. Use the same reason
    in a typed capture refusal of the shared snapshot create outcome. State
    in `docs/sandbox-image-contract.md`, in the rule at lines 31-35 that only
    snapshot-create recovery may follow an uncertain, in-progress, or resumed
    dispatch, and in `docs/sandbox-conformance.md` that a confirmed capture
    refusal ends the request without recovery, and make the reference caller
    stop on it. Today `docs/sandbox-conformance.md:65-66` stops recovery only
    for start and size refusals. Cost: a change to `sandbox-interface`, its
    contract docs, and the consumers that match on refusals. Effort: Medium.
  - **C.** Read `GET /v1/usage` after a create or capture refusal, and report
    a specific cause only when the data proves one. Cost: a new usage route
    (`crates/sandbox-instabox/src/transport/request.rs:30-63` has none), an
    extra request, and a fallback when the read fails. Effort: Medium.
  - **D.** Ask InstaBox to send a `reason` value for each `quota_exceeded`
    limit, as it does for `rate_limited`. Cost: it fixes nothing until
    InstaBox ships it. Effort: Small.
  - **E.** Keep the mapping, and widen the documented meaning of
    `AccountConcurrencyLimit` to any account allowance for live sandboxes.
    Cost: it changes a shared meaning, and callers cannot then tell a running
    limit from a count or disk limit. Effort: Small.
  - **F.** After a create's `429 quota_exceeded`, read `GET /v1/usage` once.
    Return `AccountConcurrencyLimit` only when `machines` has reached
    `limits.maxMachines`. A `maxMachines` of `0` means no limit when the
    `unlimited` list names `maxMachines`, and no machine allowed otherwise.
    In every other case, and when the read fails, keep the create
    delivery-ambiguous. Resume skips the read, and a capture keeps its
    adapter cause `AccountQuotaExceeded`. Cost: the new usage route and one
    extra request after each such refusal, and a storage refusal still runs
    recovery. It keeps every requirement in force. Effort: Medium.
- **Left out:**
  - Parsing `message` breaks the doc rule that maps errors only by the named
    fields.
  - A read before the create breaks the shared create rule
    (`docs/sandbox-contract.md:186-188`).
  - The shared `Error::QuotaExceeded` is for code-owned quotas and is not a
    start refusal.
- **Wider fix:** B, made in the same interface change as the open decision
  "Refusal codes with two meanings" in `plans/instabox-adapter.md`, which no
  follow-up item holds. That decision asks the same question for
  `spec_not_allowed`, `template_not_allowed`, `template_job_only`, and
  `template_limit`. Its options are: map them to `PlanSize { PlanRequired }`;
  classify them from the request and the HTTP status; add refusal types to
  the interface; read `GET /v1/me` once after a definitive `spec_not_allowed`
  and classify with the plan facts; or keep all four delivery-ambiguous. Its
  recommendation is the read of `GET /v1/me` for `spec_not_allowed`,
  `PlanSize { PlanRequired }` for `template_job_only` and
  `template_not_allowed`, and a new typed refusal for `template_limit`, which
  is an interface change too.
- **Previous examples:** Those four codes stay delivery-ambiguous until that
  decision is answered (`refusal.rs:14-16, 22-28`).
- **Related:** `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`
  collects the causes of `BackendUnavailable`. Options A and F return it for
  a refusal, so that item must list this cause.
  `plans/follow-ups/instabox-refusals-ignore-reason.md` asks for a shared
  abuse-lock refusal reason, which can join the same interface change.
  `docs/sandbox-image-contract.md` also requires snapshot recovery to prove
  that the operation created the snapshot. Boat and E2B now prove it with a
  provider snapshot name derived from the correlation name and the
  operation ID.
  `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`
  needs the duplicate-name `409 operation_conflict` of a capture to stay
  delivery-ambiguous, so the capture refusal of B must not cover it.
  `plans/follow-ups/instabox-size-selection-unspecified.md` depends on the
  same open decision for its `spec_not_allowed` result.
  `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md` sends
  failed resume operations through `start_refusal` in its option A, so B or
  F changes that path too.
  `docs/instabox-adapter.md` has 310 lines, past the 250-line target of the
  `documentation` skill, so the first change that edits its body splits it
  into linked pages. B changes the refusal table of that doc, and its effort
  grade leaves the split out. These items also change that doc:
  `plans/follow-ups/instabox-size-selection-unspecified.md`,
  `plans/follow-ups/instabox-restore-failure-result.md`,
  `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
  `plans/follow-ups/instabox-refusals-ignore-reason.md`,
  `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`,
  `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`,
  and `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** B, asked together with that decision, with one
  interface change for both. B gives a true cause from the reply alone and
  ends a refused capture at once, while C and F add a request after each
  refusal and can still name no cause. If the interface must stay
  unchanged, F.
- **Action:** ask the user, because B adds a shared refusal type and changes
  the documented mapping.
