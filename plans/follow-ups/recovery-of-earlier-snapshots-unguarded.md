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
  (`track_snapshot`), `crates/sandbox-interface/src/backend.rs:120-132`
  (`BackendSnapshotRecovery`), and the snapshot recovery of each adapter:
  `crates/sandbox-boat/src/backend/snapshots.rs:101-121`,
  `crates/sandbox-e2b/src/backend/snapshots.rs:59-87`, and
  `crates/sandbox-instabox/src/backend/snapshots.rs:91-116`.
- **Reason:** Both options need the user: A adds a test for the class, and
  B overrides a public API that `origin/main` already has.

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
  - Each adapter refuses such a snapshot today. Boat and InstaBox recovery
    return `ReconciliationRequired` for any nonempty earlier inventory,
    before any request (`crates/sandbox-boat/src/backend/snapshots.rs:106-108`,
    `crates/sandbox-instabox/src/backend/snapshots.rs:97-99`), because
    their create refuses such a request before dispatch. E2B recovery
    returns `ReconciliationRequired` for its one candidate when the earlier
    inventory lists it, and does not reconnect the paused source
    (`crates/sandbox-e2b/src/backend/snapshots.rs:77-84`).
  - Each adapter pins this in its own test:
    `existing_name_wrong_source_and_failed_save_preserve_identity_without_post`
    (`crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs:111`),
    `snapshot_recovery_keeps_source_paused_when_candidate_is_in_before`
    (`crates/sandbox-e2b/src/backend/_tests_/backend_tests.rs:87`), and
    `snapshot_capture_refuses_nonempty_inventory_before_dispatch`
    (`crates/sandbox-instabox/tests/instabox_control/snapshot_capture_tests.rs:178`).
  - The shared capture step refuses to record a listed snapshot on create,
    on recovery, and on the final recovery of cleanup, and the probe then
    fails with `SnapshotReconciliationRequired`
    (`conformance_resources/snapshots.rs:23`, `:39`, `:80-84`, and
    `:103-105`). The test
    `snapshots_from_before_inventory_are_rejected_and_never_deleted`
    (`crates/sandbox-interface/src/_tests_/conformance_snapshot_recovery_tests.rs:87`)
    pins it with a mock adapter.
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
    `crates/sandbox-e2b/src/backend/snapshots.rs:83`, and
    `crates/sandbox-instabox/src/backend/snapshots.rs:113`. Nine test sites
    build it:
    - `crates/sandbox-interface/tests/backend_conformance/alternate_backend.rs:174`
    - `crates/sandbox-interface/src/_tests_/conformance_partial_tests.rs:39`
    - `crates/sandbox-interface/src/_tests_/conformance_snapshot_recovery_tests.rs:118`,
      `:206`, and `:251`
    - `crates/sandbox-boat/tests/boat_control/snapshot_tests.rs:203`
    - `crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs:60`
      and `:158`
    - `crates/sandbox-e2b/src/control/_tests_/control_pagination_tests.rs:189`
  - `CLAUDE.md` says that breaking changes are acceptable when they improve
    correctness, because the project is not in production.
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
  recovery adopts a snapshot that the earlier inventory lists?
- **Options:**
  - **A.** Check it in the shared capture step. After recovery returns a
    snapshot, call recovery once more with the same request and an earlier
    inventory that lists that snapshot. The probe fails unless the result
    is `ReconciliationRequired` or `InProgress`. Add a mock-adapter test
    that adopts the listed snapshot and expects the failure, and state the
    check in `docs/sandbox-conformance.md`. Each adapter that runs a
    snapshot probe gets the check. The E2B harness mocks need one more
    snapshot list call. Cost: an adapter that runs no snapshot probe is not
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
- **Left out:**
  - Only the regression test of each adapter: commit `4889a5b` changed the
    Boat and E2B tests to expect the wrong result, and a new adapter must
    remember to add its own.
  - E2B create refusing a nonempty earlier inventory before dispatch: E2B
    allows several snapshots for one correlation, and E2B create on
    `origin/main` does the same.
  - A second inventory read just before dispatch: another capture can still
    start after it.
- **Wider fix:** B. One constructor for every recovered result removes the
  wrong case for every adapter. A is the detection fix of the same class.
- **Previous examples:** Commit `4889a5b` of 3 December 2026, above. After
  the review of that day found it, the same branch restored the Boat and
  E2B checks and added the check of the shared capture step. InstaBox
  recovery has had its check since commit `256f0a9` of 1 December 2026.
  Commit `71cdf4d` of 3 December 2026 added the shared rule of
  `docs/sandbox-image-contract.md:15-22`, which the owner chose that day,
  after review findings that recovery could adopt the snapshot of another
  request.
- **Related:**
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: its entries 5
    to 8 state the rule of the earlier inventory in the Boat, E2B, and
    conformance docs. If the user chooses A here, the conformance doc also
    states the new check. Neither item waits for the other.
  - `plans/follow-ups/instabox-snapshot-list-malformed-id.md`: it changes
    InstaBox recovery at `crates/sandbox-instabox/src/backend/snapshots.rs:100-109`,
    in the same function that B changes at `:113`. The changes do not
    conflict.
- **Recommendation:** B. One constructor for every recovered result stops
  the case for every adapter, also one without a snapshot probe, and the
  break is acceptable under `CLAUDE.md`. A is the smaller change when the
  user does not want to change the public type.
- **Action:** ask the user, because A adds a test for the class, which
  needs the user's approval, and B overrides an API on `origin/main`, the
  payload of `BackendSnapshotRecovery::Recovered`, which the user decides
  even though `CLAUDE.md` accepts breaking changes.
