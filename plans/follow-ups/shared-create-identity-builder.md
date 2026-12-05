# Each adapter builds its own recovery identity

- **Severity:** Medium. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Code structure.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of findings 1 and 301. Those findings fixed Agent37 recovery and
  deferred this shared rule.
- **Location:** `docs/sandbox-contract.md:195-198`,
  `crates/sandbox-interface/src/backend.rs:10-31`,
  `crates/sandbox-agent37/src/backend/identity.rs:65-147`,
  `crates/sandbox-agent37/src/backend/validation.rs:75-117`,
  `crates/sandbox-agent37/src/backend/lifecycle.rs:40-69`,
  `crates/sandbox-boat/src/backend/lifecycle.rs:42-81`,
  `crates/sandbox-e2b/src/backend/sandbox_metadata.rs:9-58`,
  `crates/sandbox-e2b/src/backend/sandboxes.rs:101-139`,
  `crates/sandbox-e2b/src/backend/sandboxes.rs:209-223`.
- **Reason:** The fix changes the shared contract and the public API of
  `sandbox-interface`, and the Agent37 adapter plan kept both out of its
  pull request.

- **Terms:**
  - **Create recovery:** `recover_sandbox_create`, the read-only call that
    finds the one resource of a create whose delivery is uncertain. It never
    sends a second create.
  - **Request identity:** the values of `BackendCreateSandboxRequest` that
    the contract names for recovery: the owner, consumer, correlation, size,
    lifetime, network policy, and snapshot selection. The correlation is the
    sandbox ID and the operation ID of the request
    (`crates/sandbox-interface/src/backend.rs:11-14`).
  - **Deployment-chosen setting:** a create setting that an adapter takes
    from its configuration, not from the request. Examples are the default
    shape and disk of a profile and the idle timeout.
  - **Namespace value:** a configured value that names the owner of a
    resource and where its records live: the backend ID, the metadata key
    prefix, and the snapshot name prefix. A change of one of them makes the
    old resources belong to another owner, so recovery may compare them.
- **Background:**
  - `docs/sandbox-contract.md:195-198` says: "Recovery must use the original
    owner, consumer, correlation, size, lifetime, network policy, and
    snapshot selection. It must never adopt a resource whose recorded
    request identity conflicts." It does not say whether recovery may
    compare a deployment-chosen setting.
  - `BackendCreateSandboxRequest`
    (`crates/sandbox-interface/src/backend.rs:10-31`) holds the sandbox ID,
    operation ID, owner, consumer, lifetime, size, deployment ID, profile
    name, network policy, and snapshot reference.
  - Each adapter builds its expected identity itself:
    - Agent37, since commit `4fafe0e` of 2 December 2026, builds it from the
      request and its namespace values only (`MetadataKeys::request_identity`,
      `crates/sandbox-agent37/src/backend/identity.rs:65-111`). The
      correlation value is `{backend ID}:{operation ID}` (`:73`). Recovery
      reads candidates under the configured metadata key prefix
      (`lifecycle.rs:137-140`), and it checks a snapshot reference against
      the configured snapshot name prefix (`validation.rs:81`, `:112-114`).
      It reads no profile, and it checks a size against the published shapes
      (`validation::recovery_identity`, `validation.rs:75-93`). It requires
      exactly the request values and one `v1:` settings digest
      (`identity.rs:122-135`). Live settings that differ from that digest
      make the adopted instance `Failed` (`lifecycle.rs:62-67`).
    - Before that commit, Agent37 recovery rebuilt the whole create payload
      from the current profile and idle timeout. A change of the idle
      timeout from 900 to 1,800 seconds during an unresolved create gave the
      original instance a `RecoveryConflict`.
    - Boat recovery still rebuilds the create payload with the current
      configuration (`crates/sandbox-boat/src/backend/lifecycle.rs:46`) and
      compares it (`:75-79`). A profile size change then rejects the
      original sandbox with "Boat recovery request identity conflicts".
      `plans/follow-ups/boat-create-identity-uses-current-config.md` holds
      that defect.
    - E2B builds its recovery metadata from the request and its metadata key
      prefix only (`crates/sandbox-e2b/src/backend/sandbox_metadata.rs:9-58`).
      Its recovery still resolves the profile and returns `UnknownProfile`
      after the deployment removes the profile
      (`crates/sandbox-e2b/src/backend/sandboxes.rs:101-139`). It needs the
      profile's deny ranges to validate the requested network policy
      (`:133-137`) before it compares the policy fingerprint with the
      `network_policy` value that the sandbox recorded at create (`:209-223`).
- **Problem:** No shared rule and no shared code say which values create
  recovery compares. Each adapter writes its own builder. Two of the three
  adapters let the current configuration block recovery: Boat compares the
  current profile size, and E2B requires the profile to still exist.
- **Impact if no action:** A new adapter, or a change to an old one, can
  compare a value that the deployment changes. After an uncertain create
  and such a change, the caller loses its only path to a paid resource.
- **Root question:** Which values may create recovery compare, and where
  does that rule live so that every adapter applies it?
- **Options:**
  - **A.** Add a contract rule only. `docs/sandbox-contract.md` then says
    that recovery compares the request identity, the namespace values, and
    the settings that the resource recorded at create, and never a value
    that recovery resolves from the current configuration. Each adapter
    keeps its own builder. Effort: Small. A review must still catch each
    adapter that breaks the rule.
  - **B.** Add the rule of A and a conformance probe. The probe creates
    through one backend value, then recovers through a second backend value
    with the same namespace values and changed deployment-chosen settings.
    Each adapter must supply a factory for the second value. Effort: Medium.
    It is a test for the class, and it does not stop a new builder from
    drifting.
  - **C.** Add the rule of A and one provider-neutral identity builder in
    `sandbox-interface`. The builder reads only `BackendCreateSandboxRequest`
    and the backend ID, and it returns ordered key and value pairs. Each
    adapter writes them under its own prefix into its metadata or labels,
    and compares them in recovery. A deployment-chosen setting is checked
    only against what the resource recorded at create, as the Agent37
    settings digest does. Effort: Large.
    - Agent37 replaces `MetadataKeys::request_identity` with the builder.
    - Boat moves to it through
      `plans/follow-ups/boat-create-identity-uses-current-config.md`.
    - E2B replaces the request part of `sandbox_metadata::for_create` with
      it. Its recovery then needs a network check without the profile, for
      example a comparison of the requested policy with the recorded
      fingerprint only. The lifetime marker that `for_create` writes stays
      an E2B value.
- **Left out:**
  - Pass the resolved settings back to recovery through the shared request.
    It changes the durable create intent of every caller, and recovery still
    needs a rule for what it compares.
  - Freeze deployment settings while a create is unresolved. It forbids the
    change instead of recovering after it, and a create that waits for an
    operator can block every settings change.
- **Wider fix:** C. One builder in the shared crate and one contract rule
  stop each adapter from building identity from its configuration.
- **Previous examples:** Review round 1 of the Agent37 branch found that a
  change of the idle timeout or of a profile default during an unresolved
  create blocked Agent37 recovery. Commit `4fafe0e` of 2 December 2026
  fixed it. Boat commits `58a6a3a` and `1ac4837` of 28 November 2026 each
  added a special case for the live idle TTL to Boat's recovery matcher.
- **Related:**
  - `plans/follow-ups/boat-create-identity-uses-current-config.md`: the
    Boat defect of this class. Its option B builds a private durable
    identity for Boat. If this item lands first, Boat uses the shared
    builder instead. Neither item waits for the other.
  - `plans/follow-ups/boat-open-label-hides-inherited-network-policy.md`:
    the same Boat recovery code (`lifecycle.rs:72-74`). The changes do not
    conflict.
  - `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`:
    the same question for Agent37 snapshot creates, which request values
    recovery can check. Neither item waits for the other.
  - `plans/follow-ups/control-client-extends-one-shot-deadline.md` and
    `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: both use
    the E2B lifetime marker that `sandbox_metadata::for_create` writes
    (`sandbox_metadata.rs:34-37`). Option C here must keep that marker.
    Neither item waits for the other.
- **Recommendation:** C. It puts one rule and one builder in the shared
  layer, so every adapter compares the same request values.
- **Action:** ask the user, because C changes a requirement of
  `docs/sandbox-contract.md` and adds a public item to `sandbox-interface`.
