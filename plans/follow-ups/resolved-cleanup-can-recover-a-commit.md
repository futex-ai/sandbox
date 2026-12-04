# Cleanup after a proven failure recovers a commit

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 2, finding 102 and
  its check, with two problems outside the scope from that check. Option D
  comes from that check. Options A to C come from finding 102. The options
  keep these letters.
- **Location:** `crates/sandbox-runtime-assets/src/regular_file_cleanup.py:245-268`
  (the `revoked` branch), `:215-218` (`retain_fence`), and `:307-308`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:134-140`,
  `crates/sandbox-instabox/src/files/write.rs` (`resolved_cleanup` and its
  callers), `crates/sandbox-boat/src/files/write.rs:62-118`,
  `crates/sandbox-e2b/src/process/regular_file_write.rs:71-75` and `:87-94`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:185`,
  and `docs/sandbox-file-safety.md:9-10` and `:21-28`.
- **Reason:** The defect needs a proven pre-commit failure on a destination
  that already holds the exact requested bytes, and the fix changes the
  shared reconciler that Boat and E2B also run.

- **Terms:**
  - **Shared reconciler:** the trusted Python script `REGULAR_FILE_CLEANUP`
    (`crates/sandbox-runtime-assets/src/regular_file_cleanup.py`). It proves
    whether an uncertain write committed, or it revokes the writer.
  - **Resolved mode:** a run of the reconciler with `retain_fence` set to
    `false`. The adapters use it only after a proven pre-commit failure.
  - **Commit recovery:** the step in which the reconciler finds the exact
    requested bytes at the destination, hands the file to the workload, and
    reports a commit with exit 51.
  - **Proven pre-commit failure:** a failed upload or assembly, a refused
    writer, or a writer exit that proves that no writer can commit.
  - **Real-account test:** a test that runs the trusted helpers through
    `sudo` with real Linux controller and workload accounts
    (`crates/sandbox-runtime-assets/README.md:237-241` and `root_python` in
    `crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:196-206`).
- **Background:**
  - `docs/sandbox-file-safety.md:21-23` says that "definitive pre-commit
    validation failures preserve their typed errors". Lines 9-10 ask writes
    to replace the leaf atomically.
  - The reconciler reads `retain_fence` as its tenth argument, `true` or
    `false` (`regular_file_cleanup.py:215-218`). All three adapters send
    `false` on two paths:
    - the loader for `reconcile-resolved` (`files.py:134-140`), which
      InstaBox and Boat send after a proven pre-commit failure
    - E2B for its cleanup after an upload failure or a definitive rejection
      (`regular_file_write.rs:71-75` and `:87-94`)
  - In the `revoked` branch (`regular_file_cleanup.py:245-268`), the
    reconciler removes the destination temporary, and then it runs
    `target_matches` and `finish_target`. When the destination already holds
    the requested bytes, it sets the workload owner of the destination,
    exits 51, and, with `false`, removes the marker (`:307-308`). It passes
    no mode (`:255-263`), so `finish_target` applies the current mode of the
    destination again (`:165-169`), and only the owner changes. A local run of the `false` mode on a matching file showed
    the `fchown` with the workload identity and exit 51.
  - InstaBox: `resolved_cleanup` in `crates/sandbox-instabox/src/files/write.rs`
    returns true for exit 51. After a definitive writer exit, the write then
    returns `Ok(())` instead of the typed error. After a failed upload or a
    refused writer, the destination gets the workload owner although the
    write failed.
  - Boat: `crates/sandbox-boat/src/files/write.rs` runs `reconcile-resolved`
    after a failed upload or assembly and after a definitive writer exit. It
    maps exit 51 to `Ok(())`. So a destination that already holds the bytes
    goes to the workload after a failed upload, and a rejected write reports
    success.
  - E2B: E2B ignores the commit result and returns the error, but the
    destination still gets the workload owner after a failed write.
  - In every reachable case, the destination already holds the exact
    requested bytes and ends with the workload owner and the mode that a
    successful write gives. So the harm is a broken typed-error rule and a
    side effect after a failed write, not wrong content or lost data.
  - The real-account test
    `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`
    (`image_storage_tests.rs:185`) sends `reconcile-resolved` after an
    uncertain writer exit 49 and expects 51. No adapter sends that pair: both
    send `reconcile` after exit 49.
  - Review round 1 of the same branch built `resolved_cleanup` with the rule
    "success after a proven commit". No writer can commit after a proven
    pre-commit failure, so that rule does not hold.
  - An orchestrator design call of 3 December 2026 for the InstaBox runtime
    said that Boat's behaviour stays unchanged in that branch. It is not a
    user decision. On 1 December 2026 the user chose one shared copy of the
    provider-neutral helpers, because "one copy keeps fixes in step".
  - The fix gets harder later. Each new caller of the resolved mode, such as
    the drop owner that InstaBox plans, inherits the commit recovery.
- **Problem:** The resolved mode of the shared reconciler still runs commit
  recovery. After a proven pre-commit failure, it can hand a destination
  that already holds the bytes to the workload and report a commit. InstaBox
  and Boat then turn a definitive rejection into success.
- **Impact if no action:** A failed upload can change the owner of an
  existing destination. A definitive writer rejection can return
  success, against the typed-error rule.
- **Root question:** How does cleanup after a proven pre-commit failure
  release all staging and leave the destination and the typed result
  unchanged, for every caller of the shared reconciler?
- **Options:**
  - **A.** Give the shared reconciler a separate cleanup-only mode for the
    proven failures of InstaBox, and keep the temporary-file cleanup and the
    marker rules. Effort: Small.
    - Cost: a second resolved mode, which Boat and E2B do not select, so
      their defect stays.
  - **B.** Give cleanup and commit recovery separate entry points and result
    types in the shared helpers. Effort: Medium.
    - Cost: a new interface, and the direct E2B call
      (`crates/sandbox-e2b/src/process/regular_file_cleanup.rs`) must also
      change.
  - **C.** Require a trusted record of the commit of the attempt before any
    recovery can change destination metadata. Effort: Large.
    - Cost: `docs/sandbox-file-safety.md:25-26` says that a normally
      completed replacement removes its marker, so the commit record must be
      a separate record, or the doc must change.
  - **D.** Make the one resolved mode clean only, for every caller. Effort:
    Small.
    - With `retain_fence` set to `false`, skip `target_matches` and
      `finish_target` in the `revoked` branch. Exit 0 after the removal of
      the destination temporary, the directory sync, and the marker removal.
      Keep the `commit:` branch and every failure rule.
    - In InstaBox, the success arm after `resolved_cleanup` becomes
      unreachable: remove it, and return the typed error. Make the InstaBox
      fake return 0 for `reconcile-resolved`
      (`crates/sandbox-instabox/tests/instabox_control/support/file_actions.rs`),
      and the Boat fake too
      (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs`).
    - Tests: a real-account regression in
      `crates/sandbox-runtime-assets/tests/trusted_runtime/file_tests.rs`
      with a root-owned destination that already holds the bytes, which
      asserts exit 0, an unchanged owner, and no marker. An InstaBox
      regression with matching contents and a definitive writer exit, which
      asserts the typed error. Change the expected exit of
      `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`
      from 51 to 0, and keep its retention purpose.
    - Cost: Boat and E2B lose commit recovery after a proven failure, so Boat
      keeps the typed error in the rare matching case, as the doc requires.
      D departs from the orchestrator call that Boat's behaviour stays
      unchanged, so the fixer records a new design call with its reason.
- **Left out:**
  - A Rust-only change that ignores the commit result. The helper still
    changes the destination.
  - Only `clean`, with no reconciler step, after every proven failure. After
    a definitive writer exit, it drops the removal of a destination
    temporary that `docs/sandbox-file-safety.md:13-15` requires.
- **Wider fix:** D. A right default in the one resolved mode removes commit
  recovery from every cleanup after a proven pre-commit failure, also for
  each new caller.
- **Previous examples:** Boat has run `reconcile-resolved` after an upload
  failure since commit `9658361` of 5 November 2026. Review round 1 of the
  same branch copied the success mapping into InstaBox.
- **Related:**
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: the same resolved
    mode and the same Boat path. Its recommended option E never maps a
    resolved cleanup to success, which is the adapter part of D here for
    Boat and InstaBox. D here also stops the reconciler from changing the
    owner, which E does not do. Its option D also changes the resolved mode,
    so that a missing root or parent counts as revoked. Whichever change
    lands second keeps the rule of the other, and neither item waits for the
    other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    drop owner of its option E runs the resolved cleanup for a write before
    writer dispatch. D gives it cleanup without commit recovery by default.
    Its reclaim, option C, runs `reconcile` instead, which keeps the fence.
    Neither item waits for the other.
  - `plans/follow-ups/e2b-cancelled-write-skips-cleanup.md`: the same E2B
    cleanup after a failed write. Neither item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a writer
    that Boat refused before the start goes to the same resolved cleanup.
    Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same staging rules. Its test expectations near the image staging
    step change with D. Neither item waits for the other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link. It changes the directory opens of the same reconciler. The changes
    do not conflict.
  - `plans/follow-ups/reconcile-limits-too-short.md`: a weaker
    link, the same reconciler. D removes the two hashes of the resolved mode.
    The changes do not conflict.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: a weaker link.
    Its drop plan in option A and the phase before writer dispatch in option
    B run `reconcile-resolved`, the mode that D changes. Neither item waits
    for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: a weaker link.
    Its Background says that `reconcile-resolved` exits 51 in
    `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`.
    D changes that exit to 0, so the fix of D also updates that sentence.
    Neither item waits for the other.
- **Recommendation:** D. It is a small structural fix in the one reconciler
  that every adapter selects only after a proven failure, and it also fixes
  Boat and E2B.
- **Action:** fix after merge, apply D, because the defect needs a rare
  matching destination, and D changes the shared reconciler that Boat and
  E2B also run.
