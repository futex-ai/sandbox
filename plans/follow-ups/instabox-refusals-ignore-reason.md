# InstaBox daily start cap ignores its reason

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, the finding check of review
  finding 18. Narrowed on 2026-12-03 in the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, which built the
  abuse-lock part of decision 18 of `plans/instabox-adapter.md`.
- **Location:** `crates/sandbox-instabox/src/control/refusal.rs:14-51`
  (`start_refusal`, with the `429` codes at `:28`, `:33`, and `:34`),
  `crates/sandbox-instabox/src/control/payload.rs:18`
  (`InstaboxProviderError.reason`), and two places of
  `docs/instabox-adapter.md`: the status line at `:3-5` and the refusal
  table row at `:180`.
- **Reason:** Only a live run that reaches the daily cap can show the code
  of its refusal, and that run needs an owner or admin setting and paid
  extra starts.

- **Terms:**
  - **`reason`:** the optional InstaBox error field that qualifies a code,
    which the adapter reads only to find an abuse lock
    (`control/payload.rs:18`).
  - **Daily start cap:** the org limit `extraStartsDailyCapUSD` on the cost
    of paid extra starts in one UTC day.
  - **Delivery-ambiguous:** a create result that does not prove whether
    InstaBox made a machine, so the caller runs recovery reads until its own
    time bound ends.
  - **`machine_cooldown`:** the InstaBox `409` refusal of a resume while the
    machine rests, also during the 24-hour lock after an automatic abuse
    check.
  - **Live run:** a run of the ignored `live-instabox` tests against the real
    InstaBox API, with a key in `INSTABOX_API_KEY`.
- **Background:**
  - The adapter maps each InstaBox refusal of a create or a resume by its
    HTTP status and `code` (`control/refusal.rs:14-51`). A `429 rate_limited`
    gives the temporary refusal `RateLimited` with the supplied retry timing,
    whatever its `reason` (`:28`). A `429 concurrency_limit` gives
    `AccountConcurrencyLimit` (`:33`), and a `429 quota_exceeded` gives
    `UnspecifiedAccountQuota` (`:34`). Every other `429` code leaves a create
    delivery-ambiguous, so recovery reads run (`:45`).
  - For a create's `429 rate_limited`, `reason` names the quota:
    `creates_per_day`, `starts_per_day`, `starts_per_hour`, or
    `starts_per_minute`. Each one already gives `RateLimited` with its
    timing, which fits.
  - The InstaBox OpenAPI document of 1 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) says this about
    the daily start cap. Once the paid extra starts of a UTC day cost
    `extraStartsDailyCapUSD`, InstaBox refuses each create past the included
    starts until 00:00 UTC, with a `429` and the reason
    `extra_starts_daily_cap`. The document does not name the code of that
    refusal, and its `reason` list does not include `extra_starts_daily_cap`.
  - The same document gives the setup. The cap applies only when an owner or
    admin sets the org setting `limits.extraStarts` to `pay`, on a paid org
    with billing on. Then InstaBox charges each create past the included
    starts as an extra start until the cap. With the default `fail`, such a
    create gets `429 rate_limited` with a `starts_per_*` reason instead.
    `extraStartsDailyCapUSD` takes dollars above 0, to the cent, so a run
    that reaches the cap pays for at least one extra start. The start quota
    can also be shown before InstaBox enforces it (`enforced: false`), and
    then it refuses and charges nothing.
  - `docs/instabox-adapter.md` requires a `429` with the reason
    `extra_starts_daily_cap` to give `RateLimited` and to keep
    `retryAfterSeconds` or `Retry-After` (`:180`). It also says that the
    `reason` decides a result where the contract names a reason (`:36-37`).
    Its status line names the daily start cap as not built yet.
  - On 3 December 2026 the user chose option B: a shared refusal reason for
    a provider abuse lock, and a live run that confirms the code of the
    daily start cap before the adapter maps it by its reason. That live run
    may not add cost. When it cannot reach the cap without extra cost, the
    adapter keeps the mapping by code, and this item stays open.
  - The abuse-lock part of B is done. The shared temporary reason
    `AbuseLock` exists (`crates/sandbox-interface/src/start_refusal.rs:66`).
    A resume refused with `409 machine_cooldown` gives `AbuseLock` when its
    `reason` starts with `abuse_`, and `RateLimited` otherwise, with the
    supplied timing (`control/refusal.rs:54-78`). The test
    `resume_cooldown_keeps_body_or_header_retry_timing`
    (`crates/sandbox-instabox/tests/instabox_control/resumable_error_tests.rs:23-54`)
    pins both results, for an immediate refusal and for a failed resume
    operation. `docs/instabox-runtime.md` states this rule.
  - The OpenAPI document ties the daily start cap to a create. A resume
    reaches `start_refusal` only through `control/refusal.rs:76`. A failed
    resume operation maps only the codes that `control/refusal.rs:82-98`
    lists. An unlisted code gives retryable `BackendUnavailable`
    (`control/transition.rs:122`).
  - The create refusal test `capacity_and_start_limit_codes_keep_their_typed_reasons`
    (`crates/sandbox-instabox/tests/instabox_control/refusal_tests.rs:17-72`)
    sends no `reason`. Its helper `provider_error`
    (`crates/sandbox-instabox/tests/instabox_control/support/state.rs:120-126`)
    has no `reason` parameter. `resumable_error_tests.rs:31-37` already sends
    `extra_starts_daily_cap` as a `machine_cooldown` reason and expects
    `RateLimited`.
  - No live InstaBox test exists yet. The `live-instabox` feature
    (`crates/sandbox-instabox/Cargo.toml:9`) compiles the live tests. Each
    live test is also `#[ignore]` and reads `INSTABOX_API_KEY`
    (`crates/sandbox-instabox/README.md:308-309`).
- **Problem:** Nobody has seen the daily-cap refusal, so its code is
  unknown. The adapter gives `RateLimited` for it only when the code is
  `rate_limited` (`control/refusal.rs:28`). With `concurrency_limit` it
  gives `AccountConcurrencyLimit` (`:33`), and with `quota_exceeded` it
  gives `UnspecifiedAccountQuota` (`:34`). With any other code the create is
  delivery-ambiguous (`:45`).
- **Impact if no action:** A daily spend cap can look like a concurrency
  limit or an unspecified account quota. It can also keep a refused create
  in recovery until the caller's bound ends. The caller then gets a wrong
  cause, or no cause and no retry timing.
- **Root question:** How does the adapter give `RateLimited` with the
  supplied timing for the daily start cap, whose code InstaBox does not
  document?
- **Options:**
  - **A.** Keep the mapping by code. State in `docs/instabox-adapter.md`
    that the adapter maps the daily start cap by its code. Cost: the result
    depends on a code that nobody confirmed, and the requirement of the
    refusal table changes. Effort: Small.
  - **B.** Confirm the code in a live run. An owner or admin sets
    `limits.extraStarts` to `pay` and a low `extraStartsDailyCapUSD`. The run
    then creates machines past the included starts until InstaBox refuses
    one. Map a `429` with the reason `extra_starts_daily_cap` to
    `RateLimited` with its timing, by its reason. Add a fake-server case
    with that reason, which needs a `reason` parameter in `provider_error`.
    Remove the daily start cap from the status line of
    `docs/instabox-adapter.md`. Cost: credentials, an owner or admin
    setting, paid extra starts, and a start quota that InstaBox enforces.
    Effort: Medium.
  - **C.** Map a `429` with the reason `extra_starts_daily_cap` to
    `RateLimited` by its reason now, with the same fake-server case, and
    without a live run. Cost: a mapping by a value outside the documented
    `reason` list can break without notice. Effort: Small.
  - **D.** Ask InstaBox to document the code of the daily-cap refusal and to
    add its reason to the `reason` list. Then map it as B does, without a
    paid run. Cost: nothing changes until InstaBox answers. Effort: Small.
- **Left out:**
  - Copying `reason` or `message` into the error text couples callers to
    provider words, and the protocol doc says that the adapter never copies
    `message` (`docs/instabox-adapter.md:37-38`).
  - A billing refusal for a cap on spending breaks the `RateLimited`
    requirement of the refusal table (`docs/instabox-adapter.md:180`), which
    the choice of 3 December 2026 set.
- **Wider fix:** None. The rule that a named `reason` decides the result is
  already in force (`docs/instabox-adapter.md:36-37`).
- **Previous examples:** `429 quota_exceeded` also covers several limits and
  names the limit only in `message`. The shared reason
  `UnspecifiedAccountQuota`
  (`crates/sandbox-interface/src/start_refusal.rs:63-64`) now carries it for
  a create (`control/refusal.rs:34`), a resume, and a capture
  (`crates/sandbox-instabox/src/control/snapshots.rs:145-150`).
- **Related:**
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`
    changes the dispatch loop of `control/transition.rs`. A resume also uses
    `start_refusal`, so that fix must keep the mapping of B.
  - `docs/instabox-adapter.md` has 264 lines, past the 250-line target of
    the `documentation` skill, so the first change that edits its body
    splits it into linked pages. B and C change only its status line, and A
    changes its refusal table.
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: it replaces
    two passages of the same section of `docs/instabox-adapter.md`, the
    idle-timeout entry and the `403` status rule, so it also edits the body
    and splits the doc. The first change that lands splits it, and the other
    updates its citations.
  - `plans/follow-ups/instabox-inherited-size-refusal-misclassified.md`: the
    same section of `docs/instabox-adapter.md`, "Account Capacity And
    Refusals". Its options D and E change the classification list and the
    status rule there. The first body edit splits the doc. The changes do
    not conflict.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: its option
    C also changes `docs/instabox-adapter.md`. The first change that lands
    splits the doc.
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: its
    option C maps the failed resume operation that a call joins through the
    same `start_refusal` mapping, so it keeps the change of B here.
- **Recommendation:** B, which the user chose on 3 December 2026. Only B
  checks the code against InstaBox before the adapter depends on a value
  outside the documented `reason` list. If the user does not approve the
  cost of the run, D keeps that check without a paid run.
- **Action:** ask the user, because B needs credentials, an owner or admin
  setting, and paid extra starts, and the live run may not add cost without
  the user's approval.
- **Done when:** A live run or an InstaBox document shows the code of a
  `429` with the reason `extra_starts_daily_cap`. The adapter gives
  `RateLimited` with the supplied timing for it, a fake-server case pins it,
  and the status line of `docs/instabox-adapter.md` no longer names the
  daily start cap.
