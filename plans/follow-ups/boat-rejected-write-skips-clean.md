# Boat rejected write skips staging cleanup

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a problem outside
  the scope that the check of finding 6 and the check of finding 56 found.
  Options A and B come from finding 56, and options D and E come from the
  check of finding 56. The options keep these letters.
- **Location:** `crates/sandbox-boat/src/files/write.rs:85-118`,
  `crates/sandbox-boat/tests/boat_control/runtime_file_tests.rs:82`,
  `crates/sandbox-instabox/src/files/write.rs` (`resolved_cleanup`),
  `crates/sandbox-instabox/tests/instabox_control/file_reconcile_tests.rs:119`,
  `crates/sandbox-runtime-assets/src/regular_file_cleanup.py:215-218` and
  `:235-239`, `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:130-136`,
  and `docs/sandbox-file-safety.md:13-15` and `:21-28`.
- **Reason:** The Boat write is outside the diff of the branch that found
  the gap, and the shared routine changes Boat and InstaBox together.

- **Terms:**
  - **Writer:** the shared trusted helper that replaces the destination file
    after the adapter has staged and verified its bytes.
  - **Resolved reconciliation:** the loader action `reconcile-resolved`, the
    cleanup step after a proven pre-commit failure. It revokes the attempt
    and removes its destination temporary.
  - **Write fence:** the root-owned record that keeps an uncertain writer
    from committing after a revocation.
  - **Attempt staging:** the private directories of one Boat write. They hold
    the bundle with the root and the path, the chunks, and the assembled
    payload.
- **Background:**
  - `docs/sandbox-file-safety.md:13-15` says: "Failed replacement attempts
    must make a bounded cleanup attempt for all provider-side staging and
    destination-temporary files."
  - `docs/sandbox-file-safety.md:21-23` says that "definitive pre-commit
    validation failures preserve their typed errors". Lines 26-28 say that
    cleanup after "an upload failure or definitive writer rejection must also
    remove and sync its marker after all cleanup succeeds, because no writer
    remains; cleanup failure must leave that marker in place."
  - The pre-commit writer exits are 45 to 48, 50, and 51
    (`crates/sandbox-runtime-assets/src/trusted_runtime/exit_codes.rs`).
  - After such an exit, Boat runs `reconcile-resolved` (`write.rs:85-104`).
    When that step succeeds, Boat runs `clean`. When it fails or times out,
    Boat returns the typed error at once and skips `clean`
    (`write.rs:115-117`).
  - The shared reconciler has no separate resolved mode. It sees a resolved
    run only through its `retain_fence` argument, `true` or `false`
    (`regular_file_cleanup.py:215-218`). The loader passes `false` for
    `reconcile-resolved` (`files.py:130-136`). E2B also passes `false` for
    its cleanup after an upload failure or a definitive rejection
    (`crates/sandbox-e2b/src/process/regular_file_write.rs:73` and `:91`).
  - The reconciler opens the root and each parent of the destination
    (`regular_file_cleanup.py:235-239`). When an open fails, it exits 52.
  - A local run of the shared helpers in review round 1 gave writer exit 45
    for a missing root and writer exit 48 for a missing parent. Each run then
    gave reconciliation exit 52 and a kept `revoked` fence. A symlinked
    parent gave writer exit 46 and reconciliation exit 52.
  - The writer's own cleanup already removes the staged payload in those
    runs. So the leftover is the bundle and the two attempt directories.
  - `Attempt::cleanup` gives each cleanup helper 2 seconds
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`), so a slow
    `reconcile-resolved` also fails.
  - The image scrub skips each attempt with a write fence, so it never
    removes this staging.
  - The Boat test
    `altered_chunks_fail_integrity_and_unconfirmed_writer_retains_uncertainty`
    (`runtime_file_tests.rs:82`) already drives this path. It sets writer
    exit 46 with `cleanup_failure`, and it asserts only `FileNotRegular`.
  - Review round 1 of branch `calummoore/instabox-runtime-base-ip5a` fixed
    the same early return in the InstaBox write. Its `resolved_cleanup` in
    `crates/sandbox-instabox/src/files/write.rs` serves every proven
    pre-commit failure: a failed upload or assembly, a refused writer, and a
    definitive writer exit. It runs `reconcile-resolved`, and then it always
    attempts `clean`. The test
    `failed_cleanup_does_not_hide_a_definitive_writer_rejection`
    (`file_reconcile_tests.rs:119`) expects `clean`, no active attempt, and
    one kept fence.
  - On 1 December 2026 the user chose to keep the provider-neutral helper
    logic in one shared copy, because copies drifted, and "one copy keeps
    fixes in step". The shared exit classification of screen resize already
    lives in `sandbox_runtime_assets::trusted_runtime`.
- **Problem:** After a definitive writer rejection, a failed
  `reconcile-resolved` makes Boat return the typed error without `clean`. A
  missing root or parent is enough to cause it.
- **Impact if no action:** An ordinary invalid path leaves the private bundle
  and the attempt directories on the sandbox disk until the sandbox is
  deleted. A saved snapshot can carry them.
- **Root question:** How does each Boat write that proves no writer can
  commit attempt the cleanup of all its staging, whatever the reconciliation
  returns, and keep its typed error?
- **Options:**
  - **A.** Attempt `clean` after a failed `reconcile-resolved` in the Boat
    `write.rs`. Keep the typed error and the fence. Effort: Small.
    - Cost: one more bounded exec on this path. The rule stays copied in two
      adapters.
  - **B.** Give Boat one resolved routine for every proven pre-commit
    failure: a failed upload or assembly, and a definitive writer exit. It
    runs `reconcile-resolved`, and then it always attempts `clean`, as the
    InstaBox `resolved_cleanup` does. Change the Boat test above to expect
    `clean`. Effort: Small.
    - Cost: the routine stays copied in two adapters.
  - **D.** Apply B, and change the shared reconciler. When `retain_fence` is
    `false`, it treats a missing root or destination parent (`ENOENT`) as
    revoked, because no destination temporary is reachable there. Effort:
    Medium.
    - A symlinked part keeps its failure exit, 52. The E2B test
      `failed_disposable_cleanup_keeps_its_revocation_marker`
      (`crates/sandbox-e2b/src/process/_tests_/regular_file_cleanup_review_tests.rs:107`)
      asserts a failed exit and the kept `revoked` marker there.
    - Cost: a shared helper change that also changes the E2B cleanup and
      InstaBox, and a real-account test: a test that runs the helpers through
      `sudo` with real Linux accounts. The reconciler tests that run through
      the loader are in
      `crates/sandbox-runtime-assets/tests/trusted_runtime/reconciliation_tests.rs`.
      Its only gain over B is no orphan fence after each such rejection.
  - **E.** Move the rule into `sandbox_runtime_assets::trusted_runtime` as
    one synchronous write-outcome decision. Boat and InstaBox drive it with
    their own transport and result types. Effort: Medium.
    - The decision holds the pre-commit exit set, the choice of `reconcile`
      or `reconcile-resolved`, `clean` unless an uncertain writer stays
      unresolved, and the outcome.
    - The decision never maps a resolved cleanup to success, because no
      writer can commit after a proven pre-commit failure.
    - Cost: it changes both adapters, and it needs tests in both. It adds no
      dependency.
- **Left out:**
  - Option C of the source check: a phase-aware owner for each write. It
    belongs to the cancellation class, which
    `plans/follow-ups/boat-cancelled-write-skips-cleanup.md` records for
    Boat. The routine of B or E can serve as its resolved phase.
  - A cleanup of an uncertain write before its reconciliation. It breaks the
    rule that an uncertain writer is fenced or reconciled, and it removes the
    evidence that commit `62ace00` keeps on purpose.
  - Only `clean` after exits 45 to 48, with no `reconcile-resolved`. It drops
    the cleanup attempt for destination temporaries that
    `docs/sandbox-file-safety.md:13-15` requires. The writer can exit 46
    after it creates its temporary directory.
  - A durable lease alone. The contract asks for a bounded cleanup attempt
    when the write fails. The planned lease reclaims later what that attempt
    leaves, also staging with a `revoked` fence.
  - Acceptance of the leftover. It breaks `docs/sandbox-file-safety.md:13-15`.
  - One loader action that reconciles and cleans. A lost or refused request
    then skips both steps, so it releases staging on fewer exits than B.
- **Wider fix:** E. One shared decision prevents the gap in each adapter
  that stages attempts.
- **Previous examples:**
  - Review round 1 of branch `calummoore/instabox-runtime-base-ip5a` found
    and fixed the same early return in the InstaBox write.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md` records other
    Boat staging that stays after a failed cleanup.
- **Related:**
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: the same
    `false` mode of the shared reconciler and the same Boat path. The rule of
    E here, never to map a resolved cleanup to success, is the adapter part
    of option D of that item. That option D also makes the mode clean only
    in the reconciler, so the destination owner stays. Option D here changes
    the same mode in another branch. Whichever change lands second keeps the
    rule of the other, and neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same leftover in InstaBox. Its lease reclaims an expired attempt with a
    `revoked` fence, and `boat-unrun-attempt-staging-stays.md` plans the same
    lease for Boat. Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same file
    and the same leftover class. Neither item waits for the other.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: the same file.
    A cancelled write skips these steps too. Neither item waits for the
    other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a writer
    that Boat refused before the start also needs the resolved routine of
    this item. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    `reconcile-resolved` call under the 2-second limit. A timeout there is
    one way that the resolved step fails and Boat skips `clean`. Neither item
    waits for the other.
  - `plans/follow-ups/e2b-cancelled-write-skips-cleanup.md`: a weaker link.
    Option D here changes the E2B cleanup after an upload failure or a
    rejection, and the task of option B of that item runs that cleanup.
    Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same write path. Its option D can make the resolve step part of
    `clean`. Whichever item lands second keeps the call order of the other.
    Neither item waits for the other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link. It changes the directory opens of `regular_file_cleanup.py`, and
    option D here changes what a failed open of the root or a parent gives.
    Whichever item lands second keeps the rule of the other.
- **Recommendation:** E. It fixes Boat, and it keeps one copy of the rule for
  both adapters, as the user decision of 1 December 2026 asks.
- **Action:** fix after merge, apply E, because the Boat write is outside the
  diff of the branch that found the gap, and E changes Boat and InstaBox
  together.
