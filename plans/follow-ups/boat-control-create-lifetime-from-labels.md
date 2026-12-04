# Boat control create reads lifetime from labels

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #19. It
  holds the wider fix of review finding 5, options B and C. It also holds
  the problem outside the scope that the finding check of finding 5 found
  at `crates/sandbox-boat/src/control/payload.rs:14-23`.
- **Location:** `crates/sandbox-boat/src/control/types.rs:12-40`,
  `crates/sandbox-boat/src/control/payload.rs:15-24`,
  `crates/sandbox-boat/src/control/sandboxes.rs:144-184`,
  `crates/sandbox-boat/src/control/api.rs:17-26`,
  `crates/sandbox-boat/src/backend/validation.rs:62-81`,
  `crates/sandbox-boat/src/backend/identity.rs:49-63`,
  `crates/sandbox-boat/src/backend/identity.rs:80-91`.
- **Reason:** The final call of the review on 2026-11-28 left the choice
  between options B and C to the user, before this work starts.

- **Terms:**
  - **Control client:** `ReqwestBoatControlApi`, the public Boat control
    client in `crates/sandbox-boat/src/control/`. A caller can use it
    without `BoatSandboxBackend`.
  - **Lifetime labels:** the labels `sandbox.lifetime` and `sandbox.ttl`.
    The backend writes `sandbox.lifetime` as `one_shot` or
    `idle_auto_pause`, and it writes `sandbox.ttl` only for a one-shot
    create.
  - **One-shot:** a sandbox with a fixed deadline that never pauses or
    resumes. A Boat one-shot create sends `snapshots: false`.
  - **`IdleAutoPause`:** the resumable lifetime. A Boat `IdleAutoPause`
    create sends `snapshots: true` and the configured idle timeout.
- **Background:**
  - `BoatCreateSandbox` is a public type with public fields, at
    `control/types.rs:17-40`. `crates/sandbox-boat/src/lib.rs:8` exports the
    `control` module. The type carries the lifetime twice: in `snapshots`
    and `ttl_seconds`, and in the lifetime labels.
  - On `origin/main`, the type was a one-shot payload only. Its check
    refused `snapshots: true` and accepted any labels.
  - The owner's decision of 2026-11-28 on resumable lifecycle chose option
    B, stop and resume. An `IdleAutoPause` create sends `snapshots: true`
    and keeps `noEnv: true` and `monitoring: false`. One-shot creates keep
    `snapshots: false`.
  - To carry that decision, the control client checks the payload before
    dispatch with `create_lifetime_matches_snapshots`, at
    `control/payload.rs:15-24`. `validate_create` calls it, at
    `control/sandboxes.rs:154-184`.
    - With `snapshots: true`, the labels must parse to `IdleAutoPause`.
    - With `snapshots: false`, the `sandbox.lifetime` label must not be
      `idle_auto_pause`. An absent or unknown label dispatches.
  - The first version of that check also required both lifetime labels on
    a one-shot create. A valid one-shot payload without labels then failed
    before dispatch. The direct fix of 2026-11-28 restored it. Two tests pin
    that:
    - `one_shot_control_create_dispatches_with_absent_or_unknown_lifetime`
      at `crates/sandbox-boat/tests/boat_control/idle_create_tests.rs:187`.
    - The label-free fixture at
      `crates/sandbox-boat/tests/boat_control/create_rejection_tests.rs:84-94`.
  - `create_rejects_inconsistent_snapshot_flags_before_dispatch` at
    `crates/sandbox-boat/tests/boat_control/idle_create_tests.rs:160`
    checks the snapshot flag against the lifetime label. Its row at
    `idle_create_tests.rs:167` also refuses an `idle_auto_pause` create with
    `snapshots: true` and a `sandbox.ttl` label. No test compares
    `sandbox.ttl` with `ttl_seconds`.
  - The backend builds the payload in `validation::create`, at
    `backend/validation.rs:62-81`. It writes both lifetime labels itself, at
    `backend/identity.rs:49-52` and `backend/identity.rs:61-63`. No other
    code in the repository calls the control create.
  - The backend reads the lifetime back from the labels through
    `identity::lifetime`, at `backend/identity.rs:80-91`. Inspection,
    managed inventory, and the access gate use it. For an unknown or
    malformed label, it returns `None`.
    - Managed inventory then reports `lifetime: None`, at
      `backend/lifecycle.rs:97` and `backend/lifecycle.rs:114`, as
      `docs/sandbox-contract.md:105-107` requires.
    - Only the state map and the access gate treat `None` as one-shot, a
      design call of 2026-11-28. An archived sandbox then maps to
      `Destroyed`, not `Paused`, at `backend/mapping.rs:98-105`. The access
      gate sends no `PATCH` and no `/resume`, at
      `backend/access_gate.rs:145-151`.
    - A label that disagrees with `snapshots` maps to `Failed`, at
      `backend/mapping.rs:79-85`.
  - The E2B control client already takes a typed lifetime.
    `ControlCreateSandbox` holds `idle_timeout_seconds` and
    `lifetime: SandboxLifetime`, at
    `crates/sandbox-e2b/src/control/types.rs:12-31`. Its `create_sandbox`
    derives the wire settings from them, at
    `crates/sandbox-e2b/src/control/client.rs:68-99`.
  - Juno has not adopted Boat, at `docs/juno-adoption.md:41`. So only a
    direct caller of the control client meets this problem.
- **Problem:** The public create payload lets a caller state the lifetime in
  two places that can disagree. The control client compares only the
  `snapshots` flag with the `sandbox.lifetime` label. A payload with
  `snapshots: false`, the labels `sandbox.lifetime=one_shot` and
  `sandbox.ttl=600`, and `ttl_seconds: 3600` dispatches, and no test sends
  it.
- **Impact if no action:** The backend then reports
  `OneShot { max_lifetime: 600 s }` for a sandbox whose Boat deadline is
  3,600 seconds. Each new direct caller adds payload code that a later
  change of the public type must move.
- **Root question:** How does the public control client accept every valid
  one-shot and resumable create, and send wire settings and lifetime labels
  that cannot disagree?
- **Options:**
  - **A.** Keep the type. Compare a present `sandbox.ttl` label with
    `ttl_seconds` before dispatch, and fail a conflict with `CreateNotSent`.
    It adds a new rejection, so it needs the user. The payload keeps two
    sources of the lifetime. Effort: Small.
  - **B.** Add a typed entry point for resumable creates. Effort: Medium.
    - Add a public `BoatControlApi` method and a request type for resumable
      creates. The client writes `snapshots: true` and the
      `idle_auto_pause` label itself.
    - `create_sandbox` keeps the one-shot payload of `origin/main`, and it
      again refuses `snapshots: true`.
    - The backend calls the new method for `IdleAutoPause`.
    - A one-shot payload still carries `sandbox.ttl` beside `ttl_seconds`.
      So B also needs A, or the client must write that label from
      `ttl_seconds`.
    - Cost: a new public trait method, so each `BoatControlApi`
      implementation and mock changes. It changes `control/api.rs`,
      `control/client.rs`, `control/sandboxes.rs`, `backend/lifecycle.rs`,
      and their tests.
  - **C.** Put a typed lifetime into the payload. Effort: Medium.
    - Replace `snapshots` and `ttl_seconds` in `BoatCreateSandbox` with
      `lifetime: SandboxLifetime` and an idle timeout, as the E2B control
      type does.
    - The client derives the wire `snapshots`, the wire `ttlSeconds`, and
      both lifetime labels from these fields. A one-shot payload needs no
      labels.
    - C must define what happens to caller labels under the two lifetime
      keys. The client either overwrites them or refuses a conflicting
      value.
    - Cost: it changes public fields that are on `origin/main`. It changes
      `backend/validation.rs`, `backend/lifecycle.rs`, the matcher in
      `control/types.rs`, and the tests that build the payload in
      `create_rejection_tests.rs` and `idle_create_tests.rs`.
    - It also changes three checks that read the two fields:
      `create_lifetime_matches_snapshots` at `control/payload.rs:15-24`, the
      reply TTL check at `control/sandboxes.rs:51`, and `validate_create` at
      `control/sandboxes.rs:154-160`. The backend label writer at
      `backend/identity.rs:49-63` moves into the client.
    - `BoatCreateSandbox` derives `Serialize`, at `control/types.rs:18-20`,
      so it is also the wire body. C needs a separate wire body with
      `snapshots` and `ttlSeconds`.
    - C also gives the create matcher a typed expected lifetime.
- **Left out:**
  - A label requirement on every create. It breaks valid one-shot payloads,
    which is the regression that the direct fix removed.
  - A lifetime rule only in the backend, with no check in the control
    client. The public client would then accept `snapshots: true` without
    the `idle_auto_pause` label, and the backend maps such a sandbox to
    `Failed`.
  - Change nothing. The two places can keep disagreeing.
- **Wider fix:** C. The payload holds the lifetime once, so the wire settings
  and the labels cannot disagree. B is the wider fix that keeps the public
  fields, but its one-shot payload keeps both places.
- **Previous examples:** Commit `3818546` of 2026-11-28 first made the
  client read the lifetime from labels, which rejected one-shot payloads
  without labels. Commit `58a6a3a` of the same day restored them. The
  InstaBox adapter also reads the lifetime from its own labels. It now also
  requires the provider-reported deadline and idle settings of a one-shot
  machine before it reports the machine as usable
  (`crates/sandbox-instabox/src/backend/mapping.rs:100-119`).
- **Related:**
  - `plans/follow-ups/boat-create-identity-uses-current-config.md`: the same
    type and matcher. Option C gives its durable identity a typed lifetime.
    Neither item waits for the other.
  - `plans/follow-ups/boat-create-confirms-unseen-settings.md`: the same
    create path in `control/sandboxes.rs`. Its answer sets the presence
    rules of the create reply. The options do not conflict.
  - `plans/follow-ups/boat-open-label-hides-inherited-network-policy.md`:
    the same public payload, `BoatCreateSandbox`. Its option B adds a
    `network` field. Under option C here, that field joins the typed
    payload. The changes do not conflict.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    public trait. Option B here adds a `BoatControlApi` method, and its
    option C changes the results of the public `BoatControlApi`. Both items
    also change `backend/lifecycle.rs`. If the user chooses both, change the
    trait once.
  - `plans/follow-ups/control-client-extends-one-shot-deadline.md`: the same
    class in the E2B adapter. The public E2B client decides from a caller
    metadata marker whether a sandbox is one-shot. Its create type already
    holds a typed lifetime, the model for option C. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: the same
    class in InstaBox, a lifetime that the adapter reads from labels, and a
    machine whose labels give no lifetime. Neither item waits for the
    other.
- **Recommendation:** C. It removes the second source of the lifetime from
  the public payload, closes the TTL-label gap by construction, and matches
  the E2B control type.
- **Action:** ask the user, because the review left the choice between B and
  C to the user on 2026-11-28, and C changes public fields on `origin/main`.
