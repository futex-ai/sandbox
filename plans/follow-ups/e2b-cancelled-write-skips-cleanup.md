# A cancelled E2B write skips its cleanup

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a problem outside
  the scope that the check of finding 4 found.
- **Location:** `crates/sandbox-e2b/src/process/regular_file_write.rs:35-117`
  (`write` and `reconcile_failure`),
  `crates/sandbox-e2b/src/process/regular_file_cleanup.rs` (`cleanup` and
  `CLEANUP_TIMEOUT`), `crates/sandbox-e2b/src/backend/files.rs` (`write` and
  `write_to_connection`),
  `crates/sandbox-e2b/src/backend/image_realization.rs:178`,
  `crates/sandbox-e2b/src/process/_tests_/regular_file_write_cleanup_policy_tests.rs`,
  and `docs/sandbox-file-safety.md:13-16`.
- **Reason:** The fix needs new hold tests in the E2B write harness, which
  holds no reply today, and the E2B write is outside the reviewed diff.

- **Terms:**
  - **Staging file:** `/tmp/.sandbox-e2b-stage-<nonce>`, where the E2B write
    uploads the payload before the writer runs.
  - **Writer:** the shared trusted helper `REGULAR_FILE_WRITE`, which E2B
    runs as root to replace the destination.
  - **Reconciliation:** a run of the shared cleanup helper that proves that
    an uncertain writer committed, or revokes it.
  - **Drop:** the end of a Rust future before it completes, for example when
    a caller stops waiting.
- **Background:**
  - `regular_file_write::write` uploads the payload to the staging file
    through envd. It then runs the writer as root with a 300-second limit
    (`regular_file_write.rs:60-103`).
  - After an upload failure or a definitive writer rejection, it runs the
    cleanup helper. After an uncertain writer result, it runs
    `reconcile_failure`, which gives a commit, the writer's error, or
    `FileWriteUnconfirmed`.
  - Each step runs in the caller's future. The write has no drop guard and
    no task that outlives the caller.
  - The grade of Confidence covers the staging that a dropped upload leaves,
    which a read of `regular_file_write.rs:60-76` shows. Nobody checked
    whether envd keeps a writer running after its stream drops. The helper
    call `collect_before` has no drop guard
    (`crates/sandbox-e2b/src/process/connect_helpers.rs:59-130`), so the
    late writer in the impact is unproven.
  - Two callers reach this function. File writes come through `write` in
    `backend/files.rs`, after its access check. Image preparation stages each
    file through `write_to_connection` (`image_realization.rs:178`), with no
    access check for each file. A task in `regular_file_write::write` covers
    both callers. A task in the `write` of `backend/files.rs` misses image
    preparation.
  - The writer creates a root-owned `0700` temporary directory
    `.sandbox-e2b-write-<nonce>` beside the destination, and a fence below
    `/var/lib/sandbox-e2b/write-fences` (`docs/e2b-files-and-processes.md:33-44`). When
    it runs to its end, its own cleanup removes the staged payload and the
    temporary directory.
  - `docs/sandbox-file-safety.md:13-16` says: "Failed replacement attempts
    must make a bounded cleanup attempt for all provider-side staging and
    destination-temporary files. An uncertain writer must be fenced by an
    atomic revocation or reconciled as an already committed exact
    replacement."
  - E2B gives cleanup and reconciliation 30 seconds, `CLEANUP_TIMEOUT` in
    `regular_file_cleanup.rs`.
  - The E2B write unit tests mock `upload` and `stream` with Unimock
    (`regular_file_write_cleanup_policy_tests.rs`). No E2B write test holds a
    reply today.
  - A caller that drops a call future, for example at its own timeout or
    when its client disconnects, is normal use. The InstaBox review graded
    the same cancellation Common.
  - The InstaBox file routes had the same gap. Review round 1 of branch
    `calummoore/instabox-runtime-base-ip5a` fixed it there. The InstaBox
    write spawns a worker task that owns the attempt, and the caller awaits
    its result through a `oneshot` channel
    (`crates/sandbox-instabox/src/files/write.rs:44-55`). The caller gets
    `FileWriteUnconfirmed` when the worker is gone. The worker checks
    `finished.is_closed()` before each new step. Its drop tests are
    `dropping_a_write_waits_for_the_upload_then_cleans_without_uploading_more`
    and `dropping_a_write_waits_for_the_writer_then_resolves_its_outcome`
    (`crates/sandbox-instabox/tests/instabox_control/file_drop_tests.rs:62`
    and `:98`).
- **Problem:** A caller that drops an E2B write during the upload skips the
  cleanup of the staging file. A drop during the writer request skips the
  reconciliation of a writer that may have started.
- **Impact if no action:** The caller's bytes, up to 256 MiB, can stay in
  `/tmp` until the sandbox ends. A writer that started is neither confirmed
  nor revoked. It can replace the file after a later write, or leave its
  root-owned temporary directory beside the file.
- **Root question:** How does an E2B write still remove its staging, and
  settle a writer that may have run, when its caller stops waiting?
- **Options:**
  - **A.** Add a drop guard to the write. In a spawned task, it runs the
    cleanup helper before writer dispatch, and the reconciliation after it.
    Effort: Medium.
    - Cost: a drop still cuts the writer request in flight, so the guard
      must reconcile a writer that may have run.
  - **B.** Run the steps of `regular_file_write::write` in a task that owns
    the request data. The caller awaits only the result. After a drop, the
    task finishes the step in flight, starts no new step, and runs the
    cleanup or the reconciliation of its phase. Effort: Medium.
    - This is the InstaBox fix of review round 1. It covers file writes and
      image preparation.
    - Tests: holds on the upload and writer replies in the E2B write
      harness, with a drop at each hold. The E2B stream tests already have a
      gate to copy: `crates/sandbox-e2b/src/process/_tests_/stream_run/gated_open.rs`,
      "a controllable asynchronous open delegating all provider calls to
      unimock".
    - Cost: a dropped call keeps its envd requests until the step in flight
      ends, within the 300-second writer limit. The harness needs held
      replies, which it does not have today.
  - **C.** Add a durable lease to the E2B write staging, and reclaim it on a
    later access. Effort: Large.
    - It also covers a lost adapter process.
    - Cost: E2B has no shared attempt type, so it needs its own lease and
      reclaim.
- **Left out:**
  - An unconditional cleanup on each drop. It removes the evidence that the
    reconciliation needs. An uncertain writer then cannot be reconciled,
    which `docs/sandbox-file-safety.md:13-16` requires.
  - A new write to settle a cancelled one. It can overwrite a committed
    result.
  - A doc note that accepts the leftover. It breaks
    `docs/sandbox-file-safety.md:13-16`.
- **Wider fix:** B. A task that owns each write makes its cleanup
  independent of the caller's future, so no drop can skip it. C also covers
  an adapter loss.
- **Previous examples:**
  - Review round 1 of branch `calummoore/instabox-runtime-base-ip5a` found
    the same gap in the InstaBox file routes.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md` records the same
    gap for Boat writes.
- **Related:**
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: the same gap
    in Boat. Its fix is the same task. Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same class in InstaBox, for the routes that come later and for an adapter
    loss. Neither item waits for the other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: the same
    E2B cleanup after an upload failure or a definitive rejection. Its fix
    stops that cleanup from changing the owner of a destination that already
    holds the bytes. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    E2B cleanup limit, `CLEANUP_TIMEOUT`, which bounds the reconciliation
    that B runs in its task. Neither item waits for the other.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: a weaker
    link, the same file, which it cites for `WRITE_TIMEOUT`. The changes do
    not conflict.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: a weaker link.
    Its option D changes the `false` mode of the reconciler, which the E2B
    cleanup after an upload failure or a rejection uses
    (`regular_file_write.rs:73` and `:91`). The task of B here runs the same
    cleanup. Neither item waits for the other.
- **Recommendation:** B. It keeps the writer reply, so a drop adds no
  uncertain writer, and it matches the InstaBox fix.
- **Action:** fix after merge, apply B, because the E2B write is older than
  the reviewed diff and outside its scope.
