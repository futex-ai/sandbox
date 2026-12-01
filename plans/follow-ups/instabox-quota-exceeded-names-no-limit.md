# InstaBox quota refusal does not name its limit

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 6.
- **Location:** `crates/sandbox-instabox/src/control/refusal.rs:34-36`
  (`start_refusal`), `docs/instabox-adapter.md:171` (the refusal table),
  `crates/sandbox-interface/src/start_refusal.rs:57-58`
  (`AccountConcurrencyLimit`).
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
  `429 quota_exceeded` is delivery-ambiguous
  (`crates/sandbox-instabox/src/control/snapshots.rs:86-88`), because the
  shared snapshot create outcome has no refusal result.
- **Impact if no action:** A client can tell the user to wait for a free
  slot when the disk allowance blocks the create.
- **Root question:** When InstaBox refuses a create with `quota_exceeded`
  and the reply does not name the limit, which result tells the caller that
  nothing started and gives a true cause?
- **Options:**
  - **A.** Treat an unqualified `quota_exceeded` as delivery-ambiguous.
    Cost: recovery runs until the consumer's bound ends and finds nothing,
    and the caller gets no cause. Effort: Small.
  - **B.** Add a typed shared refusal for an account quota with an
    unspecified limit, keep the supplied retry timing, and keep
    `AccountConcurrencyLimit` for `concurrency_limit`. Cost: a change to
    `sandbox-interface`, its contract doc, and the consumers that match on
    refusals. Effort: Medium.
  - **C.** Read `GET /v1/usage` after the refusal and report a specific
    cause only when the data proves one. Cost: a new usage route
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
    delivery-ambiguous. Resume skips the read. Cost: the new usage route and
    one extra request after each such refusal, and a storage refusal still
    runs recovery. It keeps every requirement in force. Effort: Medium.
- **Left out:**
  - Parsing `message` breaks the doc rule that maps errors only by the named
    fields.
  - A read before the create breaks the shared create rule
    (`docs/sandbox-contract.md:186-188`).
  - The shared `Error::QuotaExceeded` is for code-owned quotas and is not a
    start refusal.
- **Wider fix:** B, made in the same interface change as the open decision
  on InstaBox refusal codes with two meanings. That decision asks the same
  question for `spec_not_allowed`, `template_not_allowed`,
  `template_job_only`, and `template_limit`. Its options are: map them to
  `PlanSize { PlanRequired }`; classify them from the request and the HTTP
  status; add refusal types to the interface; read `GET /v1/me` once after a
  definitive refusal and classify with the plan facts; or keep all four
  delivery-ambiguous. Its recommendation was the read of `GET /v1/me`.
- **Previous examples:** Those four codes stay delivery-ambiguous until that
  decision is answered (`refusal.rs:14-16, 22-28`).
- **Related:** `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`
  collects the causes of `BackendUnavailable`. Options A and F return it for
  a refusal, so that item must list this cause.
- **Recommendation:** B, asked together with that decision, with one
  interface change for both. If the interface must stay unchanged, F.
- **Action:** ask the user, because B adds a shared refusal type and changes
  the documented mapping.
