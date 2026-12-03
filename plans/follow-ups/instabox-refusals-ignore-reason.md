# InstaBox refusals ignore the provider reason

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, the finding check of review
  finding 18.
- **Location:** `crates/sandbox-instabox/src/control/transition.rs:123-135`
  (`resume_refusal`), `crates/sandbox-instabox/src/control/refusal.rs:17-53`
  (`start_refusal`), `crates/sandbox-instabox/src/control/payload.rs:18`
  (`InstaboxProviderError.reason`), and three places of
  `docs/instabox-adapter.md`: the error-mapping sentence at `:38-39`, the
  refusal table at `:167-177`, and the `machine_cooldown` sentence of Pause
  And Resume at `:204-205`.
- **Reason:** The recommended fix adds a shared start-refusal reason, and the
  code of one refusal needs a live run against InstaBox with credentials.

- **Terms:**
  - **`reason`:** the optional InstaBox error field that qualifies a code.
    The adapter decodes it and does not use it.
  - **`machine_cooldown`:** the InstaBox `409` refusal of a start or a resume
    while the machine rests, with `retryAfterSeconds` and `Retry-After`.
  - **Abuse lock:** the 24-hour lock of a machine that an automatic InstaBox
    abuse check paused.
- **Background:** The adapter maps each InstaBox refusal by its `code` and
  HTTP status. A resume refused with `409 machine_cooldown` becomes a
  temporary start refusal with the reason `RateLimited` and the supplied
  retry timing (`control/transition.rs:128-133`). The InstaBox OpenAPI
  document of 1 December 2026
  (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that
  `machine_cooldown` comes after a maximum-runtime suspension or during the
  24-hour lock of an automatic abuse check. During the lock, `reason` names
  the check: `abuse_egress_blocklist` (the workload tried to reach a blocked
  destination), `abuse_network_flows` (scanning or attack traffic), or
  `abuse_cpu` (mining). For a create's `429 rate_limited`, `reason` names the
  quota: `creates_per_day`, `starts_per_day`, `starts_per_hour`, or
  `starts_per_minute`; each one already gives `RateLimited` with its timing,
  which fits. The document also gives a `429` create refusal with the reason
  `extra_starts_daily_cap`: a create past the included starts is refused
  until 00:00 UTC only when the paid extra starts of the day reach
  `extraStartsDailyCapUSD`; below that cap such a create is charged. The
  document does not name the code of that refusal, and its `reason` list
  does not include `extra_starts_daily_cap`. The protocol doc says that the
  adapter maps an error by `reason` (`docs/instabox-adapter.md:38-39`), which
  is false today; a deferred docs change on the primary branch replaces that
  sentence with "error codes decide each handled result".
- **Problem:** An abuse lock gives the caller the same `RateLimited` refusal
  as a maximum-runtime rest, so the caller cannot see that InstaBox locked
  the machine for the behaviour of its workload. The
  `extra_starts_daily_cap` refusal maps by a code that nobody confirmed: with
  `rate_limited` it gives `RateLimited`, with `quota_exceeded` it gives
  `AccountConcurrencyLimit`, and with another code it is delivery-ambiguous.
- **Impact if no action:** An operator does not learn that a workload tripped
  an abuse check, and a caller can retry a locked machine as if it only
  rested. A daily spend cap can look like a concurrency limit.
- **Root question:** Which InstaBox error reasons change what the caller must
  do, and which result does each give?
- **Options:**
  - **A.** Keep the mapping by code. State in `docs/instabox-adapter.md` that
    an abuse-lock cooldown gives the same `RateLimited` refusal with its
    retry timing, and that the adapter maps the daily start cap by its code.
    Cost: the caller still cannot tell an abuse lock from a rest.
    Effort: Small.
  - **B.** Add a shared temporary start-refusal reason for a provider abuse
    lock in `crates/sandbox-interface`, keep the retry timing, and map
    `machine_cooldown` with an `abuse_*` reason to it. Confirm the code of
    `extra_starts_daily_cap` in a live run, and map it to `RateLimited` with
    its timing by its reason. Cost: a shared interface change and its
    contract doc. Effort: Medium.
  - **C.** Map by reason only where an existing shared reason fits: give
    `extra_starts_daily_cap` the `RateLimited` refusal with its timing,
    whatever its code, and keep the abuse lock as `RateLimited`. Cost: the
    abuse signal stays hidden, and a mapping by a value outside the
    documented `reason` list can break without notice. Effort: Small.
- **Left out:** Copying `reason` or `message` into the error text couples
  callers to provider words, and the protocol doc says that the adapter
  never copies `message` (`docs/instabox-adapter.md:39-40`). A read of the
  machine's `cooldownReason` after the refusal adds a request and gives the
  same fact as `reason`.
- **Wider fix:** B, because a shared reason lets each adapter report a
  provider abuse lock in the same way.
- **Previous examples:** `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`
  records another InstaBox code whose meaning the shared refusal types cannot
  carry.
- **Related:**
  - `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md` recommends
    one interface change for new shared refusal types; B can join that
    change.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`
    changes the dispatch loop of `control/transition.rs` and must keep the
    cooldown mapping.
  - `plans/follow-ups/instabox-restore-failure-result.md` changes the
    `restore_failed` half of the same Pause And Resume sentence; the two
    texts must agree.
  - `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`: its
    option A sends failed resume operations through `resume_refusal`, so a
    new reason mapping applies there too.
  - `docs/instabox-adapter.md` has 310 lines, past the 250-line target of
    the `documentation` skill, so the first change that edits its body
    splits it into linked pages. The effort grades leave that split out.
    These items also change that doc:
    `plans/follow-ups/instabox-size-selection-unspecified.md`,
    `plans/follow-ups/instabox-restore-failure-result.md`,
    `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
    `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
    `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`,
    `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`,
    and `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** B. The abuse lock is a security signal about the
  workload, and only a typed reason lets the consumer act on it.
- **Action:** ask the user, because B adds a shared start-refusal reason,
  and the daily-cap code needs a live run with credentials.
