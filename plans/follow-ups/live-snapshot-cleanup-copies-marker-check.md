# Live snapshot cleanup copies the marker check

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Added:** 2026-12-04, from branch `calummoore/instabox-live-tests-7gkj`,
  review round 1, finding 2 (its wider fix).
- **Location:**
  - Live cleanup:
    `crates/sandbox-instabox/tests/live_instabox/snapshot.rs:113-181`
    (`recover_pending_snapshot`) and `:235-238`
    (`snapshot_operation_marker`).
  - InstaBox adapter: `crates/sandbox-instabox/src/control/snapshots.rs:49-59`
    (`has_operation_marker` and `has_operation_marker_for`, both
    `pub(crate)`) and `crates/sandbox-instabox/src/backend/snapshots.rs:81-106`
    (`recover_snapshot_create`).
  - Shared recovery contract: `crates/sandbox-interface/src/backend.rs:120-132`
    (`BackendSnapshotRecovery`),
    `crates/sandbox-interface/src/conformance_resources/snapshots.rs:75-95`
    (`recover_pending_snapshots`), and `docs/sandbox-image-contract.md:46-47`.
  - Boat live cleanup: `crates/sandbox-boat/tests/live_boat/snapshot.rs:150-174`
    (`find_pending`).
- **Reason:** Each way to remove the copy changes the public API of the
  InstaBox adapter or the shared snapshot recovery contract, so it needs the
  user.

- **Terms:**
  - **Operation marker:** the `description` that an InstaBox snapshot capture
    sends, `sandbox-operation:<snapshot operation ID>`. The Saved Snapshots
    section of `docs/instabox-adapter.md` states it.
  - **Pending capture:** a snapshot capture that InstaBox still reports as
    `pending`. Exact recovery then returns `InProgress`, with no snapshot
    reference.
- **Background:**
  - The ignored live InstaBox tests capture snapshots. When exact recovery
    still returns `InProgress` at cleanup, `recover_pending_snapshot`
    (`crates/sandbox-instabox/tests/live_instabox/snapshot.rs:113-181`) reads
    `snapshot_inventory(source, correlation name)` to find the pending
    snapshot. It does so because `BackendSnapshotRecovery::InProgress`
    carries no reference (`crates/sandbox-interface/src/backend.rs:129`).
  - Inventory accepts any operation marker of the documented form. So a
    review of the live tests found that cleanup could delete a snapshot that
    another operation made. Its fix reads the sole candidate with the control
    client's `get_snapshot`. It requires the same ID, name, source, and the
    exact marker of the capture before it deletes the snapshot. On a mismatch
    it reports the snapshot and deletes nothing.
  - The test builds the marker with its own copy of the format,
    `snapshot_operation_marker` (`snapshot.rs:235-238`). The adapter's exact
    check, `Snapshot::has_operation_marker_for`, is `pub(crate)`
    (`crates/sandbox-instabox/src/control/snapshots.rs:57-59`). The adapter
    proves the pending capture by that check inside `recover_snapshot_create`
    and then drops its ID
    (`crates/sandbox-instabox/src/backend/snapshots.rs:94-101`).
  - The Boat live suite finds a pending capture by an operation suffix of the
    Boat snapshot name, in `find_pending`
    (`crates/sandbox-boat/tests/live_boat/snapshot.rs:150-174`). Commit
    `4889a5b` added it.
  - Agent37 has the same kind of copy. Since 5 December 2026 the Agent37
    template description is
    `operation=<operation ID> source=<instance ID> correlation=<correlation name>`,
    and the Agent37 live test builds that description itself to check the
    saved template
    (`crates/sandbox-agent37/tests/live_agent37/snapshot_tests.rs:164-173`).
  - The shared conformance harness reports reconciliation for a capture that
    is still pending at cleanup, and it deletes nothing
    (`recover_pending_snapshots`,
    `crates/sandbox-interface/src/conformance_resources/snapshots.rs:75-95`).
  - The image contract lets a caller use only snapshot-create recovery for an
    uncertain or in-progress capture. It says that zero candidates remain in
    progress (`docs/sandbox-image-contract.md:46-47`).
- **Problem:** The live cleanup keeps a second copy of the InstaBox marker
  check. A change of the marker format in the adapter alone makes the live
  cleanup report every pending capture instead of deleting it.
- **Impact if no action:** After such a change, a live run that ends while a
  capture is pending leaves that snapshot for a person to delete by hand. The
  copy cannot delete a wrong snapshot, because a mismatch deletes nothing.
- **Root question:** How does live cleanup prove that it owns a pending
  capture without its own copy of the adapter's marker check?
- **Options:**
  - **A.** Change nothing. The marker is a documented boundary format, the
    fake-server fixtures also hard-code it
    (`crates/sandbox-instabox/tests/instabox_control/support/snapshots.rs:15-18`),
    and a mismatch fails safe. Effort: Small.
  - **B.** Add a public InstaBox method that runs the recovery checks of
    name, source, one candidate, and exact marker. It returns the reference
    of the pending candidate. Or make `has_operation_marker_for` public. The
    live cleanup deletes only that reference. Effort: Small. Cost: a public
    adapter API that only tests use, which no requirement covers.
  - **C.** Let exact recovery return the proven reference of a pending
    capture. Effort: Medium.
    - `BackendSnapshotRecovery`
      (`crates/sandbox-interface/src/backend.rs:120-132`) gets `InProgress`
      with an optional snapshot, or a new `Pending` variant.
    - The live suites and the harness then delete only what create or
      recovery returns. The InstaBox live fallback in
      `recover_pending_snapshot` and the Boat live `find_pending` go.
    - The harness cleanup `recover_pending_snapshots`
      (`crates/sandbox-interface/src/conformance_resources/snapshots.rs:75-95`)
      can then delete a pending capture.
    - The recovery rule of `docs/sandbox-image-contract.md:46-47` changes
      with the type.
    - Cost: a breaking change of a public enum. 14 files in 4 crates match on
      `BackendSnapshotRecovery::InProgress` today, and each new match adds
      work to C.
- **Left out:**
  - A name derived from the operation. The decision of 3 December 2026 makes
    each capture mark its snapshot with the operation marker in
    `description`. It keeps a name derived from the operation only as a
    fallback, if a live run shows that InstaBox drops `description`. The live
    check of 3 December 2026 showed that InstaBox stores `description` and
    returns it in the read and the list. The Saved Snapshots section of
    `docs/instabox-adapter.md` states this rule.
  - A shared live ledger type that only a confirmed create or exact recovery
    can fill, for machines and snapshots. It needs B or C to fill it for a
    pending capture, so it adds no separate way to prove ownership.
- **Wider fix:** C. Recovery then owns the only proof of a pending capture
  for every adapter.
- **Previous examples:** The Boat live `find_pending`
  (`crates/sandbox-boat/tests/live_boat/snapshot.rs:150-174`) also finds a
  pending capture outside recovery, by its own name rule.
- **Related:**
  - `plans/follow-ups/live-loggers-print-raw-provider-codes.md`: the same
    cause. A live test copies an adapter rule that the adapter does not
    expose. Both items come from the same review round of the live tests.
    Neither item waits for the other.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: the same
    enum and the same recovery code. Its options B and C change the
    `Recovered` variant of `BackendSnapshotRecovery`
    (`crates/sandbox-interface/src/backend.rs:127`), and C here changes its
    `InProgress` variant (`:129`). Both items touch the recovery of the three
    adapters and
    `crates/sandbox-interface/src/conformance_resources/snapshots.rs`. Both
    rest on the snapshot rules of `docs/sandbox-image-contract.md`. So one
    user decision and one breaking change of the enum could carry both.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-snapshot-list-malformed-id.md`: the same
    `Snapshot` type with both marker checks
    (`crates/sandbox-instabox/src/control/snapshots.rs:27-86`) and the same
    `recover_snapshot_create`. Its option D changes `snapshots_by_name` and
    `matches_identity`
    (`crates/sandbox-instabox/src/backend/snapshots.rs:143-153` and
    `:163-165`), which B and C here use. Whichever change lands second keeps
    the other. Neither item waits for the other.
  - `plans/follow-ups/boat-live-cleanup-hides-unresolved-creates.md`: the
    same live snapshot cleanup. Its option A copies the unresolved report of
    `recover_pending_snapshot`
    (`crates/sandbox-instabox/tests/live_instabox/snapshot.rs:140-149`) into
    the Boat live cleanup, which keeps `find_pending`. C here makes recovery
    return the reference of a pending capture, which would let the Boat
    `find_pending` fallback go. Whichever change lands second keeps the
    other. Neither item waits for the other.
  - `plans/follow-ups/instabox-snapshot-list-name-filter-request.md`: when
    InstaBox ships a snapshot list `name` filter, that item changes
    `snapshots_by_name`, which B and C here use. The changes do not
    conflict.
- **Recommendation:** C. Recovery then proves a pending capture once for
  every adapter, and the copied check of InstaBox and the name rule of the
  Boat live suite both go. A is the cheapest choice, because the copy is a
  documented format and a mismatch deletes nothing.
- **Action:** ask the user, because C changes the shared snapshot recovery
  contract in `sandbox-interface` and `docs/sandbox-image-contract.md`, and
  no recorded user decision covers that change.
