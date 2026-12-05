# Recovery of earlier snapshots has no shared guard

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Code structure.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 1:
  the wider fix that the check of finding 1 split off.
- **Location:**
  `crates/sandbox-interface/src/conformance_resources/snapshots.rs:15-72`
  (`create_snapshot`, the shared capture step) and `:97-114`
  (`track_snapshot`), `crates/sandbox-interface/src/backend.rs:102-132`
  (`BackendSnapshotCreateOutcome` and `BackendSnapshotRecovery`), and the
  snapshot recovery of each adapter:
  `crates/sandbox-boat/src/backend/snapshots.rs:101-121`,
  `crates/sandbox-e2b/src/backend/snapshots.rs:41-100` (create, recovery,
  and `complete_snapshot`), and
  `crates/sandbox-instabox/src/backend/snapshots.rs:81-106`.
- **Reason:** Each option needs the user: A adds a test for the class, and B
  and C override public APIs that `origin/main` already has.

- **Terms:**
  - **Earlier inventory:** the `before` field of a snapshot create request,
    the snapshots of the source and correlation that the caller read before
    dispatch (`crates/sandbox-interface/src/backend.rs:99`).
  - **Recovery:** `recover_snapshot_create`, the recover-only read that
    returns `Recovered`, `InProgress`, or `ReconciliationRequired` for an
    uncertain capture.
  - **Shared capture step:** `ConformanceResources::create_snapshot`, the
    `sandbox-interface` code with which each snapshot probe dispatches,
    recovers, and records one capture.
  - **Snapshot probe:** a shared conformance function that captures a
    snapshot, such as `exercise_snapshots` or the complete harness
    `exercise_backend`.
  - **Test for the class:** a test that catches every case of a defect
    class, here every adapter whose recovery adopts a listed snapshot.
- **Background:**
  - `docs/sandbox-image-contract.md:15-22` says that recovery adopts a
    candidate only when it proves that this operation created it, by a
    marker that the provider stores or by a provider name derived from the
    operation. A snapshot that the earlier inventory lists existed before
    the dispatch, so this operation did not create it.
  - Each adapter refuses such a snapshot today, on create and on recovery.
    Boat and InstaBox create refuse a nonempty earlier inventory before
    dispatch (`crates/sandbox-boat/src/backend/snapshots.rs:46`,
    `crates/sandbox-instabox/src/backend/snapshots.rs:45-47`), and their
    recovery returns `ReconciliationRequired` for it before any request
    (`crates/sandbox-boat/src/backend/snapshots.rs:106-108`,
    `crates/sandbox-instabox/src/backend/snapshots.rs:87-89`). E2B create
    and recovery share one check, `complete_snapshot`
    (`crates/sandbox-e2b/src/backend/snapshots.rs:88-100`): a reference that
    the earlier inventory lists gives no completion, and the adapter sends
    no connect for the source. Create then returns `DeliveryAmbiguous`, so that recovery
    decides (`:51-54`), and recovery returns `ReconciliationRequired`
    (`:78-83`).
  - Each adapter pins this in its own test:
    `existing_name_wrong_source_and_failed_save_preserve_identity_without_post`
    (`crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs:111`),
    `snapshot_create_and_recovery_send_no_connect_for_a_reference_in_before`
    (`crates/sandbox-e2b/src/backend/_tests_/snapshot_completion_tests.rs:19`),
    and `snapshot_capture_refuses_nonempty_inventory_before_dispatch`
    (`crates/sandbox-instabox/tests/instabox_control/snapshot_capture_tests.rs:178`).
  - The shared capture step refuses to record a listed snapshot on create,
    on recovery, and on the final recovery of cleanup, and the probe then
    fails with `SnapshotReconciliationRequired`
    (`conformance_resources/snapshots.rs:23`, `:39`, `:80-84`, and
    `:103-105`). The test
    `snapshots_from_before_inventory_are_rejected_and_never_deleted`
    (`crates/sandbox-interface/src/_tests_/conformance_snapshot_recovery_tests.rs:87`)
    pins it with a mock adapter.
  - The docs state these rules. `docs/sandbox-conformance.md`, section
    "Recovery And Cleanup", states the rule of the shared capture step.
    `docs/boat-adapter.md`, section "Saved Snapshots", and
    `docs/e2b-adapter.md`, section "Transport And Reconciliation", state the
    rule of each adapter for a snapshot that the earlier inventory lists.
  - Each probe reads the earlier inventory of a new correlation name, such
    as `sandbox-conformance-<operation ID>`, before its capture
    (`crates/sandbox-interface/src/conformance_probes.rs:59-62`,
    `crates/sandbox-interface/src/conformance.rs:148-152`, and
    `crates/sandbox-interface/src/conformance_image.rs:87-90`). That
    inventory is empty.
  - Boat runs `exercise_snapshots` and the complete harness on its fake
    server (`crates/sandbox-boat/tests/boat_control/conformance_tests.rs:33`
    and `complete_conformance_tests.rs:26`). E2B runs the complete harness
    on mocks
    (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs:196`).
    InstaBox runs `exercise_snapshots` on its fake server
    (`crates/sandbox-instabox/tests/instabox_control/snapshot_probe_tests.rs:19`).
  - `BackendSnapshotRecovery::Recovered` holds a plain `BackendSnapshot`
    (`backend.rs:127`), which any code can build. The three adapters build
    it at `crates/sandbox-boat/src/backend/snapshots.rs:118`,
    `crates/sandbox-e2b/src/backend/snapshots.rs:82`, and
    `crates/sandbox-instabox/src/backend/snapshots.rs:103`. Nine test sites
    build it:
    - `crates/sandbox-interface/tests/backend_conformance/alternate_backend.rs:174`
    - `crates/sandbox-interface/src/_tests_/conformance_partial_tests.rs:39`
    - `crates/sandbox-interface/src/_tests_/conformance_snapshot_recovery_tests.rs:118`,
      `:206`, and `:251`
    - `crates/sandbox-boat/tests/boat_control/snapshot_tests.rs:203`
    - `crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs:60`
      and `:158`
    - `crates/sandbox-e2b/src/control/_tests_/control_pagination_tests.rs:189`
  - `BackendSnapshotCreateOutcome::Created` also holds a plain
    `BackendSnapshot` (`backend.rs:109`). The three adapters build it at
    `crates/sandbox-boat/src/backend/snapshots.rs:88`,
    `crates/sandbox-e2b/src/backend/snapshots.rs:53`, and
    `crates/sandbox-instabox/src/backend/snapshots.rs:64`. Test sites build
    it too, for example
    `crates/sandbox-interface/src/_tests_/conformance_partial_tests.rs:30`
    and `crates/sandbox-interface/src/_tests_/conformance_snapshot_recovery_tests.rs:105`.
  - These sites read one of the two results and change when its payload
    type changes:
    - `crates/sandbox-interface/src/conformance_resources/snapshots.rs:22`,
      `:38`, and `:79`
    - `crates/sandbox-instabox/tests/instabox_control/snapshot_capture_tests.rs:56`
      and `:159`
    - `crates/sandbox-instabox/tests/instabox_control/snapshot_probe_tests.rs:56`
    - `crates/sandbox-instabox/tests/instabox_control/snapshot_recovery_tests.rs:151`
    - `crates/sandbox-boat/tests/boat_control/snapshot_tests.rs:72`
    - the live tests, which their features gate:
      `crates/sandbox-e2b/tests/live_e2b/support.rs:149`,
      `crates/sandbox-e2b/tests/live_e2b/lifecycle.rs:152`, and
      `crates/sandbox-boat/tests/live_boat/snapshot.rs:58` and `:197`
  - `CLAUDE.md` says that breaking changes are acceptable when they improve
    correctness, because the project is not in production.
  - Agent37 recovery, which the **Location** leaves out, proves the
    operation since 5 December 2026: the template description records the
    operation ID, and recovery adopts a template only when it names the
    operation of the request
    (`crates/sandbox-agent37/src/backend/snapshots.rs:70-88`). The user chose
    that adapter fix over two shared fixes. One was a shared proof value
    that each adapter builds before it returns a recovered snapshot, close
    to option B here. The other was a shared conformance probe in which a
    second request with the same source and correlation, but another
    operation ID, captures first, and recovery of the first request must not
    return `Recovered` with that reference. That probe is close to option A
    here and could join it.
- **Problem:** No probe gives recovery a nonempty earlier inventory, so the
  check of the shared capture step never meets an adapter's answer for a
  listed snapshot. No type stops an adapter from returning one either.
  Commit `4889a5b` of 3 December 2026 made Boat recovery return such a
  snapshot, and E2B recovery adopt it and reconnect its source. Every test
  and probe passed, because the tests of both adapters were changed to
  expect it, and only a review found the defect.
- **Impact if no action:** A new adapter, or a later change to one of the
  three, can adopt a snapshot that existed before the capture, and no
  shared test fails. A caller can then restore a stale disk, or delete a
  snapshot that another operation owns.
- **Root question:** How does the shared code make sure that no adapter's
  create or recovery result is a snapshot that the earlier inventory lists?
- **Options:**
  - **A.** Check it in the shared capture step. After recovery returns a
    snapshot, call recovery once more with the same request and an earlier
    inventory that lists that snapshot. The probe fails unless the result
    is `ReconciliationRequired` or `InProgress`. Add a mock-adapter test
    that adopts the listed snapshot and expects the failure, and state the
    check in `docs/sandbox-conformance.md`. Each adapter that runs a
    snapshot probe gets the check. The E2B harness mock answers every
    snapshot list call already
    (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs:126-127`).
    Cost: an adapter that runs no snapshot probe is not
    checked, and the check sees only the result, not a side effect before
    it, such as a reconnect. Effort: Medium.
  - **B.** Make `BackendSnapshotRecovery::Recovered` hold a new type with a
    private field, which only a method of `BackendCreateSnapshotRequest`
    builds. That method refuses a snapshot that the earlier inventory lists.
    The compiler then routes every recovered result of every adapter
    through that method, also for an adapter without a snapshot probe, and
    the method checks the list at run time. Change the three adapter sites
    and the nine test sites above, and each consumer that reads the result.
    Cost: it changes a public type of `sandbox-interface`, and each new site
    that builds a recovered result before the change adds work to it. It
    does not stop a side effect before the result is built, such as the E2B
    reconnect, and it does not cover the create result. Effort: Medium.
  - **C.** Apply B, and also make `BackendSnapshotCreateOutcome::Created`
    hold the proven type, built by the same method of
    `BackendCreateSnapshotRequest`, which refuses a listed reference for
    every adapter. Change the three adapter sites and the test sites of the
    create result above too. Cost: it changes a second public type of
    `sandbox-interface`. It does not check the provider alias, which stays
    in each adapter, for example the E2B create reply check at
    `crates/sandbox-e2b/src/control/client.rs:199-203`. Effort: Medium.
- **Left out:**
  - Only the regression test of each adapter: commit `4889a5b` changed the
    Boat and E2B tests to expect the wrong result, and a new adapter must
    remember to add its own.
  - E2B create refusing a nonempty earlier inventory before dispatch: E2B
    allows several snapshots for one correlation, and E2B create on
    `origin/main` does the same. E2B create still dispatches, and since
    3 December 2026 it returns `DeliveryAmbiguous` when its reply names a
    listed snapshot.
  - A second inventory read just before dispatch: another capture can still
    start after it.
- **Wider fix:** C. One constructor for every create and recovery result
  removes the wrong case for every adapter. B covers only the recovery
  result, and A is the detection fix of the same class.
- **Previous examples:** Commit `4889a5b` of 3 December 2026, above. After
  the review of that day found it, the same branch restored the Boat and
  E2B checks and added the check of the shared capture step. The second
  review of the same day found that an E2B create reply could also report
  a listed snapshot and reconnect its source. The branch then gave E2B
  create and recovery one check, `complete_snapshot`. InstaBox recovery
  has had its check since commit `256f0a9` of 1 December 2026.
  Commit `71cdf4d` of 3 December 2026 added the shared rule of
  `docs/sandbox-image-contract.md:15-22`, which the owner chose that day,
  after review findings that recovery could adopt the snapshot of another
  request.
- **Related:**
  - `plans/follow-ups/instabox-snapshot-list-malformed-id.md`: it changes
    InstaBox recovery at `crates/sandbox-instabox/src/backend/snapshots.rs:90-99`,
    in the same function that B changes at `:103`. The changes do not
    conflict.
  - `plans/follow-ups/snapshot-inventory-drops-earlier-names.md`: the
    earlier inventory that its option B widens is the list that this item
    guards. The changes do not conflict.
  - `plans/follow-ups/boat-snapshot-list-skips-row-checks.md`: the same test
    file, `crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs`,
    where that item adds a case and B and C change `:60` and `:158`. The
    changes do not conflict.
  - `plans/follow-ups/image-probe-needs-unrelated-capabilities.md`: a weaker
    link, the same file, `crates/sandbox-interface/src/conformance_image.rs`.
    Its option A exports the image probe, with the earlier inventory read at
    `:87-90` that this item cites, unchanged. Neither item waits for the
    other.
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: the same
    harness flow. Option A here adds a check to the shared capture step that
    `exercise_backend` runs after its earlier inventory read
    (`crates/sandbox-interface/src/conformance.rs:148-152`). Options B and C
    there regroup that flow. Whichever change lands second keeps the other.
    Neither item waits for the other.
  - `plans/follow-ups/e2b-capture-pauses-one-shot-source.md`: a weaker link,
    the same E2B functions, `create` and `complete_snapshot`. The changes do
    not conflict. Neither item waits for the other.
  - `plans/follow-ups/instabox-snapshot-list-name-filter-request.md`: a
    weaker link. It changes the snapshot list read of the same InstaBox
    recovery function. The changes do not conflict.
- **Recommendation:** C. One constructor for every create and recovery
  result stops the case for every adapter, also one without a snapshot
  probe, and it answers both halves of the root question. Its cost is a
  second public type of `sandbox-interface`, and the break is acceptable
  under `CLAUDE.md`. B is the smaller change when the user wants to change
  only the recovered result. A is the smaller change when the user does not
  want to change a public type.
- **Decision:** Cal decided on 5 December 2026 to apply option C, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because A adds a test for the class, which
  needs the user's approval, and B and C override an API on `origin/main`,
  the payload of `BackendSnapshotRecovery::Recovered` and, for C, of
  `BackendSnapshotCreateOutcome::Created`, which the user decides even
  though `CLAUDE.md` accepts breaking changes.
