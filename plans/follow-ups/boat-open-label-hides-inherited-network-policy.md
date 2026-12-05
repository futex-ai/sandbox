# Open label can hide an inherited Boat policy

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`: the design call of
  2026-11-28 on inherited Boat policies in the plan of that branch, and
  finding 4 of its plan check. The gap is older than that branch.
- **Location:** `crates/sandbox-boat/src/backend/validation.rs:19-23`,
  `crates/sandbox-boat/src/backend/validation.rs:64-80`,
  `crates/sandbox-boat/src/backend/identity.rs:48`,
  `crates/sandbox-boat/src/backend/lifecycle.rs:72-74`,
  `crates/sandbox-boat/src/control/types.rs:20-40`,
  `docs/boat-adapter.md:138-149`, `docs/sandbox-contract.md:116-118`,
  `docs/sandbox-contract.md:152-155`.
- **Reason:** The recommended fix adds a create refusal, and the always-on
  rules keep a new refusal for the user.

- **Terms:**
  - **Network policy:** Boat's outbound mode of a sandbox: `open`, `deny`,
    or `allow` (`crates/sandbox-boat/src/control/network.rs:48-58`).
  - **Inherited policy:** the policy that a Boat create without a `network`
    field gets. It is the policy of the Boat environment, or, for a create
    from a saved snapshot, the policy of the saved sandbox at capture.
  - **`network.write`:** the Boat API key action that a policy change needs.
    Only Boat's `admin` preset holds it.
  - **Network label:** the Boat label `sandbox.network` that the adapter
    writes on every create (`identity.rs:16`, `identity.rs:48`).
- **Background:**
  - `docs/sandbox-contract.md:116-118` says: "`SandboxNetworkPolicy::Open`
    adds no per-session restriction. It never weakens the deployment-owned
    private-network or profile deny rules applied by an adapter."
  - `docs/sandbox-contract.md:152-155` says that create recovery must
    correlate the policy that create applied, and must return
    `SandboxNetworkPolicyMismatch` when the correlated sandbox used a
    different policy.
  - On 2026-11-27 the user decided the egress allowlist: keep the gap. Boat
    keeps rejecting `Allowlist` before dispatch. A create can set a policy
    other than the inherited one only with `network.write`, and the adapter
    must not need account administration. The user rejected a policy for
    each request with an admin key, Boat environments that the deployment
    owns, and a firewall in the sandbox. Reason: egress is an admin setting,
    not a request for each sandbox, and no consumer passes anything but
    `Open` today. `docs/boat-adapter.md:138-149` states this rule.
  - On 2026-11-27 the user also decided the adapter configuration: no key
    kinds, and one key with the actions of the exposed capabilities. So the
    adapter's key normally does not hold `network.write`.
  - The adapter accepts only `Open` (`validation.rs:19-23`). Its create body
    has no `network` field (`validation.rs:64-80`, `types.rs:20-40`). Every
    create gets the network label `open` (`identity.rs:48`). Recovery
    compares only that label (`lifecycle.rs:72-74`).
  - Boat's network policy reference,
    <https://docs.boat.dev/network-policy/reference.md>, which
    `docs/boat-adapter.md:148` links, says: a sandbox from a saved snapshot
    "starts with the policy that the saved sandbox had at capture". A create
    that follows an environment takes the environment's policy. "A policy in
    the create or fork request applies instead." A key without
    `network.write` "never changes a policy, by any route". Another policy,
    "also a tighter one", gets `403 api_key_action_forbidden`, unless the
    environment sets the same policy.
  - A live check on 2026-11-28 showed that a create with
    `network: {mode: open}` from a key without `network.write` succeeded
    when the inherited policy was open.
    `GET /network` then reported `mode: open` and `source: default`. Nobody
    tested a restricted environment.
  - Boat says that hosted ports and the desktop work in every outbound mode
    (`docs/boat-adapter.md:146-147`). So a restricted policy does not stop
    port ingress or screens.
  - The control API can read the effective policy (`get_network_policy`,
    `crates/sandbox-boat/src/control/client.rs:90`), but no backend path
    calls it.
  - Restoration accepts a secret share code (`docs/boat-adapter.md:169-173`).
    The doc text does not say where a share code comes from, but its link
    points to Boat's section "Share a saved snapshot with another account".
    So a share code can come from another Boat account, whose policy the
    deployment does not own.
  - Today a create reply that is not 202 and has no typed refusal maps to
    `DeliveryAmbiguous` (`crates/sandbox-boat/src/control/sandboxes.rs:41-46`).
    The backend returns it as `BackendUnavailable`
    (`crates/sandbox-boat/src/backend/mapping.rs:49-55`), so the caller treats
    the create as uncertain. The typed start refusals for a 403 cover only
    `machine_class_plan_required` and `trial_machine_class_not_allowed`
    (`crates/sandbox-boat/src/control/refusal.rs:60-65`).
  - The design call of 2026-11-28 recorded this gap as older than the plan.
    It named the fix "send `network: {mode: open}` on every create", which
    adds a create refusal and needs the owner.
- **Problem:** A Boat create without a `network` field can inherit a `deny`
  or `allow` policy from its Boat environment or from the saved sandbox of a
  snapshot. The adapter still labels the sandbox `open`, and recovery adopts
  it, because recovery compares only the adapter's own label.
- **Impact if no action:** A caller that asked for `Open` can get a sandbox
  whose outbound traffic Boat restricts, while the adapter reports `open`.
  Recovery adopts such a sandbox instead of returning
  `SandboxNetworkPolicyMismatch`.
- **Root question:** How does a Boat sandbox that the adapter labels `open`
  get the open policy, or prove it?
- **Options:**
  - **A.** Keep the behaviour, and amend `docs/sandbox-contract.md` so that a
    Boat `Open` sandbox can carry a provider policy that the deployment owns.
    Effort: Small. Costs: the contract then allows an `Open` sandbox with
    restricted egress. The rule is false for a share code from another Boat
    account.
  - **B.** Send `network: {mode: open}` on every create. Boat then refuses a
    create whose inherited policy differs, with
    `403 api_key_action_forbidden`. Effort: Small. Costs: it changes the
    payload of one-shot creates, and it adds a create refusal. That refusal
    needs a typed mapping next to the other start refusals in `refusal.rs`.
    Without one, the 403 becomes `DeliveryAmbiguous`, and the caller recovers
    a create that Boat refused. With a key that holds `network.write`, Boat
    applies `open` instead of the environment's restriction, so a
    deployment's deny becomes open.
  - **C.** Read the effective policy with `GET /sandboxes/{id}/network` after
    create and in recovery. Fail closed with `SandboxNetworkPolicyMismatch`
    when the mode is not `open`. Effort: Medium. Costs: one more read for
    each create. A create that fails this check has already made a sandbox,
    which someone must destroy.
- **Left out:**
  - A policy for each request with an admin key. The decision of 2026-11-27
    rejected it.
  - Boat environments that the deployment owns, and a firewall in the
    sandbox. The decision of 2026-11-27 rejected both.
- **Wider fix:** B. Boat then enforces the label at create, so no create path
  can carry another policy under the `open` label.
- **Previous examples:** `plans/follow-ups/boat-create-confirms-unseen-settings.md`
  records the same class. A one-shot create confirms `snapshots: false` and
  `monitoring: false`, although Boat's create reply omits both fields.
- **Related:**
  - `plans/follow-ups/boat-create-confirms-unseen-settings.md`: the same
    class, a create that reports a setting that no Boat response showed. Its
    option B, a rule that a missing Boat field never confirms a safety
    setting, would also need a read of the network policy, as option C here
    does. Answer the two items together.
  - `plans/follow-ups/boat-control-create-lifetime-from-labels.md`: the same
    create payload, `BoatCreateSandbox` in `control/types.rs`. Option B here
    adds a `network` field to it. The changes do not conflict.
  - `plans/follow-ups/boat-create-identity-uses-current-config.md`: the same
    labels in `identity.rs` and the same recovery matcher in `lifecycle.rs`.
    Option C here adds a policy read to recovery. The changes do not
    conflict.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: its option
    B makes each `control_result` call state what a 404 proves. The policy
    read of option C here is a new such call, and Boat documents a 404 for
    `GET /sandboxes/{id}/network`. The changes do not conflict.
  - `plans/follow-ups/shared-create-identity-builder.md`: a shared recovery
    identity for every adapter. It changes the same Boat recovery code
    (`lifecycle.rs:42-81`). The changes do not conflict.
- **Recommendation:** B. Boat enforces the rule at create without a new read.
  C best protects a deployment whose key holds `network.write`, because B
  would then replace an environment's restriction with `open`.
- **Action:** ask the user, because B adds a create refusal and changes the
  create payload, and the always-on rules keep a new refusal for the user.
