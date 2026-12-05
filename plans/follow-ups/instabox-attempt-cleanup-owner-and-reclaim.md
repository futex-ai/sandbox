# InstaBox attempts lose cleanup when their owner stops

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 4 and its
  repeat, finding 55, and review round 2, finding 106. The final call of
  review round 1 of that branch fixed the file routes in the branch and
  split off this wider fix. Option E is option E of the checks of findings 4
  and 55, with option D of the check of finding 106. Option C is option C of
  finding 4. Option G combines them. The options keep these letters. Updated
  2026-12-04, from branch `calummoore/instabox-terminals-4o56`, review round
  1 of that branch, finding 4 and its finding check: the three terminal
  cases, the loader lock of the check's option D in the reclaim rule of
  option C, and the rename of `BootstrapGuard` to `AbandonAttempt`. Updated
  2026-12-05, from branch `calummoore/instabox-terminal-budgets-8jhk`,
  review round 1, finding 3: `CLEANUP_TIMEOUT` is 5 seconds since a design
  call of that day. Updated 2026-12-05, from branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 58
  and its finding check: file results again wait for a bounded `clean`, and
  option C here is the after-merge part of that finding. It covers file
  staging that a caller exit, a drop whose cleanup fails, or a lost adapter
  leaves.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`
  (`Attempt::prepare`, `AbandonAttempt`, and `Attempt::cleanup`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`
  (`Attempt::abandon_on_drop`, `AbandonAttempt::disarm`, and
  `AbandonAttempt::clean`),
  `crates/sandbox-instabox/src/terminal/attempt.rs` (`TerminalAccess::helper`
  and `TerminalAccess::launch`),
  `crates/sandbox-instabox/src/terminal/input.rs` (`write` and `deliver`),
  `crates/sandbox-instabox/src/terminal/transcript.rs` (`read`),
  `crates/sandbox-instabox/tests/instabox_control/terminal_drop_tests.rs`,
  `crates/sandbox-instabox/tests/instabox_control/terminal_lifecycle_tests.rs`
  (`terminal_launch_cleans_staging_only_with_proof_that_no_supervisor_started`),
  `crates/sandbox-instabox/src/process/launch.rs` (`LaunchLease`),
  `crates/sandbox-instabox/src/process/wait.rs` (the release poll of
  `Reader::wait`), `crates/sandbox-instabox/src/process/cleanup.rs`
  (`Reader::run`), `crates/sandbox-instabox/src/files/read.rs` and
  `crates/sandbox-instabox/src/files/write.rs` (the spawned tasks),
  `crates/sandbox-instabox/tests/instabox_control/file_drop_tests.rs`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:122-134`
  (`attempt_allocation`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py`
  (`load` and `read_bundle`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:247`
  (`clean_attempt`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/abandon.py`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py`,
  and `docs/sandbox-file-safety.md:13-16`.
- **Reason:** The owner changes the process launch path and the terminal
  routes, and the reclaim and the loader lock change shared attempt storage
  and the shared loader, which Boat also uses.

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
    claimed the commit (`regular_file_cleanup.py`, `files.py:107`).
  - **Release:** the helper action that lets the detached supervisor start
    the workload.
  - **Drop:** the end of a Rust future before it completes, for example when
    a caller stops waiting.
  - **Abandon helper:** the root script `abandon.py`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/abandon.py`).
    It removes the staging and the root state of one attempt under the
    attempt lock, also when the attempt has no bundle.
  - **Trusted loader:** the root script `loader.py`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py`).
    It checks the attempt directories, reads the bundle against its digest,
    and runs one helper action of that bundle.
- **Background:**
  - `Attempt::prepare` runs the bootstrap and the boundary helper, and then
    returns the attempt. During that work, an `AbandonAttempt` guard runs the
    abandon helper in a spawned task when the future drops. On success,
    `prepare` disarms the guard. So the caller gets an attempt with no
    cleanup on drop.
  - So each route arms its own cleanup:
    - The process route moves the attempt into `LaunchLease`. On drop before
      release dispatch, the lease runs `clean`, and it runs `terminate` first
      only when `opening` is set (`launch.rs:96-101`).
      `Reader::wait` sets `opening` at the first provider poll.
    - The release fix of branch `calummoore/instabox-runtime-base-ip5a`
      polls the pending release in `Reader::wait`, and it disarms the lease
      at the first poll that can dispatch release (`LaunchLease::disarm`).
    - Since a review fix of the same branch, the file routes run the rest of
      each call in a spawned task that owns the attempt
      (the spawned task of `read` in `files/read.rs` and of `write` in
      `files/write.rs`). After a drop, the
      task finishes the request in flight, starts no new step, and runs the
      cleanup of its phase. `file_drop_tests.rs` tests a drop at the
      download, upload, and writer replies.
    - On a normal return, each file task awaits a bounded `clean` before it
      sends the result. The transfer and writer work ends `CLEANUP_TIMEOUT`,
      5 seconds, before the 300-second `FILE_BUDGET` deadline (`WORK_BUDGET`
      and `work_deadline` in `files/attempt.rs`). So a read, and a write that
      its writer confirms, run `clean` inside the budget. A write that first
      needs `reconcile-resolved` or `reconcile` can return up to 5 seconds
      later. A write that `reconcile` does not settle returns
      `FileWriteUnconfirmed` and runs no `clean`, because a later
      reconciliation needs its staging. The Boat file read uses the same
      order.
    - On 5 December 2026, commit `04e502f` briefly sent the file result
      first and left `clean` to the task. A caller could then stop its Tokio
      runtime right after the result, and the runtime shutdown cancelled the
      task before `clean` reached InstaBox. Review round 2 of branch
      `calummoore/instabox-sandbox-provider-egfl`, finding 58, found this,
      and the same branch restored the wait.
    - The task still runs on the runtime of the caller. A caller that exits,
      or stops its runtime, while a file call runs still cancels the task
      and its cleanup. A drop whose cleanup InstaBox refuses and a lost
      adapter process also leave the staging. A file read can export up to
      256 MiB of private bytes into staging, and a write can stage up to
      256 MiB of payload.
  - The Boat file read also missed its guard
    (`crates/sandbox-boat/src/files/read.rs`), while the Boat transcript read
    sets it. The InstaBox image attempts come later, and each will need its
    own guard or task under the current default.
  - The InstaBox terminal routes arm their own guard.
    `Attempt::abandon_on_drop` returns an armed `AbandonAttempt`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`):
    - A helper call, an input, and an output read run `clean` through
      `AbandonAttempt::clean` after their work. Only a `clean` that succeeds
      disarms the guard. Otherwise the drop of the guard runs the abandon
      helper once, in a spawned task, with the 5-second `CLEANUP_TIMEOUT`.
      Nothing tries again after that.
    - A launch bundle holds the helper sources and a manifest with the
      terminal ID, the create-operation ID, the transcript limit, the
      caller's initial working directory, and the tag prefix.
    - A launch disarms the guard before the launch exec, because a supervisor
      that starts late still needs the bundle (`TerminalAccess::launch` in
      `crates/sandbox-instabox/src/terminal/attempt.rs`). Before the
      exec, it runs `clean` when it cannot build the launch request. After
      the exec, it runs `clean` only after a proven pre-start refusal of the
      exec, or after a normal nonzero exit of the launcher, which proves that
      no supervisor started. After a lost, timed-out, signaled, or
      OOM-killed reply, an exit 0 with output on stderr, or another unclear
      launch reply, it keeps the bundle and returns `BackendUnavailable`
      (the match on the launch result in `TerminalAccess::launch`).
    - A supervisor that starts removes its own attempt staging after it
      publishes its record, or after it fails to publish it. Its
      `terminal_supervise` calls `clean_attempt` for that
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:184`),
      which `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:247`
      defines.
  - Three terminal cases leave staging that no call removes:
    - Input above 786,432 bytes (768 KiB), up to the shared 4 MiB, travels in
      one upload to the staged file `terminal-input` of the attempt (`deliver`
      in `crates/sandbox-instabox/src/terminal/input.rs`). When InstaBox then
      refuses the input helper, the `clean`, and the abandon helper, the
      caller's input stays. An example is `409 machine_not_running` from a
      machine that a user suspended after the upload. Typed input can hold
      passwords.
    - A launch keeps its bundle after every unclear launch reply, also when
      InstaBox refuses nothing, as the bullet above says. When its
      supervisor never started, nothing removes that bundle. The test
      `terminal_launch_cleans_staging_only_with_proof_that_no_supervisor_started`
      (`crates/sandbox-instabox/tests/instabox_control/terminal_lifecycle_tests.rs:170-218`)
      expects one retained attempt and no launch after five launch replies:
      a timed-out, a signaled, and an OOM-killed reply, an exit 0 with output
      on stderr (`:179-180`, `:188`), and a `503` reply. Recovery reads the
      record with a new attempt, and the launch attempt ID is random, so no
      later call removes that bundle.
    - An output read exports up to `max_bytes`, at most 256 MiB, of the
      transcript into the `chunk-<n>` files of its attempt staging (`read` in
      `crates/sandbox-instabox/src/terminal/transcript.rs`). When InstaBox
      refuses its `clean` and its abandon helper, those transcript bytes
      stay.
    - The Terminals section of
      `docs/instabox-terminals-images-and-screens.md:41-46` and the
      terminal bullet of `crates/sandbox-instabox/README.md:179-185` state
      the leftovers of staged input and of exported transcript ranges today.
      Neither page states the leftover bundle of a launch.
  - The trusted loader reads the bundle without the attempt lock
    (`load` and `read_bundle` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py`),
    but the abandon helper takes that lock (`abandon.py`). So a removal
    cannot fence a late supervisor. A supervisor that read its bundle just
    before the removal still starts and publishes its record.
  - The fix for oversized process input on branch
    `calummoore/instabox-runtime-base-ip5a` stages a large bundle with an
    upload inside `Attempt::prepare`. The guard must stay armed across that
    upload, and abandon the attempt after a failed or dropped upload.
  - The second review round of branch `calummoore/instabox-runtime-base-ip5a`
    found a hole in the release path. A proven pre-start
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
  - `Attempt::cleanup` gives each cleanup action 5 seconds, `CLEANUP_TIMEOUT`.
    A design call of 5 December 2026 raised it from 2 seconds. In the live
    run of 4 December 2026, each cleanup exec took up to 2 seconds, and one
    was cut at the 2-second limit. The call allows 3 seconds for one exec
    and a 2-second margin.
  - `attempt.rs` is close to the 300-line limit of
    `cargo xtask rust-file-length-lint`, so a new owner needs a new module.
- **Problem:** Cleanup on drop is opt-in for each route, because
  `Attempt::prepare` disarms its guard on success. A dropped stream whose
  release InstaBox refused, or whose workload starts after the grace, gets
  no `terminate` or `clean`. No cleanup reaches an attempt whose owner is
  gone: an adapter process that ended, or a request pool that refused every
  cleanup call. The terminal routes add three cases: staged input above
  786,432 bytes when InstaBox refuses the delivery and both cleanups, the
  bundle of a launch whose reply was unclear and whose supervisor never
  started, also when InstaBox refused nothing, and the transcript chunks of
  an output read when InstaBox refuses its `clean` and its abandon helper.
- **Impact if no action:** Each new route, such as the image routes, can
  again leave caller data on the sandbox disk after a drop. A refused release
  leaves a waiting supervisor until its deadline. After an adapter loss,
  refused cleanup calls, or an unclear launch reply, process bundles, event
  logs, file chunks, write payloads, terminal input, terminal launch
  bundles, and transcript chunks stay and can reach a saved snapshot. Later
  attempts can add more files.
- **Root question:** How does every InstaBox attempt release its staging, and
  settle a writer, a release, or a terminal launch that may have run, when
  no live call owns it any more?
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
      - a terminal helper call, input, or output read: `clean`, as
        `AbandonAttempt::clean` does today
      - a terminal launch: `clean` before the launch dispatch, and no cleanup
        after it, because a late supervisor still needs the bundle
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
    - Fold `AbandonAttempt` and `LaunchLease` into the owner. The terminal
      routes then use the owner instead of their own `AbandonAttempt`, and
      the image attempts get drop cleanup with no new guard.
    - Tests: a drop at each phase with the mock runtime transport, as
      `crates/sandbox-instabox/src/process/_tests_/drop_tests.rs` does, a
      refused release during the drop grace and without a drop, and the
      current writer refusal test
      `provider_refusal_before_writer_start_keeps_its_error_even_when_cleanup_is_refused`
      (`crates/sandbox-instabox/tests/instabox_control/file_reconcile_tests.rs:149`),
      which expects the results above at `:165-178`. Keep the tests of
      `file_drop_tests.rs` green, and the release tests of the release fix
      of branch `calummoore/instabox-runtime-base-ip5a`:
      `drop_discovers_a_late_pid_while_the_release_reply_is_held`,
      `drop_discovers_a_late_pid_after_the_release_reply_fails`, and
      `workload_output_resets_idle_while_the_release_reply_is_held`
      (`crates/sandbox-instabox/src/process/_tests_/timing_tests.rs:16`,
      `:21`, and `:67`).
    - Cost: a new module, and a change to each runtime route. Outside a task,
      a drop still cuts the request in flight, and InstaBox kills a command
      when its connection is lost. E does not reach an adapter loss, a pool
      that refuses every cleanup, or a workload that starts after the grace.
      It does not reach the staged input or the transcript chunks of the
      three terminal cases either, because InstaBox refuses their cleanup
      calls too. For a launch, E runs no cleanup after the launch dispatch by
      design, because a late supervisor still needs the bundle. So E leaves
      the bundle of a launch whose supervisor never started.
  - **C.** Give every attempt a durable lease, and reclaim abandoned attempts
    on a later access. Effort: Large.
    - Bootstrap writes a root-owned expiry into the state of each attempt.
      The expiry outlasts the longest live use above, for example the
      3,600-second stream plus the 600-second exec limit.
    - Each later bootstrap reclaims expired attempts under the attempt lock.
      This reclaim rule decides by the kind of the attempt, which its bundle
      gives:
      - A process attempt: first stop a child that still matches its PID,
        start time, and boot ID through `terminate_group`, which a fix of
        the second review round of branch
        `calummoore/instabox-runtime-base-ip5a` binds to the verified group
        members. Then remove the staging and the state.
      - A write attempt with a `finished` marker: remove the staging and the
        state. The writer or the reconciler that published the marker
        already removed the destination temporary.
      - A write attempt with no fence or a `revoked` fence, and no
        `finished` marker: first run `reconcile`. It writes a `revoked`
        fence when none exists, removes the payload, and removes a
        destination temporary that a killed writer left
        (`.sandbox-instabox-write-<ID>` beside the destination,
        `crates/sandbox-instabox/src/trusted_runtime/layout.rs:32`). It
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
      - A terminal launch attempt: remove the staging and the state under
        the attempt lock. The loader lock of the next bullet makes this safe
        while a late supervisor can still start.
      - Each other attempt, or an attempt with no bundle: remove the staging
        and the state. This covers the staged input of a terminal input and
        the transcript chunks of an output read.
    - The trusted loader takes the attempt lock before it uses a launch
      bundle, so a reclaim revokes a late launch:
      - For `terminal-supervise`, `load` in
        `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py`
        takes the lock that `attempt_allocation` and `abandon.py` take before
        `read_bundle` reads the bundle. It holds the lock until the supervisor
        removes its staging (`clean_attempt`).
      - A supervisor that starts after a reclaim then finds no bundle and
        publishes no record. A reclaim that comes while a supervisor holds
        the lock removes nothing until that supervisor has published its
        record and removed its staging.
      - This follows the rule of `attempt_allocation` and of the `cancel`
        marker of the process path: revoke before use.
      - The loader is shared, so the same lock reaches Boat.
        `plans/follow-ups/boat-unrun-attempt-staging-stays.md` plans the
        same lock in its options C and D. Build one lock for both adapters.
      - Test the lock order with real accounts.
        `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_detached_tests.rs`
        runs the generated detached launch command, so it can hold that
        test.
    - The reclaim keeps every fence. It runs `reconcile`, not
      `reconcile-resolved`, because it cannot prove that no writer remains,
      for example after a machine suspend that kept a writer process. The
      marker rule of `docs/sandbox-file-safety.md:25-30` keeps the fence of
      an uncertain writer.
    - Build it in the shared helpers, so that Boat gets the same reclaim with
      the same rule.
    - C covers file staging that no live call cleans: after a caller exit or
      a stopped runtime during a file call, after a drop whose cleanup
      InstaBox refuses, and after a lost adapter. It keeps the data that an
      uncertain write needs for `reconcile`.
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
    conflicts with `docs/sandbox-file-safety.md:13-16`. The terminal
    leftover sentences that the docs carry today state the current limit
    only until this fix, as **Done when** says.
  - Deleting the bundle at once after an uncertain launch. Without the
    loader lock of C, it can remove a bundle that a delayed supervisor still
    needs.
  - Repeating the cleanup while the machine stays suspended. InstaBox
    refuses every exec on a suspended machine, so it cannot remove anything.
  - Starting the input helper before the upload, so that the helper removes
    the input itself. InstaBox kills a command when its exec stream closes,
    so a helper that waits for a later upload dies with a lost stream.
  - Keeping all terminal input off the disk, with up to six inline parts for
    input above 786,432 bytes. It changes the user's decision of 3 December
    2026 on InstaBox terminal input: input of at most 786,432 bytes travels
    inline, and larger input, up to the shared 4 MiB, uses the staged
    upload. Only the user can change that decision. It also leaves the
    launch bundle and the transcript chunks.
  - A durable cleanup record for terminal attempts only. C covers the same
    terminal cases with one rule for every attempt kind.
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
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md` records the same
    terminal cases on Boat: the bundle of a launch that never ran, and
    terminal input after a stop.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same problem
    on Boat, with the same lease and the same lock. Its option D plans the
    lease for Boat with the same reclaim rule, the stop of a matching process
    child included. Its options C and D take the attempt lock in the shared
    loader before it reads a launch bundle, as the loader lock of C here
    does. Build one lease and one loader lock in the shared helpers for both
    adapters. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: a
    weaker link, the same completion deadline. `AbandonAttempt::clean` of
    each terminal call runs `clean` until the earlier of the completion
    deadline of the call and the 5-second `CLEANUP_TIMEOUT`. Option B of
    that item lets a helper reply arrive after the execution cutoff, so its
    reply limit must leave the time that this cleanup needs. Neither item
    waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same test file. The real-UID test of the loader lock of C can
    run the generated launch command, as
    `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_detached_tests.rs`
    does, which that item names as its precedent. Neither item waits for the
    other.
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
    the 5-second InstaBox limit that that item lengthens. Neither item waits
    for the other.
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
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    code. Its option E gives every InstaBox exec call site one mapping of a
    confirmed refusal, the writer included. The dispatch step of option E
    here must keep the results by cause of the writer. Build that step on the
    mapping if the mapping lands first. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-result-exit-code-public.md`: a weaker
    link, the same launch cleanup decision. Its option D keeps the staging of
    a nonzero launch reply with output, which the reclaim of option C here
    then removes. Neither item waits for the other.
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
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    InstaBox release and cleanup path, `launch.rs`, `wait.rs`, and
    `cleanup.rs` under `crates/sandbox-instabox/src/process/`. Its option B
    sends a budget with the InstaBox `release`, and this item changes who
    cleans an attempt that ends early. Whichever item lands second keeps the
    change of the other. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    proof. Option E here uses a proven pre-start refusal to restore the
    cleanup plan before dispatch. That item ports the InstaBox launch result
    to Boat, so that a Boat resize that fails before `release` returns its
    typed error. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: a shared
    wider fix. Its option D publishes the result of a process call before
    the cleanup and runs the cleanup in the spawned reader task. Option E
    here folds `LaunchLease` and `AbandonAttempt` into one owner that runs
    the cleanup in its own task. If E lands first, D runs the cleanup
    through that owner. Option D there also lets the armed `AbandonAttempt`
    guard of `Attempt::prepare` spawn the abandon of a failed bootstrap,
    instead of awaiting it, which changes the same guard as E here.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
- **Recommendation:** G. E closes drops and refused steps for every route
  while the adapter runs. C covers what E cannot: an adapter loss, refused
  cleanup calls, a workload that starts after the grace, and a terminal
  launch whose supervisor never started.
- **Action:** fix after merge, apply G, because E changes the process launch
  path and the terminal routes, and C changes shared attempt storage and the
  shared loader, which also serve Boat.
- **Done when:** The fix also removes the leftover sentences that describe
  today's terminal leftovers: the paragraph on staged input and exported
  transcript ranges in the Terminals section of
  `docs/instabox-terminals-images-and-screens.md`, and the matching
  sentences of the terminal bullet under "Behaviour At The Boundary" in
  `crates/sandbox-instabox/README.md`.
