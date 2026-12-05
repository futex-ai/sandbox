# Boat create identity uses current deployment values

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #19. It
  holds the wider fix D of review findings 2 and 9. It also holds the
  problem outside the scope that the finding check of finding 2 found at
  `crates/sandbox-boat/src/backend/validation.rs:36`.
- **Location:** `crates/sandbox-boat/src/backend/validation.rs:36-43`,
  `crates/sandbox-boat/src/backend/validation.rs:62-81`,
  `crates/sandbox-boat/src/backend/identity.rs:18-65`,
  `crates/sandbox-boat/src/backend/lifecycle.rs:24-39`,
  `crates/sandbox-boat/src/backend/lifecycle.rs:42-81`,
  `crates/sandbox-boat/src/control/types.rs:42-86`,
  `crates/sandbox-boat/src/control/sandboxes.rs:47-56`.
- **Reason:** The review applied the direct idle-TTL fixes and split off this
  wider fix, because its profile-size part changes recovery behaviour on
  `origin/main`.

- **Terms:**
  - **`IdleAutoPause`:** the resumable sandbox lifetime. A Boat
    `IdleAutoPause` sandbox has snapshots on and an auto-stop deadline that
    runtime access moves.
  - **Live idle TTL:** the `ttlSeconds` value of an `IdleAutoPause` sandbox.
    Each runtime call moves it with `PATCH ttlSeconds`, at
    `crates/sandbox-boat/src/backend/access_gate.rs:76-81`. Resume sets it
    again.
  - **Recovery:** `recover_sandbox_create`, the recover-only inventory read
    that adopts the one sandbox of an uncertain create. It finds candidates
    by the `sandbox.operation` label.
  - **Follow-up read:** the `GET /sandboxes/{id}` that an `IdleAutoPause`
    create sends after the create reply, because the reply has no
    `snapshots` field.
  - **Deployment-chosen value:** a create setting that the adapter takes from
    its configuration, not from the request. Today these are the profile's
    provider size and the idle timeout.
- **Background:**
  - `validation::create` builds the create payload `BoatCreateSandbox`, at
    `validation.rs:15-82`. When the request selects no size, the machine
    type is the configured profile's `provider_size`, at
    `validation.rs:36-43`. For `IdleAutoPause`, `ttl_seconds` is the
    configured idle timeout, at `validation.rs:62-63`.
  - `identity::labels` writes the request values into labels, at
    `identity.rs:18-65`. It also writes two values that the request does not
    hold. `sandbox.size` holds the resolved machine type, at
    `identity.rs:47`. `sandbox.backend` holds the configured backend ID, at
    `identity.rs:26`. Only a one-shot create gets `sandbox.ttl`, at
    `identity.rs:61-63`.
  - The create reply, the follow-up read, and recovery compare a Boat record
    with this payload through one matcher, `BoatCreateSandbox::matches_sandbox`,
    at `control/types.rs:53-86`. A `CreateIdentityCheck` value selects the
    rule set: `CreateReply`, `FollowUp`, or `Recovery`, at
    `control/types.rs:42-51`.
  - The matcher holds four TTL rules for these three checks:
    - The labels rule requires the candidate's `sandbox.ttl` label to equal
      the payload's label, at `control/types.rs:69-70`. For an
      `IdleAutoPause` payload, that label is absent.
    - The TTL rule at `control/types.rs:75-77` skips the live TTL for an
      `IdleAutoPause` payload in the follow-up read and recovery.
    - In the create reply, the same rule accepts a missing embedded TTL or
      the exact TTL that the create sent.
    - The create reply also compares its envelope `ttlSeconds`, at
      `control/sandboxes.rs:51`.
  - Recovery rebuilds the payload with `validation::create` under the
    configuration of the recovery call, at `lifecycle.rs:46`. Then it
    requires the candidate to match that payload, at `lifecycle.rs:75-79`.
  - The contract says: "Recovery must use the original owner, consumer,
    correlation, size, lifetime, network policy, and snapshot selection. It
    must never adopt a resource whose recorded request identity conflicts."
    That is `docs/sandbox-contract.md:196-198`. Line 105 adds: "Adapters
    preserve the lifetime kind and one-shot maximum in recovery metadata."
  - The direct fixes are in. Recovery and the follow-up read ignore the live
    idle TTL, and they accept a missing TTL. Two tests pin that:
    - `idle_recovery_checks_stable_settings_across_idle_timeout_changes` at
      `crates/sandbox-boat/tests/boat_control/idle_recovery_tests.rs:19`.
    - `idle_create_follow_up_checks_identity_without_requiring_the_original_ttl`
      at `crates/sandbox-boat/tests/boat_control/idle_create_tests.rs:110`.
  - E2B recovery compares only metadata that it builds from the request, at
    `crates/sandbox-e2b/src/backend/sandbox_metadata.rs:9-58` and
    `crates/sandbox-e2b/src/backend/sandboxes.rs:101-120`.
- **Problem:** Recovery still rebuilds the expected machine type and the
  `sandbox.size` label from the current profile. After a profile changes its
  `provider_size`, recovery rejects the original sandbox with the internal
  error "Boat recovery request identity conflicts". The matcher also spreads
  four TTL rules over three checks.
- **Impact if no action:** After a profile size change, the caller loses its
  only supported path to a paid sandbox. The sandbox stays allocated without
  a provider reference for the caller.
- **Root question:** Which values prove that a Boat record belongs to one
  create request, and where does the adapter read each value?
- **Options:**
  - **A.** Fix only the profile size in recovery. When the request selects
    no size, read the expected machine type from the candidate's own
    `sandbox.size` label. Require that label to equal the candidate's `type`
    and to name a published catalogue size. Keep every other check. The four
    TTL rules stay. Effort: Small.
  - **B.** Build one private durable identity from the request and the
    backend binding. Read each deployment-chosen value from the candidate's
    own record. Effort: Medium.
    - Split the matcher in `control/types.rs` in two. The create reply gets
      an acknowledgment check. Each field that the reply carries must equal
      what the create sent, including the TTL, as today.
    - The follow-up read and recovery compare the durable identity. It
      compares the labels that the request sets: owner, consumer, profile,
      and requested size.
    - It also compares the lifetime kind, the one-shot TTL, the network,
      the source, the operation, the sandbox ID, and the deployment. It
      compares `snapshots` and `monitoring` too.
    - The backend ID stays exact. It names the adapter instance that owns
      the sandbox, so another backend ID means another owner.
    - The resolved machine type comes from the candidate's `sandbox.size`
      label, and the candidate's `type` must equal it. The profile size only
      chose the machine at create, so a later change of it proves nothing.
    - The live idle TTL is not part of the identity. The one-shot TTL stays
      exact. The labels rule for `sandbox.ttl` goes into the lifetime part.
    - Keep the presence rules of the create reply and of the follow-up read.
    - Add a recovery test that changes the profile `provider_size`, for
      example from `default` to `large` in the `config` helper at
      `crates/sandbox-boat/tests/boat_control/support/fixture.rs:104-122`.
    - Keep the `sandbox.size` row of
      `recovery_fails_closed_on_each_conflicting_request_identity_and_duplicates`
      at `crates/sandbox-boat/tests/boat_control/recovery_tests.rs:69`. It
      must still fail, because its label then disagrees with the `type`.
  - **C.** Record each deployment-chosen value with the caller's durable
    create intent, and pass it back to recovery in the request. It changes
    `BackendCreateSandboxRequest` in `sandbox-interface` and the shared
    recovery contract, so it needs a user decision. Effort: Large.
- **Left out:**
  - A label that records the idle timeout at create. The contract does not
    make the idle TTL part of the request identity. Such a label only feeds
    a comparison that proves nothing about identity. It also fails after an
    access or a resume under another idle timeout.
  - An exact match of the live TTL with its original value. Runtime access
    and resume change that value correctly.
  - A deadline update during recovery. The contract allows only recover-only
    inventory reads, at `docs/sandbox-contract.md:189-190`. The access gate
    moves the deadline at the next access.
  - Change nothing. A profile size change keeps rejecting the original
    sandbox.
- **Wider fix:** B. One durable identity type removes the wrong case for
  every value that the deployment chooses at create.
- **Previous examples:** Commit `2639a41` of 2026-11-28 added runtime TTL
  updates, which made the idle TTL live state. Commit `58a6a3a` of the same
  day made recovery ignore the live idle TTL. Commit `1ac4837` made the
  follow-up read ignore it too. Each change added a special case to the same
  matcher. InstaBox recovery now requires the reported lifetime evidence of
  a one-shot candidate, and it ignores the configured idle timeout of an
  `IdleAutoPause` machine, as option B here does
  (`crates/sandbox-instabox/src/backend/lifecycle.rs:200-248`).
- **Related:**
  - `plans/follow-ups/boat-create-confirms-unseen-settings.md`: the same
    matcher. That item decides which missing fields can confirm a setting.
    Option B here keeps the presence rules that its answer sets.
  - `plans/follow-ups/boat-control-create-lifetime-from-labels.md`: the same
    type. Its option C puts a typed lifetime into `BoatCreateSandbox`. Option
    B here can take its lifetime part from that type. Neither item waits for
    the other.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: both
    change `crates/sandbox-boat/src/backend/lifecycle.rs`. The changes do not
    conflict.
  - `plans/follow-ups/boat-open-label-hides-inherited-network-policy.md`:
    the same network label in `identity.rs` and the same recovery code in
    `lifecycle.rs`. Its option C adds a policy read to recovery. Option B
    here keeps the network label check. The changes do not conflict.
  - `plans/follow-ups/shared-create-identity-builder.md`: the shared rule
    and builder for this class. If it lands first, option B here uses the
    shared builder instead of a private one. Neither item waits for the
    other.
- **Recommendation:** B. It follows the identity list of the contract,
  matches E2B recovery, and removes the special cases for values that change
  after create.
- **Action:** fix after merge, apply B, because it restructures the matcher
  of three checks, and its profile-size part changes recovery on
  `origin/main`.
