# InstaBox snapshot rows with bad IDs force reconciliation

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 7.
- **Location:** `crates/sandbox-instabox/src/backend/snapshots.rs:142-152`
  (`snapshots_by_name`), `:162-164` (`matches_identity`), and its callers:
  inventory at `:27-33`, create at `:65`, recovery at `:93-99`, and
  inspection at `:125`.
- **Reason:** The case needs a malformed InstaBox reply, and the current
  code already prevents a wrong adoption.

- **Terms:**
  - **Correlation name:** the opaque name that the caller records before a
    snapshot capture. The adapter sends it as the InstaBox snapshot name.
  - **`ReconciliationRequired`:** the snapshot recovery result that sends the
    caller to resolve a terminal identity conflict by hand.
  - **`SnapshotReconciliationRequired`:** the shared error with the same
    meaning, returned by inventory and inspection.
  - **`BackendUnavailable`:** the shared retryable error for a provider
    failure.
- **Background:** `docs/sandbox-transport-safety.md:28` treats an invalid
  inventory row as retryable provider unavailability. Snapshot inventory and
  recovery filter the full `GET /v1/snapshots` list by the correlation name,
  then call `matches_identity`, which checks both that the snapshot ID is
  usable (`valid_snapshot_id`) and that the source machine matches. A row
  with a bad ID still decodes, because `id` is a `String`
  (`crates/sandbox-instabox/src/control/snapshots.rs:22-31`).
- **Problem:** A same-name row with an unusable ID takes the same path as a
  row from the wrong source. Inventory returns
  `SnapshotReconciliationRequired`, and recovery returns
  `ReconciliationRequired`.
- **Impact if no action:** A bad provider reply sends a caller to manual
  reconciliation, although a later read could succeed.
- **Root question:** Which provider snapshot rows must have a usable ID
  before the identity check, and what result does a row without one give?
- **Options:**
  - **A.** Check the ID separately at both call sites and return retryable
    unavailability. Cost: it repeats the check. Effort: Small.
  - **B.** Validate every row of the list before names and sources are
    checked. Cost: one bad ID on an unrelated snapshot would then fail every
    snapshot call, which is a new rejection. Effort: Small.
  - **C.** A validated snapshot ID type at the control boundary. Cost: it
    changes the public control type and also checks every row. Effort:
    Medium.
  - **D.** In `snapshots_by_name`, after the name filter, return
    `BackendUnavailable` when a same-name row has an ID that
    `valid_snapshot_id` rejects. Move the ID test out of `matches_identity`
    into the create check at line 65, so that `matches_identity` compares
    only identity fields. Inspection stays safe, because it validates the
    requested ID (`:115`) and compares it (`:123`). Rows with other names
    stay ignored. Add a same-name row with a bad ID to the inventory test
    and to the recovery test, and expect `BackendUnavailable` from both.
    Cost: two more test cases, and the create check must keep its ID test.
    Effort: Small.
- **Left out:** Skipping a bad same-name row can hide a second candidate or
  make the inventory look empty.
- **Wider fix:** D, because one helper classifies the rows for both callers.
- **Previous examples:** None found. E2B returns retryable unavailability for
  an unusable ID before it filters snapshots by name
  (`crates/sandbox-e2b/src/control/pagination.rs:72-75`), which is the model
  of the fix.
- **Related:** `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`
  changes the same recovery check. Keep the order: a row with an unusable ID
  is retryable, and a valid row that fails identity is a conflict.
- **Recommendation:** D. It checks only the rows that the transport rule
  covers and adds no new rejection.
- **Action:** fix after merge, apply D, because the case needs a malformed
  provider reply and the current path already prevents adoption.
