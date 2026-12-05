# InstaBox snapshot rows with bad fields block snapshots

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 7, widened by
  the finding check of review finding 12.
- **Location:** `crates/sandbox-instabox/src/control/snapshots.rs:27-86`
  (`Snapshot`, `SnapshotStatus`, and `SnapshotList`) and `:158-161`
  (`list`), `crates/sandbox-instabox/src/backend/snapshots.rs:153-164`
  (`snapshots_by_name`), `:173-175` (`matches_identity`), and its callers:
  inventory at `:27-33`, create at `:65-68`, recovery at `:100-109`, and
  inspection at `:135`.
- **Reason:** The case needs a malformed or newer InstaBox reply, and the
  current code already prevents a wrong adoption.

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
  inventory row as retryable provider unavailability. `GET /v1/snapshots`
  returns every snapshot of the workspace, and the adapter decodes the whole
  list into `Snapshot` rows before it filters them by the correlation name.
  Each row needs `id`, `name`, `sourceMachineId`, and a `status` of
  `pending`, `ready`, or `failed`, the three values of the InstaBox OpenAPI
  document of 1 December 2026
  (`https://instabox.sh/docs/api-reference/openapi.yaml`). A row with a bad
  ID still decodes, because `id` is a `String`. After the name filter,
  inventory and recovery call `matches_identity`, which checks both that the
  snapshot ID is usable (`valid_snapshot_id`) and that the source machine
  matches. Recovery also requires the exact operation marker of its capture
  in `description`, and inventory and inspection require a marker of the
  form `sandbox-operation:<operation ID>`
  (`crates/sandbox-instabox/src/backend/snapshots.rs:30`, `:106`, `:136`). A
  valid same-name row that fails the source or the marker check is an
  identity conflict, and a fix must keep that result.
- **Problem:** Two cases. A same-name row with an unusable ID takes the path
  of a row from the wrong source: inventory returns
  `SnapshotReconciliationRequired`, and recovery returns
  `ReconciliationRequired`. A row with another name that has a new `status`
  value, or lacks a required field, fails the decode of the whole list, so
  every snapshot inventory and recovery call returns `BackendUnavailable`
  until that unrelated row changes.
- **Impact if no action:** A bad provider reply sends a caller to manual
  reconciliation, although a later read could succeed. A newer InstaBox
  server or one bad unrelated snapshot blocks every capture check and every
  recovery of the workspace.
- **Root question:** Which provider snapshot rows must decode and have a
  usable ID before the identity check, and what result does a row that does
  not give?
- **Options:**
  - **A.** Check the ID separately at both call sites and return retryable
    unavailability. Cost: it repeats the check, and the unrelated-row case
    stays. Effort: Small.
  - **B.** Validate every row of the list before names and sources are
    checked. Cost: one bad ID on an unrelated snapshot would then fail every
    snapshot call, which is a new rejection. Effort: Small.
  - **C.** A validated snapshot ID type at the control boundary. Cost: it
    changes the public control type and also checks every row. Effort:
    Medium.
  - **D.** Decode the list in two steps: read each row's `name` first, and
    decode the full row only when the name equals the correlation name. In
    `snapshots_by_name`, return `BackendUnavailable` when a same-name row
    does not decode or has an ID that `valid_snapshot_id` rejects, and when
    a row has no readable `name`. Ignore every other field of the rows with
    other names. Move the ID test out of `matches_identity` into the create
    check at `:65-68`, so that `matches_identity` compares only identity
    fields. Inspection stays safe, because it validates the requested ID
    (`:125`) and compares it (`:133`). Add to the inventory test
    `snapshot_absence_remains_in_progress_and_inventory_is_empty` and to the
    recovery test `snapshot_recovery_fences_wrong_sources_and_multiple_matches`
    (`crates/sandbox-instabox/tests/instabox_control/snapshot_recovery_tests.rs:24`
    and `:51`) a same-name row with a bad ID, and a row with another name and
    an unknown status; expect `BackendUnavailable` for the first and a normal
    result for the second. Cost: the public `InstaboxControlApi::list_snapshots`
    (`crates/sandbox-instabox/src/control/api.rs:46`) must take the name or
    return partly decoded rows, so its mock changes too; two more test cases;
    and the create check must keep its ID test. Effort: Small.
- **Left out:** Skipping a bad same-name row can hide a second candidate or
  make the inventory look empty. Skipping a row whose name cannot be read
  can hide the snapshot under recovery. A provider `name` filter on
  `GET /v1/snapshots` would return only the same-name rows, but InstaBox has
  none. On 3 December 2026 the user chose to ask InstaBox for one, and D is
  needed until InstaBox adds it.
- **Wider fix:** D, because one helper classifies the rows for both callers.
- **Previous examples:** E2B returns retryable unavailability for an
  unusable ID on every row of its page before it filters snapshots by name
  (`crates/sandbox-e2b/src/control/pagination.rs:82-85`). That is the rule of
  option B, but E2B reads source-scoped pages, so its check meets no row of
  another source. InstaBox lists the whole workspace, so D limits the check
  to the rows with the name.
- **Related:** `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`
  lists the causes of `BackendUnavailable`. D adds three causes: a same-name
  row that does not decode, a same-name row with a bad ID, and a row without
  a readable name. Today one bad unrelated row also gives a
  `BackendUnavailable` that no retry clears.
  `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`
  changes, under its option B, the recovered result that the same recovery
  function builds at `crates/sandbox-instabox/src/backend/snapshots.rs:113`.
  The changes do not conflict.
  `plans/follow-ups/boat-snapshot-list-skips-row-checks.md` records the
  same cause in Boat, a list row with a malformed identity that inventory
  drops instead of refusing. The two adapters share no code for it.
  `plans/follow-ups/instabox-snapshot-list-name-filter-request.md` asks
  InstaBox for the `name` filter that **Left out** names. Option D does not
  wait for that request.
- **Recommendation:** D. It checks only the rows that the transport rule
  covers, and it adds no new rejection.
- **Action:** fix after merge, apply D, because the cases need a malformed or
  newer provider reply, and the current path already prevents adoption.
