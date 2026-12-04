# InstaBox attempts lose cleanup when their owner stops

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 4 and its
  repeat, finding 55, and review round 2, finding 106. The final call of
  round 1 fixed the file routes in the branch and split off this wider fix.
  Option E is option E of the checks of findings 4 and 55, with option D of
  the check of finding 106. Option C is option C of finding 4. Option G
  combines them. The options keep these letters.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`
  (`Attempt::prepare`, `BootstrapGuard`, and `Attempt::cleanup`),
  `crates/sandbox-instabox/src/process/launch.rs` (`LaunchLease`),
  `crates/sandbox-instabox/src/process/wait.rs` (the release poll of
  `Reader::wait`), `crates/sandbox-instabox/src/process/cleanup.rs`
  (`Reader::run`), `crates/sandbox-instabox/src/files/read.rs` and
  `crates/sandbox-instabox/src/files/write.rs` (the spawned tasks),
  `crates/sandbox-instabox/tests/instabox_control/file_drop_tests.rs`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:122-133`
  (`attempt_allocation`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/abandon.py`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py`,
  and `docs/sandbox-file-safety.md:13-16`.
- **Reason:** The owner changes the process launch path for later terminal
  and image work, and the reclaim changes shared attempt storage that Boat
  also uses.

- **Terms:**
  - **Attempt:** one trusted runtime call with a random 32-character hex ID.
    Its private staging is under `/data/home/.sandbox-instabox`, and its root
    state is under `/data/.sandbox-instabox`
    (`crates/sandbox-instabox/src/trusted_runtime/layout.rs`).
  - **Bundle:** the staged `bundle.json` of an attempt. It holds the helper
    sources and the manifest: the caller's argv, cwd, and environment, or a
    file root and path. The loader needs it for every action of the attempt.
  - **Write fence:** the root-owned symlink `<state root>/fences/<ID>` of a
    write. Its value is `revoked`, or a `commit:` record when the writer
    claimed the commit (`regular_file_cleanup.py`, `files.py:103`).
  - **Release:** the helper action that lets the detached supervisor start
    the workload.
  - **Drop:** the end of a Rust future before it completes, for example when
    a caller stops waiting.
- **Background:**
  - `Attempt::prepare` runs the bootstrap and the boundary helper, and then
    returns the attempt. During that work, `BootstrapGuard` runs the abandon
    helper in a spawned task when the future drops. On success, `prepare`
    disarms the guard. So the caller gets an attempt with no cleanup on drop.
  - So each route arms its own cleanup:
    - The process route moves the attempt into `LaunchLease`. On drop before
      release dispatch, the lease runs `clean`, and it runs `terminate` first
      only when `opening` is set (`launch.rs:48-53`).
      `Reader::wait` sets `opening` at the first provider poll.
    - The release fix of review round 1 polls the pending release in
      `Reader::wait`, and it disarms the lease at the first poll that can
      dispatch release (`LaunchLease::disarm`).
    - The file routes of review round 1 run the rest of each call in a
      spawned task that owns the attempt (`files/read.rs:31-48` and
      `files/write.rs:44-55`). After a drop, the task
      finishes the request in flight, starts no new step, and runs the
      cleanup of its phase. `file_drop_tests.rs` tests a drop at the
      download, upload, and writer replies.
  - The Boat file read also missed its guard
    (`crates/sandbox-boat/src/files/read.rs`), while the Boat transcript read
    sets it. The InstaBox terminal and image attempts come later, and each
    will need its own guard or task under the current default.
  - The fix of review round 1 for oversized process input stages a large
    bundle with an upload inside `Attempt::prepare`. The guard must stay
    armed across that upload, and abandon the attempt after a failed or
    dropped upload.
  - Review round 2 found a hole in the release path. A proven pre-start
    refusal of an exec, such as `409 machine_not_running` or
    `429 quota_exceeded`, reaches the adapter as `Error::ExecRefused`.
    - When the consumer has dropped the stream, `Reader::wait` discards the
      result of the release request. The lease is already disarmed.
    - At the end of the three-second grace, the reader has no PID, so
      `Reader::run` skips `terminate` and `clean`.
    - A scratch run with a release reply of `ExecRefused` after the drop
      recorded only `detached` and `release`. The same refusal without a
      drop recorded `terminate` and `clean`.
    - The supervisor then waits for release until its workload deadline, and
      its bundle and event log stay.
  - After a drop whose release may have run, a workload that starts after
    the grace runs to its end with no `clean`. Its root event log, which can
    hold 384 MiB (`PROCESS_EVENT_LOG_LIMIT` in `loader.py`), and its bundle
    stay on `/data` until the sandbox is deleted.
  - `docs/sandbox-file-safety.md:13-16` says: "Failed replacement attempts
    must make a bounded cleanup attempt for all provider-side staging and
    destination-temporary files. An uncertain writer must be fenced by an
    atomic revocation or reconciled as an already committed exact
    replacement."
  - An in-memory owner cannot help when the adapter process ends. It also
    cannot help when InstaBox refuses each cleanup call, for example with
    `429 quota_exceeded` while the shared request pool stays full, or with
    `409 machine_not_running` after a stop. Such staging stays on the
    sandbox disk until the sandbox is deleted, and a saved snapshot of that
    sandbox can carry it.
  - A write can stage up to 256 MiB, `FILE_TRANSFER_MAX_BYTES`. A process
    bundle holds the caller's argv, cwd, and environment.
  - The image scrub removes only staging with a trusted `finished` marker,
    and it skips each attempt with a write fence (`image_staging.py`). A
    write whose proven pre-commit failure met a failed `reconcile-resolved`
    keeps a `revoked` fence, so a reclaim with the same rule misses it. A
    `revoked` fence means that no writer can commit any more.
  - Bootstrap takes an attempt lock in `attempt_allocation`, and the abandon
    helper takes the same lock.
  - These are the longest live uses of an attempt:
    - a stream of `PROCESS_STREAM_MAX_DEADLINE`, 3,600 seconds
      (`crates/sandbox-interface/src/process_stream.rs:12`)
    - a file call of `FILE_BUDGET`, 300 seconds
      (`crates/sandbox-instabox/src/files/attempt.rs`)
    - a helper of `HELPER_TIMEOUT`, 300 seconds
    - an exec of `MAX_EXEC_TIMEOUT`, 600 seconds
      (`crates/sandbox-instabox/src/transport/runtime.rs`)
    - an attach window of `attach::MAX_BUDGET`, 540 seconds
      (`crates/sandbox-runtime-assets/src/trusted_runtime/attach.rs:15`)
  - `Attempt::cleanup` gives each cleanup action 2 seconds, `CLEANUP_TIMEOUT`.
  - `attempt.rs` is close to the 300-line limit of
    `cargo xtask rust-file-length-lint`, so a new owner needs a new module.
- **Problem:** Cleanup on drop is opt-in for each route, because
  `Attempt::prepare` disarms its guard on success. A dropped stream whose
  release InstaBox refused, or whose workload starts after the grace, gets
  no `terminate` or `clean`. No cleanup reaches an attempt whose owner is
  gone: an adapter process that ended, or a request pool that refused every
  cleanup call.
- **Impact if no action:** Each new route, such as the terminal and image
  routes, can again leave caller data on the sandbox disk after a drop. A
  refused release leaves a waiting supervisor until its deadline. After an
  adapter loss, process bundles, event logs, file chunks, and write payloads
  stay and can reach a saved snapshot.
- **Root question:** How does every InstaBox attempt release its staging, and
  settle a writer or a release that may have run, when no live call owns it
  any more?
- **Options:**
  - **E.** Return an armed owner from `Attempt::prepare` instead of a
    disarmed guard. Effort: Medium.
    - The owner takes a safe drop plan from the manifest:
      - a read: `clean`
      - a write before writer dispatch: `reconcile-resolved`, then `clean`
      - a write after writer dispatch: `reconcile`, then `clean` when it
        resolves
      - a process before release: `clean`, with `terminate` first once the
        first provider poll has run, as `LaunchLease` does today
    - Give the owner one dispatch step. The step marks the drop plan as
      uncertain at the first poll that can dispatch the request, and it
      finishes the request in the task of the owner. When the reply is a
      proven pre-start refusal, the step sets the drop plan back to the plan
      before dispatch.
    - Use the dispatch step for release and for the writer, and remove the
      separate `ExecRefused` check of the writer in `files/write.rs`.
    - The step must keep the result that the writer check gives today for
      each cause of the refusal (`files/write.rs:76-87`): a 404 gives
      `NotFound { resource: Sandbox }`, a 400 gives `Internal`, and every
      other refusal gives retryable `BackendUnavailable`. The writer check
      runs `reconcile-resolved` and `clean` before it returns.
    - Fold `BootstrapGuard` and `LaunchLease` into the owner. The terminal
      and image attempts then get drop cleanup with no new guard.
    - Tests: a drop at each phase with the mock runtime transport, as
      `crates/sandbox-instabox/src/process/_tests_/drop_tests.rs` does, a
      refused release during the drop grace and without a drop, and the
      current writer refusal test
      `provider_refusal_before_writer_start_keeps_its_error_even_when_cleanup_is_refused`
      (`crates/sandbox-instabox/tests/instabox_control/file_reconcile_tests.rs:149`),
      which expects the results above at `:165-178`. Keep the tests of
      `file_drop_tests.rs` green, and the release tests of review round 1:
      `drop_discovers_a_late_pid_while_the_release_reply_is_held`,
      `drop_discovers_a_late_pid_after_the_release_reply_fails`, and
      `workload_output_resets_idle_while_the_release_reply_is_held`
      (`crates/sandbox-instabox/src/process/_tests_/timing_tests.rs:16`,
      `:21`, and `:67`).
    - Cost: a new module, and a change to each runtime route. Outside a task,
      a drop still cuts the request in flight, and InstaBox kills a command
      when its connection is lost. E does not reach an adapter loss, a pool
      that refuses every cleanup, or a workload that starts after the grace.
  - **C.** Give every attempt a durable lease, and reclaim abandoned attempts
    on a later access. Effort: Large.
    - Bootstrap writes a root-owned expiry into the state of each attempt.
      The expiry outlasts the longest live use above, for example the
      3,600-second stream plus the 600-second exec limit.
    - Each later bootstrap reclaims expired attempts under the attempt lock.
      This reclaim rule decides by the kind of the attempt, which its bundle
      gives:
      - A process attempt: first stop a child that still matches its PID,
        start time, and boot ID through `terminate_group`, which review
        round 2 binds to the verified group members. Then remove the staging
        and the state.
      - A write attempt with a `finished` marker: remove the staging and the
        state. The writer or the reconciler that published the marker
        already removed the destination temporary.
      - A write attempt with no fence or a `revoked` fence, and no
        `finished` marker: first run `reconcile`. It writes a `revoked`
        fence when none exists, removes the payload, and removes a
        destination temporary that a killed writer left
        (`.sandbox-instabox-write-<ID>` beside the destination,
        `crates/sandbox-instabox/src/trusted_runtime/layout.rs:24`). It
        renames nothing over the destination. Only the bundle names the
        destination, and `docs/sandbox-file-safety.md:13-16` requires that
        cleanup. Remove the staging and the state only after exit 0 or 51.
        After exit 52, keep the attempt for the next reclaim.
      - A write attempt with a `commit:` fence and no `finished` marker:
        keep the attempt. Its writer claimed the commit, and a late handoff
        could replace a newer write of the same path. Its call ended with
        `FileWriteUnconfirmed`, which tells the caller to stop writes on the
        sandbox until it is reconciled or destroyed, or the caller dropped
        the call.
      - Each other attempt, or an attempt with no bundle: remove the staging
        and the state.
    - The reclaim keeps every fence. It runs `reconcile`, not
      `reconcile-resolved`, because it cannot prove that no writer remains,
      for example after a machine suspend that kept a writer process. The
      marker rule of `docs/sandbox-file-safety.md:25-30` keeps the fence of
      an uncertain writer.
    - Build it in the shared helpers, so that Boat gets the same reclaim with
      the same rule.
    - Cost: a new trusted deletion path in shared code. Each lease must
      outlast every live use, including a detached supervisor that keeps its
      bundle until it publishes its record. Each reclaimed write leaves its
      fence, and a write whose writer claimed the commit keeps its staging
      until the sandbox is deleted. C alone leaves each drop to wait for the
      expiry.
  - **G.** E and C together. E cleans each drop at once while the adapter
    runs, and C reclaims what no live owner cleans. E can land first.
    Effort: Large.
- **Left out:**
  - A guard or a task in each route, as today. It fails the goal for new
    routes, because each route can forget it, as the file routes of InstaBox
    and Boat did.
  - A direct fix of the refused release alone: a pre-release cleanup after a
    refused release in the grace, a release outcome in the lease, or a task
    for the release request. Each fixes release only, so the next dispatched
    step needs the same rule again.
  - An end of the supervisor when no release arrives within a window. It
    makes a valid call fail when a release arrives late, which is a new
    failure.
  - A `terminate` after the grace with no PID. It changes the shared drop
    rule of `docs/sandbox-process-contract.md:75-80`, "it releases the
    provider stream without a kill", which only the user can change.
  - An in-memory retry queue in the backend. The file contract asks for one
    bounded cleanup attempt, and C reclaims what that attempt leaves, also
    after an adapter restart.
  - A resident sweeper in the sandbox. C is better on every point, because
    the sweeper needs the same lease logic plus a resident process.
  - A note in the docs that accepts the leftover. It fails the goal, and it
    conflicts with `docs/sandbox-file-safety.md:13-16`.
  - A reclaim only in the InstaBox `boundary.py`. On 1 December 2026 the
    user chose one shared copy of the provider-neutral helpers, because
    copies drifted. C in the shared helpers also serves Boat.
  - An unconditional `clean` on each drop. It removes the bundle and the
    payload that `reconcile` needs, which commit `62ace00` keeps on purpose.
    An uncertain writer then cannot be reconciled, which
    `docs/sandbox-file-safety.md:13-16` requires.
  - A cancel method in `SandboxFiles`. It changes the shared interface, and a
    dropped future still needs one of the options.
- **Wider fix:** G. E makes drop cleanup the default for every route, also a
  new one, and C reclaims what no live owner cleans, also after an adapter
  loss and on Boat.
- **Previous examples:**
  - The InstaBox file routes at commit `e4fe057` and the Boat file read both
    skipped the opt-in guard.
  - Commit `62ace00` keeps the staging that an uncertain write still needs.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same lease.
    Its option D plans the lease for Boat with the same reclaim rule, the
    stop of a matching process child included. Build one lease in the shared
    helpers for both adapters. Neither item waits for the other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: the same leftover
    on Boat, a failed `reconcile-resolved` that keeps a `revoked` fence. The
    reclaim of C removes that staging later, but the bounded cleanup attempt
    that the contract requires still comes first. Neither item waits for the
    other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: the drop
    plan of E runs the resolved cleanup for a write before writer dispatch,
    so E adds a caller of the mode that that item changes. The reclaim of C
    runs `reconcile` instead. Its fix makes the resolved cleanup clean only.
    Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    function, `Attempt::cleanup`. The drop plan of E runs `reconcile` under
    the 2-second limit that that item lengthens. Neither item waits for the
    other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    its option D keeps a write's staging until the adapter resolves it or a
    lease expires. Build it on the lease of C. Neither item waits for the
    other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    its option C gives each read a lease through its download. Build it on
    the lease of C. Neither item waits for the other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: build the
    trusted deletion path of C on its directory API if it lands first.
    Neither item waits for the other.
  - `plans/follow-ups/e2b-cancelled-write-skips-cleanup.md`: the same class
    of gap in E2B, which has no shared attempt type. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: a process
    scope from that item would give the reclaim of C a stop target for
    processes that left the group. Neither item waits for the other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: the same reader
    shape in Boat. Boat has no typed refusal yet, so the refused-release rule
    of E reaches Boat only after Boat gets one. Neither item waits for the
    other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: the reclaim of C
    stops an orphaned workload through `terminate_group`, which uses the
    member routine of that item. Neither item waits for the other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    a weaker link, the same file, `bootstrap.py`. Its option A adds a Python
    version check at the start of bootstrap, and C adds the reclaim. The
    changes do not conflict.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: the same class
    in Boat, where each route must opt into cleanup on drop. Its option D is
    option E here for Boat, and its option C relies on the shared lease of
    C. Build both owners with one shape. Neither item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a weaker
    link. Its option B gives Boat the typed pre-start refusal that Boat
    lacks, and it copies the writer `ExecRefused` check that E removes. If E
    lands first, that item copies the dispatch step instead. Neither item
    waits for the other.
  - `plans/follow-ups/bundle-digest-not-bound-to-sent-bytes.md`: a weaker
    link, the same function, `Attempt::prepare` of
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`. That item
    changes how it builds the bundle, and E changes what it returns. The
    changes do not conflict.
  - `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`: a
    weaker link, the same file, `crates/sandbox-instabox/src/files/read.rs`.
    E changes the cleanup of a dropped read, and option B of that item sends
    a flag on the requests of the read. The changes do not conflict.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: a weaker
    link, the same file, `crates/sandbox-instabox/src/process/cleanup.rs`.
    That item cites the cleanup execs of `Reader::run` only as evidence that
    the login startup runs after workload code. This item changes who owns
    the cleanup. The changes do not conflict, and neither item waits for the
    other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: a weaker
    link, the same code, the attempts of
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`. Its option A
    runs the bootstrap before each port-ingress call and cleans up the
    temporary attempt. So it adds one more owner of attempt cleanup, which
    the fix here must cover. Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: a weaker
    link, the same shared attempt storage. Option C here reclaims abandoned
    attempts, and option D there cancels the attempts that have not started
    their child during the image scrub. Build both on one rule for finding
    unstarted attempts. Neither item waits for the other.
- **Recommendation:** G. E closes drops and refused steps for every route
  while the adapter runs. C covers what E cannot: an adapter loss, refused
  cleanup calls, and a workload that starts after the grace.
- **Action:** fix after merge, apply G, because E changes the process launch
  path for later terminal and image work, and C changes shared attempt
  storage that also serves Boat.
