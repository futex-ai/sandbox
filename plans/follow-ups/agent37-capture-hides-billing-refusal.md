# Agent37 hides a snapshot billing refusal

- **Severity:** Medium. **Effort:** Medium. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 56
  and its finding check. The check added option D. The final call split the
  finding: the branch repaired the live-test refusal arm, and the rest waits
  for the user.
- **Location:** `docs/sandbox-image-contract.md:24-27`,
  `docs/agent37-adapter.md:628-630`,
  `crates/sandbox-interface/src/snapshot_capture_refusal.rs:7-15`,
  `crates/sandbox-interface/src/start_refusal.rs:48-67`
  (`TemporaryStartRefusalReason`),
  `crates/sandbox-agent37/src/control/templates.rs:93-113` (`capture`),
  `crates/sandbox-agent37/src/backend/snapshots.rs:37-66`
  (`create_snapshot`),
  `crates/sandbox-agent37/src/control/refusal.rs:89-117` (`start_failure`),
  `crates/sandbox-agent37/tests/agent37_control/snapshot_capture_tests.rs:118-125`.
- **Reason:** Options A and B add a billing result to the new public capture
  refusal, which the recorded capture decision limits to quota refusals.
  They also change an Agent37 mapping, its doc sentence, and a test that are
  on `main`. Option D, a deferral, is a real alternative.

- **Terms:**
  - **Typed capture refusal:** `SnapshotCaptureRefusal`, the outcome
    `BackendSnapshotCreateOutcome::Refused`. It proves that the provider
    made no snapshot, so the caller ends the request without recovery.
  - **Delivery-ambiguous:** the outcome
    `BackendSnapshotCreateOutcome::DeliveryAmbiguous`. The caller does not
    know whether a snapshot exists, so it runs snapshot-create recovery.
  - **Snapshot template:** the Agent37 workspace template that holds one
    saved snapshot.
- **Background:**
  - The shared image contract says: "A capture can end in a typed capture
    refusal. It proves that the provider made no snapshot, and it carries a
    typed reason, such as the account quota reason of the start results.
    The caller ends that request without recovery"
    (`docs/sandbox-image-contract.md:24-27`).
  - The user decided on 3 December 2026, in the InstaBox adapter work, to
    add the shared start-refusal reason `UnspecifiedAccountQuota` for an
    account quota with no named limit. The same decision uses that reason
    in a typed capture refusal, on which the caller stops. The decision
    covered only the quota reason.
  - The only caller of `create_snapshot` in this repository is the shared
    conformance caller, `ConformanceResources::create_snapshot`
    (`crates/sandbox-interface/src/conformance_resources/snapshots.rs:15-33`).
    It stands for a consumer, and it ends the request on a typed capture
    refusal.
  - `SnapshotCaptureRefusal` (`snapshot_capture_refusal.rs:7-15`) is new
    on that branch. Its `reason` field accepts only
    `TemporaryStartRefusalReason`. Its error text says "temporary capture
    refusal" (`:9`). It also has a required `retry` field of type
    `SandboxStartRetry`. The shared enum `BillingRefusalReason`
    (`start_refusal.rs:80-87`) already names billing causes, such as
    `BillingRequired`, for sandbox starts. The billing start refusal,
    `SandboxStartRefusal::Billing`, carries no retry
    (`start_refusal.rs:37-42`).
  - Agent37 documents `402 insufficient_balance` on its snapshot route
    when the wallet is empty
    (<https://www.agent37.com/docs/agents-api/instances/snapshot.md#errors>).
    Nobody in this repository has confirmed that this reply proves that
    Agent37 made no template.
  - The Agent37 start routes already map the same reply to
    `SandboxStartRefusal::Billing` with `BillingRequired`
    (`refusal.rs:96-101`).
  - The Agent37 capture route turns every reply other than `201` into
    `Error::Unavailable` (`templates.rs:109-111`). `create_snapshot` then
    returns `DeliveryAmbiguous` (`snapshots.rs:53-65`).
  - This mapping on `main` is deliberate. `docs/agent37-adapter.md:628-630`
    says: "Only a `201` with the exact name, workspace scope, description,
    and revision 1 is a created snapshot. Any other answer is
    delivery-ambiguous". The test
    `capture_returns_ambiguity_for_any_reply_without_the_expected_201_identity`
    (`snapshot_capture_tests.rs:118-125`) pins `402 insufficient_balance` as
    ambiguous.
  - After a refused capture no template exists. So
    `recover_snapshot_create` returns `InProgress` until the budget of the
    caller ends, and the billing reason is lost.
  - The shared conformance caller sends every `Err` of `create_snapshot`
    to its bounded recovery waits (`snapshots.rs:26-33` of
    `conformance_resources`). So only the typed refusal outcome ends the
    request.
  - The live-test refusal arm is repaired. The `Refused` arm of the Agent37
    live snapshot test
    (`crates/sandbox-agent37/tests/live_agent37/snapshot_tests.rs`) left
    its cleanup entry pending, so cleanup polled for 90 seconds and failed.
    The branch that found this item now clears that entry, as the InstaBox
    live test does (`crates/sandbox-instabox/tests/live_instabox/snapshot.rs:85-90`).
- **Problem:** The typed capture refusal accepts only temporary reasons, so
  it cannot carry a billing refusal. Agent37 discards the documented billing
  reply of its snapshot route and returns `DeliveryAmbiguous`.
- **Impact if no action:** An empty Agent37 wallet sends callers into
  recovery. They wait for a template that cannot appear, and they lose the
  billing reason.
- **Root question:** Which definitive provider capture replies prove that
  no snapshot exists, and what reasons must the shared capture refusal carry
  so that the caller stops recovery and keeps the reason?
- **Options:**
  - **A.** Add a capture-only billing reason enum, apart from the start
    enums, and map the documented Agent37 status and code to it. This
    limits the change to capture. Cost: a second enum for a cause that
    `BillingRefusalReason` already names, and a second mapping to keep in
    step with the start route. Effort: Medium.
  - **B.** Give the capture refusal a shared billing reason beside the
    temporary reasons, for example `BillingRefusalReason`. Use it for the
    Agent37 `402 insufficient_balance` capture reply. Effort: Medium.
    - Check the Agent37 snapshot error page first, to confirm that the
      reply proves that no template exists.
    - Change `docs/agent37-adapter.md:628-630` and the shared contract
      sentence at `docs/sandbox-image-contract.md:24-27`.
    - Change the `402` case of
      `capture_returns_ambiguity_for_any_reply_without_the_expected_201_identity`.
      Add an offline test: the `402` capture reply returns `Refused` with
      the billing reason, and no request follows.
    - Change the error text "temporary capture refusal" in
      `snapshot_capture_refusal.rs:9`.
    - Make the `retry` field belong to the temporary reason only, for
      example with one variant for a temporary refusal and its retry and one
      variant for a billing refusal, as `SandboxStartRefusal` does.
    - This changes the new public refusal type.
  - **C.** Represent definitive refusal evidence and its reason in one
    shared result for every provider mutation. Adapt sandbox and snapshot
    creation to it. This changes several public entry points. Effort: Large.
  - **D.** Keep `SnapshotCaptureRefusal` as the decision of 3 December 2026
    defines it, and keep the Agent37 mapping. Fix the Agent37 mapping later,
    or never. Effort: Small. Until then, an empty Agent37 wallet still sends
    callers into recovery.
- **Left out:**
  - Map an empty wallet to a quota reason. It invents a cause.
  - Return the billing refusal as a plain error. The shared caller still
    sends it to recovery.
- **Wider fix:** C. It makes definitive refusal evidence explicit across
  the mutation APIs.
- **Previous examples:** Agent37 already maps the same code to a billing
  reason for sandbox starts (`refusal.rs:96-101`). InstaBox capture already
  clears pending recovery on a typed quota refusal
  (`crates/sandbox-instabox/tests/live_instabox/snapshot.rs:85-90`).
- **Related:**
  - `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`:
    the same code. Both fixes change `create_snapshot` in
    `crates/sandbox-agent37/src/backend/snapshots.rs` and the capture
    outcome tests in
    `crates/sandbox-agent37/tests/agent37_control/snapshot_capture_tests.rs`.
    The options do not conflict. When both are chosen, apply them together.
    A definitive `402` also ends a request that the recovery race of that
    item could otherwise adopt. Neither item waits for the other.
  - `plans/follow-ups/e2b-capture-pauses-one-shot-source.md`: the same
    result question. A typed refusal of a one-shot E2B source before
    dispatch also needs a reason that is not temporary. Make one change of
    `SnapshotCaptureRefusal` for both. Neither item waits for the other.
  - `plans/follow-ups/agent37-snapshot-delete-races-new-revision.md`: a
    weaker link, the same file,
    `crates/sandbox-agent37/src/backend/snapshots.rs`. The changes do not
    conflict. Neither item waits for the other.
  - `plans/follow-ups/agent37-live-suite-first-run.md`: the first live run
    can confirm the Agent37 `402` capture reply, which options A and B
    assume. Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: options A and B edit
    the Agent37 doc that it splits. Do the split first, or in the same
    change.
- **Recommendation:** B. It reuses the billing reason, so one enum names
  each billing cause, and it keeps the rule that a definitive refusal ends
  recovery. Weigh D, because the Agent37
  mapping is deliberate and documented on `main`, and the capture decision
  recorded only quota. C best protects future mutation APIs.
- **Action:** ask the user, because B changes the Agent37 capture mapping,
  its doc sentence, and a test on `main`, and adds a billing result to a
  public boundary that the recorded capture decision limits to quota.
