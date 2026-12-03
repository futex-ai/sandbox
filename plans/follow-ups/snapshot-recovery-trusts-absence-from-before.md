# Snapshot recovery trusts absence from the before inventory

- **Severity:** High. **Likelihood:** Rare. **Effort:** Large. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`. The finding check of review
  finding 1 found this class in Boat and E2B, outside that branch's scope.
- **Location:** `docs/sandbox-image-contract.md:31-35` (Durable Image
  Phases), `crates/sandbox-boat/src/backend/snapshots.rs:94-114`
  (`recover`), `crates/sandbox-e2b/src/backend/snapshots.rs:58-94`
  (`recover`).
- **Reason:** The fix changes a requirement of the shared snapshot contract,
  which the user decides.

- **Terms:**
  - **Correlation name:** the opaque name that the caller records before a
    snapshot capture.
  - **`before` inventory:** the matching snapshots that the caller reads and
    stores before it dispatches the capture.
  - **Recovery:** `recover_snapshot_create`, the read-only call that finds
    the snapshot of an uncertain capture.
- **Background:** The shared image contract says that snapshot recovery
  treats zero candidates as in progress and multiple candidates as
  reconciliation. The adapters count a candidate as new when it is absent
  from the `before` inventory and matches the correlation name and the
  source. The reference caller in
  `crates/sandbox-interface/src/conformance_resources/ledger.rs` calls
  recovery after every create result, also after an error, and tracks the
  recovered snapshot for deletion.
- **Problem:** Absence from the `before` inventory does not prove that this
  capture made the candidate. Boat recovery adopts the one snapshot with the
  name and the requested source (`crates/sandbox-boat/src/backend/snapshots.rs:94-114`),
  and E2B recovery counts every same-correlation snapshot that is not in
  `before` as new (`crates/sandbox-e2b/src/backend/snapshots.rs:58-94`). So a
  capture whose request was lost, together with another request's snapshot
  of the same name and source, gives one candidate that recovery adopts.
- **Impact if no action:** A caller can restore another request's disks, or
  delete a snapshot that it did not create.
- **Root question:** What must snapshot recovery prove before it adopts a
  candidate as the snapshot of this capture?
- **Options:**
  - **A.** Keep the rule, and state in `docs/sandbox-image-contract.md` that
    each capture must use a correlation name that no other capture uses. The
    code already assumes it: the shared request field is an "Opaque provider
    correlation name derived from the operation ID"
    (`crates/sandbox-interface/src/backend.rs:95`), Boat's
    `BoatSaveSnapshot.name` doc comment says "Stable unique correlation name
    owned by this operation" (`crates/sandbox-boat/src/control/types.rs:209`),
    and the shared probes build `sandbox-conformance-<new operation ID>`
    (`crates/sandbox-interface/src/conformance_probes.rs:59`). Cost: the
    safety rests on every caller, and a person can still make a same-name
    snapshot. Effort: Small.
  - **B.** State in `docs/sandbox-image-contract.md` that recovery must prove
    that the operation created the candidate, by a marker that the provider
    stores or by a provider name derived from the operation, and that
    absence from `before` is not proof. Apply it in each adapter. Cost: Boat
    uses the snapshot name as its provider reference
    (`crates/sandbox-boat/src/backend/snapshots.rs:28`), its inspection
    requires the reference to equal the correlation name (`:121-123`), and
    inventory and inspection get no operation ID, so Boat needs a new name
    scheme. E2B needs a check of what its snapshot API can store. Effort:
    Large.
- **Left out:** A read just before dispatch leaves a gap and does not stop
  recovery after a refused create. Fewer than three approaches are real,
  because only the shared rule or each caller can hold the proof.
- **Wider fix:** B, because it holds whatever names callers or people
  choose, while A depends on each caller.
- **Previous examples:** The InstaBox case in
  `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`.
- **Related:** `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`
  is the InstaBox case. Its option D is option B here, so one answer settles
  both. `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md` proposes
  a typed capture refusal that changes the same rule of
  `docs/sandbox-image-contract.md:31-35`, step 4 of Durable Image Phases,
  which allows only snapshot-create recovery after an uncertain dispatch,
  and the snapshot path of
  `crates/sandbox-interface/src/conformance_resources/ledger.rs`; one shared
  contract change can carry both, and neither waits for the other.
  `plans/follow-ups/instabox-large-snapshot-inventory.md` changes how
  InstaBox recovery reads the snapshot list that this rule checks; under its
  recommended option, neither item waits for the other.
- **Recommendation:** B. It makes recovery safe whatever names callers
  choose.
- **Action:** ask the user, because B changes a requirement of the shared
  snapshot contract.
