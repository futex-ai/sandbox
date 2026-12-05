# Image scrub removes unacknowledged write staging

- **Severity:** High. **Likelihood:** Rare. **Effort:** Large. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, review round 2
  finding 8. Commit `62ace00` applied the direct fix, and the final call
  split off this wider fix. Extended on 2026-12-04 from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1, finding 5,
  and its finding check: the same race in the InstaBox adapter. Option F
  comes from that review, and option G from its check.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:134-140`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:72-94`,
  `crates/sandbox-boat/src/files/write.rs:77-118`,
  `crates/sandbox-instabox/src/files/write.rs:57-102` (`replace`) and
  `:154-166` (`reconcile`),
  `crates/sandbox-instabox/src/backend/image_scrub.rs:90-93` (the
  `image::STAGING` step of `scrub_and_measure`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:96`
  (the `finished` marker of a process attempt).
- **Reason:** The direct fix of commit `62ace00` closed the demonstrated case.
  The remaining case needs a lost write result and an image scrub of the same
  source inside one write call. Option B covers only one adapter instance,
  and option C proves only that the target holds the bytes. Option D changes
  the staging lifecycle of several operations beyond this branch.

- **Terms:**
  - **Attempt:** one trusted runtime operation with a random ID. Its
    controller staging holds the `bundle.json` with the manifest, and it
    also has a private directory in the root state.
  - **`finished` marker:** a root-owned file in the root state of an
    attempt. It tells the image staging step that the attempt is complete.
  - **Write fence:** the root record `<root state>/fences/<ID>` of a file
    write. The shared writer removes it after a confirmed commit.
  - **Reconciliation:** the run of the shared reconciler that proves whether
    an uncertain write committed (exit 51) or revokes it (exit 0). It reads
    the staged bundle of the attempt.
  - **Image staging step:** the step of the image scrub that removes
    completed staging before Boat or InstaBox captures an image source.
- **Background:**
  - The image staging step removes an attempt that has a valid `finished`
    marker and no write fence (`image_staging.py:72-94`).
  - `dispatch()` writes the marker in one best-effort completion step
    (`files.py:124-152`). Since commit `62ace00` of 1 December 2026, a write
    is marked only when the shared writer exits 0, and a reconciliation only
    when the reconciler exits 0 or 51 (`files.py:134-140`). A write that
    exits with another code keeps its staging without a marker until a
    reconciliation resolves it.
  - The test
    `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:184-245`)
    covers that direct fix. A fence sync fails after the commit, so the
    write exits 49. The scrub keeps the bundle, `reconcile-resolved` exits
    51, and the next scrub removes the attempt.
  - A write that exits 0 has committed, and the writer has removed its
    fence. So its staging has a marker and no fence, and the staging step
    removes it.
  - Only the adapter knows whether it received that exit 0. Boat runs the
    writer with `attempt.run("write")`
    (`crates/sandbox-boat/src/files/write.rs:77`). When the transport loses
    the result, Boat has no exit code, so it runs `reconcile` (`:85-104`).
  - If an image scrub on the same source runs between the write and the
    reconciliation, it removes the bundle. The loader then cannot open the
    attempt
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:108`),
    so it exits 49 before the reconciler runs (`:140-145`). Boat then returns
    `FileWriteUnconfirmed` (`write.rs:115-118`).
  - The InstaBox image scrub runs the same shared staging step:
    `image::STAGING` in `scrub_and_measure`
    (`crates/sandbox-instabox/src/backend/image_scrub.rs:90-93`). It passes
    the staging root `/data/home/.sandbox-instabox` and the state root
    `/data/.sandbox-instabox`.
  - The InstaBox file write meets the same race. `replace` in
    `crates/sandbox-instabox/src/files/write.rs` runs the writer with
    `attempt.run_prepared` (`:75`). When the transport loses the result, it
    calls `reconcile` (`:101`), which runs the `reconcile` action
    (`:154-166`). After a scrub removed the bundle, the loader exits 49, and
    InstaBox returns `FileWriteUnconfirmed` (`:165`).
  - `docs/sandbox-file-safety.md:23-25` says: "If no outcome can be proven,
    the backend returns `FileWriteUnconfirmed`; the caller must not retry on
    that sandbox until it is reconciled or destroyed."
  - On 1 December 2026, Cal decided to fix the three High helper defects in
    the shared helpers, in the plan decision "Inherited helper defects: B and
    C" (<https://github.com/futex-ai/sandbox/blob/f87375d3ebf3d51b680fc1067555c71bc83d7fd7/plans/instabox-adapter.md#L69-L74>). Commit `f42721a`
    applied the recommended option B of the deleted item
    `boat-file-staging-lacks-completion-record`, as its message says: "Each
    fix applies the recommended option of its follow-up item."
    - Option A of that item was "a completion record for reads only", and it
      "leaves the write leftovers". The choice was B, "one completion record
      for process, read, and write attempts".
    - Option B writes the marker "after the shared writer exits with a known
      result". It also adds this case: "a confirmed write whose `clean` does
      not run. Then run the staging step, and expect both attempts to be
      gone."
    - Option B also accepted a cost for reads: a read during the staging step
      can lose its chunks. "That read fails, and nothing leaks."
  - Without a state record, the reconciler writes a new revocation fence
    (`crates/sandbox-runtime-assets/src/regular_file_cleanup.py:223-228`).
    It then reports a commit when the target holds the expected size and
    digest (`:245-268`).
  - The name `release` is taken: it is the process handshake action
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:175-176`,
    `crates/sandbox-boat/src/process/launch.rs:49-61`). So this item calls the
    new adapter step of option D "resolve".
- **Problem:** A write that exits 0 publishes `finished` and removes its fence
  at once. If the adapter does not receive that exit, it still needs the
  staged bundle to reconcile. An image scrub in that window removes the
  bundle, so Boat or InstaBox returns `FileWriteUnconfirmed` for a write that
  committed.
- **Impact if no action:** After a write that committed, the caller must stop
  retrying on that sandbox until it is reconciled or destroyed. The case is
  rare, because it needs a lost write result and an image scrub of the same
  source in that window. Boat and InstaBox both run these helpers now, so
  each new adapter adds work to the fix.
- **Root question:** How does the image scrub keep a write's staging until
  the adapter has resolved the write, when only the adapter knows whether it
  accepted the writer's result?
- **Options:**
  - **A.** Publish `finished` only after a reconciliation that exits 0 or 51,
    never after `write`. Effort: Small.
    - Cost: without a lease, A never removes the staging of a confirmed
      write whose `clean` fails. That brings back the write leftovers of the
      rejected reads-only option. So A changes the choice of 1 December 2026,
      and it needs the user.
  - **B.** Serialize image preparation against file operations in the
    adapter. The adapter does not start an image scrub on a source while a
    write on that source is unresolved. Effort: Medium.
    - Cost: the adapter must track unresolved writes for each source, and
      the rule holds only for the calls through that adapter instance.
  - **C.** Restage the request and reconcile again after a lost bundle. When
    the reconcile call exits 49, the adapter stages the same manifest in a
    new attempt and reconciles again. Effort: Medium.
    - Cost: the new attempt has no state record of the first write. So the
      reconciler can prove only that the target holds the expected bytes,
      not that this write put them there.
  - **D.** Keep one completion rule for process, read, and write attempts,
    and change only when it counts a write or a process attempt as complete:
    after the adapter resolves it, or after its lease expires. Effort: Large.
    - The adapter resolves an attempt after it has received the writer exit,
      the reconciliation result, or the process end. The resolve step can be
      part of the existing `clean` call, so it adds no provider call.
    - A lease bounds the staging when `clean` fails, as option D of
      `plans/follow-ups/boat-unrun-attempt-staging-stays.md` plans.
    - Reads keep today's rule until option F of
      `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
      removes their chunks. So no exported file bytes wait in staging for a
      resolve step, and the decided "That read fails, and nothing leaks"
      stays true.
    - D keeps the choice of 1 December 2026: one completion rule still
      covers process, read, and write attempts. D changes only when that
      rule counts an attempt as complete, so it needs no user decision.
    - The test `image_staging_cleanup_removes_completed_file_write_without_clean`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:166-182`)
      changes. The staging of a confirmed write whose `clean` does not run
      goes after its lease expires.
    - Cost: it changes the staging rules of the process and write helpers and
      of the image staging step, and each adapter must resolve its attempts.
  - **E.** Keep a durable write fence until the adapter acknowledges the
    result. The staging step already skips fenced attempts. Effort: Large.
    - Cost: it changes when successful writes release their fences, and it
      adds a provider call to acknowledge each write.
  - **F.** Take a durable lease on the source for preparation. The lease
    lets the running file calls finish before the staging step, and it
    holds until the capture ends. Effort: Large.
    - Cost: preparation and the capture are separate calls, so the caller
      and the adapter must coordinate the lease through a durable record.
      Other calls on the source then wait or fail, which the contract does
      not state, so F needs the user.
  - **G.** Reserve the source for preparation in the image contract. Effort:
    Small.
    - `docs/sandbox-image-contract.md` and `docs/juno-adoption.md` then say
      that the caller sends no other call to the source from the start of
      preparation until the snapshot creation ends, and that an overlapping
      call can fail.
    - For file writes, an overlapping write can return
      `FileWriteUnconfirmed` after it committed, as it can today.
    - Today `docs/juno-adoption.md`, section Durable Image Orchestration,
      tells the consumer only to create the source once and to call
      `prepare_image` once. No doc forbids other calls on the source during
      preparation.
    - The same rule is option I of
      `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
      and option B of
      `plans/follow-ups/instabox-image-scrub-races-port-publish.md`. One
      user decision covers all three items.
    - Cost: a new caller rule in the shared contract, so it needs the user.
      Nothing in the adapter enforces it.
- **Left out:**
  - Retry the reconciliation after the scrub. A retry cannot restore the
    deleted bundle.
- **Wider fix:** D. One completion rule then counts a write or a process
  attempt as complete only after its adapter has resolved it, or after its
  lease expires. A process attempt needs the rule too. On InstaBox, the
  detached supervisor publishes `finished` after the adapter's `ack`
  (`supervise` in `process.py`, `:96`). The adapter's last `attach` must
  still see that marker and the end of the event log, and after a reconnect
  it opens a new `attach`. The staging step removes the root state of an
  attempt with the marker, and that state holds the marker and the event
  log. So a scrub in that window can end a completed process stream with
  `TransportFailure`.
- **Previous examples:** Commit `62ace00` of 1 December 2026 fixed the case of
  a write that exits with an unclear result. Its staging now stays without a
  marker until a reconciliation resolves it.
- **Related:**
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    the same cause. The staging step trusts a marker that the helper writes
    before the adapter has used the result. There a read loses its chunks.
    Option D here keeps today's rule for reads, so it does not cover that
    item. D relies on option F there to remove the chunks of reads.
    Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same staging
    code. Its option D gives every attempt a lease, which option D here
    needs for staging whose `clean` fails. Build both on one lease. Neither
    item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    reconcile path (`write.rs:99-118`), and on InstaBox `reconcile` in
    `crates/sandbox-instabox/src/files/write.rs`. Both items report a false
    `FileWriteUnconfirmed` for a write that committed. That item gives
    reconciliation a longer limit, and option C here adds a second reconcile
    call on that path. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    staging rule. Option D here changes when the rule counts a process
    attempt as complete. Option B there changes `process.py`, and it keeps
    the process `finished` marker for the staging step. Whichever item lands
    second must keep the rule of the other. Neither item waits for the
    other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link, the same files, `files.py` and `image_staging.py`. Its option C
    moves `image_remove_staging_directory` (`image_staging.py:50`) onto one
    directory API. Option D here changes when the staging step removes an
    attempt. The changes do not conflict, and neither item waits for the
    other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the same
    lease. Its option C reclaims expired attempts in the shared helpers, so
    build option D here on that lease. Neither item waits for the other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: the same Boat write
    path. Its routine adds `clean` after a failed `reconcile-resolved`.
    Whichever item lands second keeps the call order of the other. Neither
    item waits for the other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: the same
    staging rules. Its option D changes the expected exit of the test
    `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`
    from 51 to 0. Neither item waits for the other.
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    cause. The scrub removes state that another call on the same source
    still uses. Option G here is the same caller rule as option B there, so
    one user decision covers both. Neither item waits for the other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    InstaBox scrub path, `scrub_and_measure` in
    `crates/sandbox-instabox/src/backend/image_scrub.rs`. Its staging step
    runs through the login startup of that item. Its option F adds a seal
    check to the first scrub step, and this item changes what the staging
    step removes. Whichever fix lands second keeps the rule of the other.
    Neither item waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: a weaker link, the
    same `finally` block of `supervise` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`.
    Option D here can change when a process attempt publishes `finished`,
    and that item changes the group stop in the same block. Whichever item
    lands second keeps the change of the other. Neither item waits for the
    other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a weaker
    link, the same writer step of the Boat write
    (`crates/sandbox-boat/src/files/write.rs:77-118`), next to the refused
    writer arm of the InstaBox `replace`
    (`crates/sandbox-instabox/src/files/write.rs:76-87`). Both items report
    a false `FileWriteUnconfirmed`. That item handles a writer that Boat
    refused before it started, and option C here adds a second reconcile
    call after a lost bundle. The changes do not conflict, and neither item
    waits for the other.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: a weaker link,
    the same writer step of the Boat write, and the same lease. Its option C
    relies on the durable lease of option D of
    `plans/follow-ups/boat-unrun-attempt-staging-stays.md`, which option D
    here also needs. Build both on one lease. Neither item waits for the
    other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: the same
    cause for process calls. Option G here is option A there, so one user
    decision covers both. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same staging step, `image::STAGING`, and the same scrub budget.
    The shared runner of option C there changes how the step runs, and
    option D here changes which attempts the step removes. Neither item waits
    for the other.
- **Recommendation:** D. It keeps the choice of 1 December 2026, because one
  completion rule still covers process, read, and write attempts, and it
  keeps each write until its adapter has resolved it.
- **Action:** fix after merge, apply D, because it changes the staging
  lifecycle of several operations beyond this branch, and it keeps the
  decided choice, so it needs no user decision.
