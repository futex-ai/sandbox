# Agent37 snapshot recovery lacks operation proof

- **Severity:** High. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 1, finding 48,
  and its finding check. The check added options D, E, and F. This item
  also holds the earlier item `agent37-snapshot-description-lacks-ids.md`
  of 2026-12-02, from the branch `calummoore/agent37-sandbox-provider-jnf8`.
  That item graded the same gap Low before the shared contract required
  operation proof. Its option A is close to option E here, its option B is
  part of option B here, and its option C is under **Left out**. Review
  round 2 of `calummoore/instabox-sandbox-provider-egfl` found the same gap
  again on 2026-12-05, as finding 53, with no new fact.
- **Location:** `docs/sandbox-image-contract.md:15-22`,
  `docs/agent37-adapter.md:597-655`,
  `crates/sandbox-agent37/src/control/templates.rs:99-102`,
  `crates/sandbox-agent37/src/backend/snapshot_identity.rs:41-42`,
  `crates/sandbox-agent37/src/backend/snapshot_identity.rs:51-68`,
  `crates/sandbox-agent37/src/backend/snapshot_identity.rs:73-114`,
  `crates/sandbox-agent37/src/backend/snapshots.rs:46-51`,
  `crates/sandbox-agent37/src/backend/snapshots.rs:68-87`,
  `crates/sandbox-agent37/src/snapshot_name.rs:20-42`,
  `crates/sandbox-interface/src/backend.rs:88-100`,
  `crates/sandbox-interface/src/conformance_probes.rs:52`,
  `crates/sandbox-agent37/tests/agent37_control/snapshot_fixture.rs:14`,
  `crates/sandbox-agent37/tests/agent37_control/snapshot_access_tests.rs:258`,
  `crates/sandbox-agent37/tests/live_agent37/snapshot_tests.rs:164`.
- **Reason:** The fix changes the stored Agent37 template description
  format and the recovery of captures that use it. That code is on `main`
  and outside the scope of the branch that found the gap, and deferral with
  a documented deviation is a real alternative.

- **Terms:**
  - **Correlation name:** a name that the caller supplies to group the
    snapshot inventory of a source sandbox. The field comment says that it
    is derived from the operation ID (`backend.rs:96`), but no code here
    derives it, and the contract does not rely on it.
  - **Snapshot template:** the Agent37 workspace template that holds one
    saved snapshot. Its provider reference is `<name>@1`.
  - **Operation ID:** the durable handle of one snapshot create, in
    `BackendCreateSnapshotRequest::operation_id`
    (`crates/sandbox-interface/src/backend.rs:93`).
- **Background:**
  - The shared contract requires that snapshot recovery adopts a candidate
    only when it proves that this operation created it
    (`docs/sandbox-image-contract.md:15-22`). The proof is a marker that the
    provider stores with the snapshot at creation, or a provider name
    derived from the operation. The contract says: "A rule that each caller
    choose a unique correlation name is not enough, because it cannot stop a
    person or another caller."
  - Commits `4889a5b` and `36e0ead` added that proof for Boat, E2B, and
    InstaBox. The Agent37 adapter came from `main` and predates the rule.
  - Agent37 derives the template name from a digest of the backend ID, the
    source instance, and the correlation name
    (`crates/sandbox-agent37/src/snapshot_name.rs:20-42`). The description
    is exactly `source=<instance ID> correlation=<correlation name>`
    (`snapshot_identity.rs:41-42`, `docs/agent37-adapter.md:603-610`).
  - The capture request of the adapter sends only `name` and `description`
    (`crates/sandbox-agent37/src/control/templates.rs:99-102`). The earlier
    work recorded that the Agent37 snapshot request takes no other field,
    such as metadata. The provider page is linked at
    `docs/agent37-adapter.md:675`.
  - `BackendCreateSnapshotRequest` carries the consumer `snapshot_id` and
    the `operation_id` (`crates/sandbox-interface/src/backend.rs:88-100`).
    Recovery gets that whole request. The inventory and inspection requests
    carry no operation ID. They carry the source and the correlation, and
    inspection also carries the provider reference.
  - Recovery (`snapshots.rs:68-87`) reads the template by name and adopts it
    when the name, the description, and a single revision 1 match
    (`snapshot_identity.rs:73-114`). It never reads `request.operation_id`.
  - Create reads the name first. When a template already has that name, it
    sends no capture and returns delivery-ambiguous (`snapshots.rs:46-51`),
    so the caller then uses recovery.
  - Deletion parses the description back, derives the name again, and
    requires a single revision 1 (`snapshot_identity.rs:51-68`).
  - An Agent37 sandbox create already stores the operation, sandbox, and
    correlation values in its metadata
    (`crates/sandbox-agent37/src/backend/identity.rs:96-98`), so sandbox
    recovery checks the full request identity.
  - The correlation is free text with inner spaces.
    `proves_snapshot_identity` parses it with
    `split_once(" correlation=")` (`snapshot_identity.rs:60`).
  - `docs/agent37-adapter.md` lists, under "Assumptions That Need A Live
    Run", fact 9: "A template `description` comes back exactly". The
    current check already depends on it. The Agent37 limit on the length of
    a description is unknown.
- **Problem:** Agent37 recovery uses neither the operation ID nor a marker
  tied to it. A second capture with the same source and correlation can
  appear after the inventory read of the first request. Recovery of the
  first request then adopts that template. The first request can even take
  the existing-name path of create and send no capture at all.
- **Impact if no action:** The caller can restore the wrong image, or delete
  the snapshot of another operation during cleanup.
- **Root question:** How does Agent37 prove that a saved snapshot came from
  the capture operation that it recovers?
- **Options:**
  - **A.** Record the operation ID in a versioned template description, and
    compare it during recovery. Keep inspection and deletion working for
    references in the old format. A pending capture with the old
    description requires reconciliation. Effort: Small.
  - **B.** Derive new template names from the durable operation ID, and use
    the workspace template inventory to keep the lookup by source and
    correlation. Keep the old reference format readable. This changes the
    naming and inventory paths. Effort: Medium.
    - The earlier item proposed a narrower form: add the IDs to the name
      digest and keep the description. A template then still does not show
      its IDs.
    - A name for each operation also narrows the race of
      `plans/follow-ups/agent37-snapshot-delete-races-new-revision.md`.
  - **C.** Require each adapter to build a shared proof value from the
    recorded request and the provider marker or name before it returns a
    recovered snapshot. This changes the shared recovery API and all four
    adapters. Effort: Large.
  - **D.** Add a conformance probe in `sandbox-interface`, and use it
    together with A, B, or E. Effort: Medium.
    - A second request with the same source and correlation, but another
      operation ID, captures first. Recovery of the first request must then
      not return `Recovered` with that reference.
    - Extend the snapshot probe `exercise_snapshots`
      (`crates/sandbox-interface/src/conformance_probes.rs:52`).
    - Run the probe in the offline conformance tests of all four adapters:
      `crates/sandbox-agent37/tests/agent37_control/snapshot_probe_tests.rs`,
      `crates/sandbox-boat/tests/boat_control/conformance_tests.rs`,
      `crates/sandbox-instabox/tests/instabox_control/snapshot_probe_tests.rs`,
      and `crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs`.
    - Risk: the fake server of each adapter needs a script for the new
      sequence.
  - **E.** A without a version and without a reader for the old format.
    Effort: Small.
    - The description becomes
      `operation=<operation ID> source=<instance ID> correlation=<correlation name>`.
      The operation goes before the correlation, because the correlation is
      free text.
    - Recovery and the match of a capture reply require the exact
      operation. Inventory and inspection parse the description and check
      the source and the correlation only, because their requests carry no
      operation ID.
    - A template in the old format fails closed: its deletion returns
      `SnapshotReconciliationRequired`. The project is not in production,
      and the Agent37 live suite has never run
      (`plans/follow-ups/agent37-live-suite-first-run.md`), so no deployment
      holds old templates.
    - Optional: also record the consumer snapshot ID, as the earlier item
      proposed, so that a template read shows which consumer snapshot made
      it. The operation ID alone meets the contract. A longer description
      must fit the unknown Agent37 length limit.
    - Update the snapshot rules of the section "Saved Snapshots" of
      `docs/agent37-adapter.md` (`:597-655`) and its rule for the
      description format.
    - Update the tests that build the old description:
      `snapshot_fixture.rs:14`, `snapshot_access_tests.rs:258`, and the
      live test `snapshot_tests.rs:164`. The same test change applies to A.
  - **F.** Keep the Agent37 code, and record a known deviation from the
    snapshot rule in `docs/agent37-adapter.md`. Fix the code later. Effort:
    Small. Until the fix lands, a shipped adapter breaks the contract.
- **Left out:**
  - Require unique correlation names from the caller. Recovery still cannot
    identify the capture operation from the provider record, and the
    contract rejects this rule in so many words.
  - A metadata marker. The Agent37 capture call accepts only `name` and
    `description`.
  - Turn off Agent37 snapshots until a fix lands. It fails the goal of
    usable snapshots.
  - Change nothing. It breaks the contract rule of operation proof, which
    stays.
  - A separate decision for the existing-name path of create. With
    operation proof, the recovery that follows fails closed, so the path
    needs no separate approach.
- **Wider fix:** D. In C, each adapter still builds its own proof value and
  can build it wrongly. D tests what every adapter does, so it catches the
  class in any form, with no change of the shared API.
- **Previous examples:** Commits `4889a5b` and `36e0ead` added operation
  proof for Boat, E2B, and InstaBox. The earlier item
  `plans/follow-ups/agent37-snapshot-description-lacks-ids.md`, on `main`
  since commit `8b80191`, recorded the description format and its missing
  IDs. This item replaces it.
- **Related:**
  - `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`: the same
    cause. The Agent37 adapter predates two contract rules of the InstaBox
    branch: this proof rule and the one-shot wake rule. The fixes do not
    depend on each other. If the user defers one with option F here, the
    same choice should apply to the other.
  - `plans/follow-ups/agent37-snapshot-delete-races-new-revision.md`: the
    same code, `snapshots.rs`. Option B here narrows that race. Options A
    and E do not change it. Neither item waits for the other.
  - `plans/follow-ups/shared-create-identity-builder.md`: the same question
    for sandbox creates, which request values recovery can check. Neither
    item waits for the other.
  - `plans/follow-ups/agent37-live-suite-first-run.md`: its fact 9, that a
    template `description` comes back exactly, decides whether options A
    and E can work.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: options A, B, E, and F
    edit the Agent37 doc that it splits. Do the split first, or in the same
    change.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: the same
    shared recovery result. Its option B gives `Recovered` a proven type,
    which is close to option C here, and its option A checks recovery in the
    shared capture step, which is close to option D here. Both items change
    `crates/sandbox-interface/src/backend.rs`. If the user chooses a shared
    proof, make one change for both. Neither item waits for the other.
  - `plans/follow-ups/live-snapshot-cleanup-copies-marker-check.md`: a
    weaker link. Options A and E add an operation marker, and the Agent37
    live test builds the description itself (`snapshot_tests.rs:164`), the
    kind of copy that item records. Neither item waits for the other.
  - `plans/follow-ups/agent37-capture-hides-billing-refusal.md`: the same
    code. Both fixes change `create_snapshot` in
    `crates/sandbox-agent37/src/backend/snapshots.rs` and the capture outcome
    tests in
    `crates/sandbox-agent37/tests/agent37_control/snapshot_capture_tests.rs`.
    When both are chosen, apply them together. A definitive `402` there also
    ends a request that the recovery race here could otherwise adopt. Neither
    item waits for the other.
- **Recommendation:** E. It uses the same in-adapter marker as A, drops the
  compatibility path that the project status does not need, and fixes the
  field order for the free-text correlation. Choose A only if old templates
  must stay deletable. D best protects the codebase against another adapter
  that omits the proof.
- **Action:** ask the user, because E changes the stored Agent37
  description format and the recovery of captures that use it, and F, a
  deferral with a documented deviation, is a real alternative.
