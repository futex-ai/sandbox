# Boat live cleanup hides unresolved creates

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Added:** 2026-12-04, from branch `calummoore/instabox-live-tests-7gkj`,
  review round 2, from the review's list of problems outside the scope and
  the finding check of finding 7. Corrected the same day after a fresh check
  of the item.
- **Location:** `crates/sandbox-boat/tests/live_boat/snapshot.rs:79-114`
  (`recover_pending_snapshot`) and
  `crates/sandbox-boat/tests/live_boat/sandboxes.rs:88-138`
  (`cleanup_sandboxes`).
- **Reason:** The fix changes the Boat live suite, and the branch that found
  the problem changes only the InstaBox live suite.

- **Terms:**
  - **Unresolved create:** a sandbox create or a snapshot capture of a live
    test whose result stays unknown at cleanup: recover-only reads find no
    resource within the cleanup budget, and no typed refusal proves that none
    exists.
  - **Live cleanup:** the code that runs after each ignored live test, also
    after a failure, and deletes every resource that the test made.
- **Background:**
  - The Boat live suite records each create before it sends it. At cleanup
    it runs recover-only reads for each create whose result is unknown.
  - Boat `run_live` (`crates/sandbox-boat/tests/live_boat/support.rs:105-126`)
    runs the cleanup steps and prints each cleanup error. Then it fails the
    test on any cleanup error.
  - For a snapshot capture, `recover_pending_snapshot`
    (`crates/sandbox-boat/tests/live_boat/snapshot.rs:79-114`) tries recovery
    for 60 seconds. When recovery returns an error or the 60 seconds end, it
    calls `find_pending` (`:150-174`). That function lists the snapshots of
    the correlation name and keeps the one whose name ends with the
    operation suffix.
  - When `find_pending` finds no candidate, `recover_pending_snapshot`
    returns `Ok(())` (`:92-94`). Cleanup then reports success for a capture
    whose result is unknown.
  - When `find_pending` finds a candidate and its read returns 404, the
    function prints "GET 404 after recovery" and returns `Ok(())`
    (`:101-108` and `:113`). That 404 proves that the listed candidate is
    gone, so this path is not part of the problem.
  - For a sandbox create, `cleanup_sandboxes`
    (`crates/sandbox-boat/tests/live_boat/sandboxes.rs:88-138`) scans the
    managed inventory for each unresolved request (`:103-117`). A request
    that matches no row ends with no cleanup error. Only the final inventory
    check (`:127-137`) catches a machine that is already visible.
  - The shared conformance harness reports both cases as errors. A sandbox
    gets "backend sandbox cleanup recovery stayed pending"
    (`crates/sandbox-interface/src/conformance_resources/ledger.rs:164-178`).
    A capture gets a reconciliation error
    (`crates/sandbox-interface/src/conformance_resources/snapshots.rs:75-95`).
  - The E2B live cleanup already fails on an unresolved create.
    `LiveResources::cleanup`
    (`crates/sandbox-e2b/tests/live_e2b/support.rs:48-101`) keeps the first
    error of `recover_snapshot` (`:61-68`) and of `recover_sandbox`
    (`:79-89`), and returns it (`:97-100`). `recover_sandbox` (`:123-141`)
    returns `BackendUnavailable` when its last recovery read finds no
    sandbox. `recover_snapshot` (`:143-168`) returns
    `SnapshotReconciliationRequired` when the capture is still in progress
    at its last read. Each test that uses `LiveResources` panics on the
    cleanup error (`crates/sandbox-e2b/tests/live_e2b.rs:37-39`, `:69-71`,
    and `:91-93`). These errors do not name the create.
  - The InstaBox live cleanup had the same gap. Its review fix ends an
    unresolved capture in the `[]` arm of its `recover_pending_snapshot`
    (`crates/sandbox-instabox/tests/live_instabox/snapshot.rs:140-149`). That
    arm prints the correlation name with `eprintln!` and returns a
    reconciliation error that names nothing.
  - Only the InstaBox machine error names its operation ID. An unresolved
    create that matches no inventory row prints and returns "InstaBox machine
    create <operation ID> stays unresolved"
    (`crates/sandbox-instabox/tests/live_instabox/sandbox_cleanup.rs:41-62`).
- **Problem:** The Boat live cleanup reports success for a create whose
  result stays unknown. This happens for a capture that `find_pending` does
  not find, and for a sandbox create that matches no inventory row. A
  snapshot or a machine that appears later then gives no sign to the
  operator.
- **Impact if no action:** A paid Boat run can pass while it leaves a late
  snapshot or sandbox in the account. Its cleanup output does not say which
  create stayed unresolved.
- **Root question:** How does the Boat live cleanup end each unresolved
  create with a proven deletion or a failure whose output names it, never
  with success?
- **Options:**
  - **A.** Copy the InstaBox report into the Boat live cleanup. Effort: Small.
    - In `recover_pending_snapshot`, replace the `Ok(())` for no candidate
      (`snapshot.rs:92-94`) with the `[]` arm of the InstaBox cleanup
      (`crates/sandbox-instabox/tests/live_instabox/snapshot.rs:140-149`). The
      arm prints the correlation name and returns a reconciliation error.
    - In `cleanup_sandboxes`, copy the matched set and the error loop of
      `crates/sandbox-instabox/tests/live_instabox/sandbox_cleanup.rs:41-62`.
      Each unresolved request that matches no inventory row then adds an
      error that names its operation ID.
    - Boat `run_live` then fails the test on these errors with no change.
  - **B.** Look again after the sandboxes are deleted, and report only a
    create that the second look also cannot find. Effort: Small. Cost: one
    more list read, and it still needs A for a create that stays unknown.
  - **C.** Give the three live suites one shared cleanup ledger with an
    unresolved outcome, beside the public conformance harness in
    `sandbox-interface`. Effort: Large. Cost: it adds a public item to
    `sandbox-interface` that only tests use and that no requirement covers,
    so it needs the user.
- **Left out:** A longer recovery wait stays out, because no wait proves that
  a create made nothing.
- **Wider fix:** C. One ledger then gives every live suite the same rule.
- **Previous examples:** The InstaBox live cleanup of branch
  `calummoore/instabox-live-tests-7gkj` before its review fix.
- **Related:**
  - `plans/follow-ups/live-setups-default-unreadable-settings.md`: the same
    review round and the same Boat live suite. Its **Left out** names a shared
    settings reader in `sandbox-interface`, a public item that only tests
    use, as the ledger of C here is. Neither item waits for the other.
  - `plans/follow-ups/live-snapshot-cleanup-copies-marker-check.md`: the same
    live snapshot cleanup. Its option C makes recovery return the reference
    of a pending capture, which would let the Boat `find_pending` fallback go.
    Whichever change lands second keeps the other. Neither item waits for the
    other.
  - `plans/follow-ups/boat-live-recovery-waits-before-identity.md`: the same
    file, `crates/sandbox-boat/tests/live_boat/sandboxes.rs`, and the same
    harness cleanup, `recover_pending_sandboxes` (`ledger.rs:164-178`). Its
    option A changes `LiveCase::recover_sandbox_create`
    (`sandboxes.rs:172-185`), and A here changes `cleanup_sandboxes` in the
    same file. Its wider fix B shares one readiness helper across crates,
    between the conformance harness and the live setup. That is the same
    design question as C here, so one user decision could answer both.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
- **Recommendation:** A. It gives the Boat live cleanup the rule of the shared
  harness with a small change. C best protects the codebase. But it adds a
  public item to `sandbox-interface` that only tests use and that no
  requirement covers, so it needs the user.
- **Action:** fix after merge, apply A, because it changes the Boat live
  suite, which the branch that found the problem does not change. C needs
  its own decision item if a later branch wants it, because the branch that
  applies A deletes this item.
