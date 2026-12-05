# Snapshot inventory drops earlier-name snapshots

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 2
  finding 57.
- **Location:** `crates/sandbox-boat/src/backend/snapshots.rs:18-38`
  (`inventory`), `:46-48` (the capture guard), and `:123-139` (`inspect`),
  `crates/sandbox-e2b/src/backend/snapshots.rs:17-39` (`inventory`) and
  `:116-145` (`inspect`), `crates/sandbox-e2b/src/control/pagination.rs:125-144`
  (`snapshot_has_name`), and
  `crates/sandbox-interface/src/capability_snapshots.rs:15-20`
  (`snapshot_inventory`).
- **Reason:** It affects only snapshots that an earlier adapter version
  saved, and exact inspection of such a snapshot still works.

- **Terms:**
  - **Correlation name:** the caller's saved name that groups the snapshots
    of one source for one purpose.
  - **Derived name:** the Boat snapshot name or the E2B snapshot alias
    `<c>-<o>`, built from a hash of the correlation name and from the
    operation ID.
  - **Earlier name form:** the correlation name itself as the Boat snapshot
    name or the E2B alias, which adapter versions before the derived name
    used.
  - **Capture guard:** the Boat create check that refuses a capture when the
    earlier inventory is not empty or the derived name exists.
- **Background:**
  - On 3 December 2026 the owner chose option B of the shared snapshot rule
    (decision 14): recovery proves creation by a stored marker or by a
    provider name derived from the operation. Boat and E2B store no marker,
    so each new capture uses the derived name. `<c>` is the first 24
    lowercase hex characters of the SHA-256 of the correlation name, and
    `<o>` is the operation ID as 32 lowercase hex characters.
  - Earlier versions saved each snapshot under the correlation name, for
    example on `origin/main` at commit `2a2ac83`.
  - Inspection accepts both forms. Boat accepts a name equal to the
    correlation name or of the derived form
    (`crates/sandbox-boat/src/backend/snapshots.rs:128-133`). E2B uses the
    filter `SnapshotNameFilter::Inspection`
    (`crates/sandbox-e2b/src/control/types.rs:117-122`), which accepts the
    earlier alias or the derived form
    (`crates/sandbox-e2b/src/backend/snapshots.rs:131-134`,
    `crates/sandbox-e2b/src/control/pagination.rs:138-141`). Commit
    `d8d030e` of 3 December 2026 gave only inspection the earlier form,
    after a review finding. Its message says: "Recovery and inventory still
    accept only the derived name."
  - Inventory reads only the derived form. Boat lists
    `GET /saved-snapshots?namePrefix=<c>-` and keeps the rows of the source
    with a derived name (`crates/sandbox-boat/src/backend/snapshots.rs:24-37`).
    E2B filters its source-scoped pages with
    `SnapshotNameFilter::CorrelationPrefix`
    (`crates/sandbox-e2b/src/backend/snapshots.rs:22-32`).
  - Create and recovery use only the derived name of their own operation.
    Boat reads that name (`crates/sandbox-boat/src/backend/snapshots.rs:46`,
    `:109`). E2B matches it with `SnapshotNameFilter::Exact`
    (`crates/sandbox-e2b/src/backend/snapshots.rs:64-75`,
    `crates/sandbox-e2b/src/control/client.rs:199-203`).
  - The shared trait says that inventory "Lists snapshots filtered to one
    source and opaque correlation name"
    (`crates/sandbox-interface/src/capability_snapshots.rs:15`).
  - Boat cannot filter its list by source. Its list reply gives each row a
    `createdAt` and lists the rows newest first, but `BoatSavedSnapshot`
    does not decode `createdAt` (`crates/sandbox-boat/src/control/types.rs:213-223`).
    The fake server sorts its list rows by `createdAt`
    (`crates/sandbox-boat/tests/boat_control/support/snapshot_routes.rs:39`).
    A Boat snapshot name has 1 to 63 lowercase
    letters, digits, or `-` and starts with a letter or a digit
    (`crates/sandbox-boat/src/transport/request.rs:183-189`). A save refuses
    the reserved names `latest`, `tree`, `pull`, `rm`, `save`, `current`,
    `self`, and `new` (`crates/sandbox-boat/src/control/snapshots.rs:77-80`).
  - The Boat and E2B crate READMEs tell callers to finish each capture
    before an upgrade (`crates/sandbox-boat/README.md:171-175`,
    `crates/sandbox-e2b/README.md:115-119`).
- **Problem:** Inventory searches only for derived names. For example, both
  adapters can inspect a saved `legacy-capture` snapshot by its known
  reference, but inventory for the same source and correlation omits it.
  Boat's capture guard then sees an empty earlier inventory while that
  snapshot exists.
- **Impact if no action:** Callers lose the discovery of completed snapshots
  after an upgrade. Boat can also start a second capture where the earlier
  inventory would have stopped it.
- **Root question:** Which snapshots of a source belong to a correlation
  after the name change, so that inventory, inspection, and the Boat capture
  guard give the same answer?
- **Options:**
  - **A.** Add the earlier name to the E2B inventory filter. Give Boat a
    second exact-name read, and merge the results in provider order. Cost:
    inventory and inspection keep two separate rules for which names
    belong to a correlation, which can drift apart again. Effort: Medium.
  - **B.** Share the correlation match between inventory and inspection in
    each adapter. Use both name forms for those reads, and keep recovery on
    the derived name of its own operation. Cost: each Boat inventory sends
    one more read, and an E2B inventory walks its pages with a wider filter.
    Effort: Medium. Build it with these six conditions:
    1. Boat reads the earlier name only when it is a valid Boat name and not
       a reserved name.
    2. Skip an earlier-form row of another source.
    3. Put the earlier-form row at a fixed place in the list, or decode
       `createdAt` and keep the newest-first order of the Boat list.
    4. E2B uses the both-forms filter, `SnapshotNameFilter::Inspection`, for
       inventory, keeps `Exact` for create and recovery, and removes
       `CorrelationPrefix` when nothing uses it.
    5. Change the inventory assertion of
       `crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs:65-76`,
       add an earlier-alias row to the test at
       `crates/sandbox-e2b/src/control/_tests_/control_pagination_tests.rs:60`,
       and update the two READMEs and the two protocol docs: the paragraph
       of `docs/boat-adapter.md`, section "Saved Snapshots", that starts
       "Snapshot create dispatches once", and the paragraph of
       `docs/e2b-adapter.md`, section "Transport And Reconciliation", that
       starts "Each capture gives its snapshot an alias". Each one says today
       that inventory returns only snapshots with a derived name.
    6. Make it one Boat inventory change with the fix of
       `plans/follow-ups/boat-snapshot-list-skips-row-checks.md`.
  - **C.** Move the earlier references into a versioned inventory that
    callers keep. It changes the integration contract and needs a migration
    of saved data. Effort: Large.
  - **D.** Keep inventory on the derived form, and document the break in
    `crates/sandbox-boat/README.md:171-175`,
    `crates/sandbox-e2b/README.md:115-119`, and the paragraph of
    `docs/juno-adoption.md`, section "Durable Image Orchestration", that
    starts "Finish each snapshot capture before the cutover". Cost: two
    membership rules, and an adapter exception to the trait. Effort: Small.
- **Left out:**
  - Recovery that adopts the earlier name: it undoes the operation identity
    check.
  - An unfiltered Boat account scan: it exposes the lookup to the size of the
    whole account inventory.
  - An inventory that fails on an earlier-form row: B is better on every
    point.
- **Wider fix:** B. Inventory and inspection use the same rule for which
  names belong to a correlation. In Boat, that rule also makes the provider
  reads of inventory.
- **Previous examples:** Commit `b46443c` of 22 September 2026 kept the
  reads of earlier E2B terminals when it added durable identity records.
- **Related:**
  - `plans/follow-ups/boat-snapshot-list-skips-row-checks.md`: the same Boat
    inventory code. One Boat inventory change carries both fixes, and the
    added read of the earlier name gets its row check through the read
    reply.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: the
    earlier inventory that B widens is the list that that item guards. The
    changes do not conflict.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: under its
    option B, the new Boat read of the earlier name must state what its 404
    proves, here that no earlier-form snapshot exists.
- **Recommendation:** B, with its six conditions. It keeps discovery through
  the current API and keeps recovery tied to the capture operation. Choose D
  only if the user accepts the break.
- **Action:** fix after merge, apply B, because it affects only snapshots
  saved before the upgrade, exact inspection still works, and the project is
  not in production.
