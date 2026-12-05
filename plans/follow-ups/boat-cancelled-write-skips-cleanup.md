# A cancelled Boat write skips its cleanup

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a problem outside
  the scope that the checks of findings 4 and 55 found. It first went into
  `plans/follow-ups/boat-unrun-attempt-staging-stays.md`, and the fresh check
  of the follow-up items moved it here, because its fix differs.
- **Location:** `crates/sandbox-boat/src/files/write.rs:17-119` (`write`),
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:127` (`abandon_on_drop`),
  `crates/sandbox-boat/src/process/mod.rs:27-28` (`GatedApi`),
  `crates/sandbox-boat/src/files/_tests_/transfer_bound_tests.rs`,
  `crates/sandbox-boat/tests/boat_control/runtime_file_tests.rs`, and
  `docs/sandbox-file-safety.md:13-16`. Option D also changes
  `crates/sandbox-boat/src/files/read.rs:44`,
  `crates/sandbox-boat/src/process/execution.rs:69`, and
  `crates/sandbox-boat/src/runtime/configured/terminals.rs`.
- **Reason:** The Boat write is outside the diff of the branch that found
  the gap, and the fix needs hold tests for Boat file writes.

- **Terms:**
  - **Attempt staging:** the private directories of one Boat write. They hold
    the bundle with the root and the path, the chunks, and the assembled
    payload.
  - **Writer:** the shared trusted helper that replaces the destination file
    after the adapter has staged and verified its bytes.
  - **Reconciliation:** the loader action `reconcile` that proves that an
    uncertain writer committed, or revokes it. `reconcile-resolved` is the
    same step after a proven pre-commit failure.
  - **Drop:** the end of a Rust future before it completes, for example when
    a caller stops waiting.
- **Background:**
  - A Boat write uploads its chunks (`write.rs:52-67`), runs `assemble`
    (`:68-76`), runs the writer (`:77-84`), and then runs
    `reconcile-resolved`, `reconcile`, or `clean` (`:85-118`).
  - Each step runs in the caller's future. The write takes no
    `abandon_on_drop` guard, and no task outlives the caller.
  - `docs/sandbox-file-safety.md:13-16` says: "Failed replacement attempts
    must make a bounded cleanup attempt for all provider-side staging and
    destination-temporary files. An uncertain writer must be fenced by an
    atomic revocation or reconciled as an already committed exact
    replacement."
  - `docs/boat-runtime.md` does not say whether Boat stops a synchronous
    command when its HTTP request is cut. InstaBox kills such a command.
  - The grade of Confidence covers the skipped cleanup, which a read of
    `write.rs:52-118` shows. Nobody checked whether Boat keeps a writer
    running after its request is cut, so the late replacement in the
    impact is unproven.
  - A caller that drops a call future, for example at its own timeout or
    when its client disconnects, is normal use. The InstaBox review graded
    the same cancellation Common.
  - The InstaBox file routes had the same gap. Review round 1 of branch
    `calummoore/instabox-runtime-base-ip5a` fixed it there. Each InstaBox
    file call spawns a worker task that owns the attempt, and the caller
    awaits its result through a `oneshot` channel
    (`crates/sandbox-instabox/src/files/write.rs:44-55` and
    `crates/sandbox-instabox/src/files/read.rs:30-48`). The worker checks
    `finished.is_closed()` before each new step, so a drop starts no new
    upload, download, or writer. Its drop tests are in
    `crates/sandbox-instabox/tests/instabox_control/file_drop_tests.rs`.
  - The Boat fake-server file tests hold no reply today. The Boat process
    unit harness `GatedApi`
    (`crates/sandbox-boat/src/process/_tests_/gated_api.rs`) can hold an
    upload and each helper reply except `clean`, `terminate`, and
    `release`, so it can hold `assemble` and the writer. It is a private
    test module of `process` (`crates/sandbox-boat/src/process/mod.rs:27-28`),
    and its items are `pub(super)`.
  - Every Boat route that prepares an attempt arms its own cleanup: the
    process route (`process/execution.rs:69`), the terminal routes, which
    take `abandon_on_drop` guards (`runtime/configured/terminals.rs` and
    `terminals/transcript.rs:32`), and the file read and write
    (`files/read.rs:44` and `files/write.rs:40`).
- **Problem:** A caller that cancels a Boat write during an upload,
  `assemble`, or the writer request skips `reconcile-resolved`, `reconcile`,
  and `clean`. The bundle and the staged chunks or payload stay. A cancel
  during the writer request also leaves a writer that may have started
  neither confirmed nor revoked.
- **Impact if no action:** Caller data can stay on the sandbox disk and reach
  a saved snapshot. If Boat keeps running a writer after its request is cut,
  that writer can replace the file after a later write.
- **Root question:** How does a Boat write still remove its staging, and
  settle a writer that may have run, when its caller stops waiting?
- **Options:**
  - **A.** Add a drop guard with a plan for each phase: `reconcile-resolved`
    and `clean` before writer dispatch, and `reconcile` and then `clean`
    after it. Effort: Medium.
    - Cost: a drop still cuts the writer request in flight, so the guard
      must reconcile a writer that may have run.
  - **B.** Run the steps after `Attempt::prepare` in a task that owns the
    attempt, as the InstaBox write does. The caller awaits only the result.
    After a drop, the task finishes the step in flight, starts no new step,
    and runs the cleanup or the reconciliation of its phase. Effort: Medium.
    - Tests: holds on the upload and writer replies, with a drop at each
      hold, in the shape of the InstaBox drop tests. Move `GatedApi` to a
      test module that `files` can use, and add the tests beside
      `crates/sandbox-boat/src/files/_tests_/transfer_bound_tests.rs`. The
      Boat fake server would need a new hold mechanism instead.
    - Cost: a dropped call keeps its provider request until the step in
      flight ends, within the 300-second write budget. The Boat tests need
      held replies for file writes.
  - **C.** Rely on the durable lease of option D of
    `plans/follow-ups/boat-unrun-attempt-staging-stays.md` alone. Effort:
    Large.
    - Cost: the lease reclaims staging only after its expiry. It keeps an
      attempt whose writer claimed the commit, a `commit:` fence with no
      `finished` marker, so it never settles such a writer.
  - **D.** Give Boat one armed attempt owner for every route, as option E of
    `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md` plans
    for InstaBox. Effort: Large.
    - `Attempt::prepare` returns an owner with a drop plan for each phase: a
      read gets `clean`, a write before writer dispatch gets
      `reconcile-resolved` and `clean`, and a write after writer dispatch
      gets `reconcile` and then `clean` when it resolves.
    - The owner finishes a dispatched writer request in its own task, as B
      does, so a drop adds no uncertain writer.
    - The process, terminal, read, and write routes use the owner, so the
      read and each later route get drop cleanup with no separate guard.
    - Tests: the tests of B, and a drop test for each other route.
    - Cost: a new module, and a change to each Boat route that prepares an
      attempt.
- **Left out:**
  - An unconditional `clean` on each drop. It removes the bundle and the
    payload that `reconcile` needs. An uncertain writer then cannot be
    reconciled, which `docs/sandbox-file-safety.md:13-16` requires.
  - A new write to settle a cancelled one. It can overwrite a committed
    result.
  - A doc note that accepts the leftover. It breaks
    `docs/sandbox-file-safety.md:13-16`.
- **Wider fix:** D. One owner makes drop cleanup the default for every Boat
  route, so no route can skip it, also a new one. B fixes only the write, and
  the read keeps its separate gap. The lease of option D of
  `plans/follow-ups/boat-unrun-attempt-staging-stays.md` covers an adapter
  loss.
- **Previous examples:**
  - Review round 1 of branch `calummoore/instabox-runtime-base-ip5a` found
    and fixed the same gap in the InstaBox file routes.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md` records the Boat
    file read, which also takes no drop guard.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same file
    routes and the same leftover. That item plans an `abandon_on_drop` guard
    for the Boat file read (`files/read.rs`), as `transcript.rs:32` has.
    Option D here gives the read the owner instead of that guard. Its lease
    reclaims what the task or the owner cannot clean. Neither item waits for
    the other.
  - `plans/follow-ups/e2b-cancelled-write-skips-cleanup.md`: the same gap in
    E2B. Its fix is the same task. Neither item waits for the other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: the same file. Its
    resolved routine can serve as the phase before writer dispatch of the
    task. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    `Attempt::cleanup`. The task runs `reconcile` under the 2-second limit
    that that item lengthens. Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same class in InstaBox, where each route must opt into cleanup on drop.
    Option D here is option E of that item for Boat, and option C here
    relies on the shared lease of option C of that item. Build both owners
    with one shape. Neither item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a weaker
    link, the same writer step of the Boat write (`write.rs:77-118`). B
    moves that step into a task, and that item adds a refusal arm with a
    resolved cleanup to it. Whichever change lands second keeps the other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: a weaker
    link. The drop plan of A and the phase before writer dispatch of B run
    `reconcile-resolved`, the mode that that item changes. Neither item
    waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    a weaker link, the same Boat terminal attempt cleanup. That item keeps
    the cleanup of the identity attempt out of the export window of a Boat
    output read. Its option E gives each terminal call one cleanup scope in
    `TerminalAccess`, and its option C cleans the attempt of the read once,
    after the download. If the owner of option D here lands first, build
    that cleanup on it. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    a weaker link, the same writer step of the Boat write, and the same
    lease. Option C here relies on the durable lease of option D of
    `plans/follow-ups/boat-unrun-attempt-staging-stays.md`, which option D
    there also needs. Build both on one lease. Neither item waits for the
    other.
- **Recommendation:** B. It keeps the writer reply, so a drop adds no
  uncertain writer, and it matches the InstaBox file fix at Medium cost. D is
  the wider fix. Build it with the InstaBox owner, so that both adapters get
  one shape.
- **Action:** fix after merge, apply B, because the Boat write is outside the
  diff of the branch that found the gap.
