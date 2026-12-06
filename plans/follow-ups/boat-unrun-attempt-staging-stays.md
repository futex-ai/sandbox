# Never-run attempt staging stays in the sandbox

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #22, review finding 12 of round
  3 and its finding check of 2026-11-29. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`. On 2026-12-02 the branch
  `calummoore/agent37-sandbox-provider-jnf8` added the Agent37 facts, and on
  2026-12-03 its review round 2 added the cleanup that a wake refusal
  blocks.
- **Location:** `crates/sandbox-boat/src/runtime/configured/terminals.rs:108`,
  `crates/sandbox-boat/src/runtime/configured/terminals.rs:140`,
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:170`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:122-133`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/abandon.py:47`,
  `crates/sandbox-boat/src/process/launch.rs:64`,
  `crates/sandbox-boat/src/process/cleanup.rs:12`,
  `crates/sandbox-boat/src/files/read.rs:44`, `docs/boat-runtime.md:169-174`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:76-91`,
  `crates/sandbox-agent37/src/runtime/attempt.rs:208-259`,
  `crates/sandbox-agent37/src/process/reader.rs:97-115`.
- **Reason:** The case is rare, and the fix adds a trusted deletion path to
  the shared bootstrap, outside the terminal work.

- **Terms:**
  - **Attempt:** one trusted runtime operation with a random 32-character
    hex ID. Its controller staging is `/home/user/.sandbox-boat/<ID>/`, and
    its root state is `/var/lib/sandbox-boat/<ID>/`. Boat's validated
    `RuntimeLayout` gives both roots
    (`crates/sandbox-boat/src/trusted_runtime/layout.rs:9-10`), and
    `attempt.rs:105-107` builds the path of a staged file under the staging
    root. Bootstrap creates both as private `0700` directories
    (`bootstrap.py:153`, `:201`), and the loader checks their owners and modes
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:110-113`).
  - **Bundle:** the staged `bundle.json` of an attempt, with the helper
    sources and the manifest. A process manifest holds the caller's argv,
    cwd, and environment.
  - **Abandon helper:** `abandon.py`. It removes the two directories of one
    attempt under the attempt lock. `AbandonAttempt` runs it when a cleanup
    guard drops (`attempt.rs:170-190`).
  - **Write fence:** the root record `/var/lib/sandbox-boat/fences/<ID>`
    that an uncertain file write keeps, so that its attempt is not removed
    while the write could still commit. Its value is `revoked`, or a
    `commit:` record when the writer claimed the commit. The `writer`
    function of the loader passes its path
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:107`).
- **Background:**
  - A Boat stop refuses every command on the stopped sandbox. The live check
    of 2026-11-28 saw `POST /commands` answer HTTP 409 with
    `machine_not_running`. Boat's command docs name the refusal
    `409 sandbox_not_ready` with `retryable: false`.
  - The runtime transport maps every status except 200, 404, 401, and 403
    to `Unavailable`, so the refusal detail is lost
    (`crates/sandbox-boat/src/transport/runtime.rs:66-71`).
  - Terminal create uploads a bundle and then starts the detached
    supervisor. Before the start, it disarms its cleanup guard, because an
    uncertain launch may still publish a record with that bundle
    (`runtime/configured/terminals.rs:107-108`).
  - A refused or lost start returns `BackendUnavailable` and removes
    nothing (`terminals.rs:126`). Recovery then opens a different attempt.
    Only a start that Boat rejects as invalid, not found, or unauthorized
    runs `clean` (`terminals.rs:117-125`).
  - Terminal input uploads the bytes and then runs the input helper
    (`terminals.rs:140-157`). If the sandbox stops after the upload, Boat
    refuses the input helper, the `clean` helper, and the abandon helper that
    runs when the guard drops.
  - A process start and a stream stop run the `terminate` and `clean`
    helpers (`process/launch.rs:64-72`, `:75-89`, `process/cleanup.rs:12-55`).
    After a refused start, or a stop during a stream, these helpers fail in
    the same way.
  - A file read sets no `abandon_on_drop` guard after `Attempt::prepare`,
    and it ignores the result of its `clean` call (`files/read.rs:44-58`). If
    a caller drops the read, or `clean` fails, the staged chunks stay. The
    transcript read sets the guard
    (`crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:32`).
  - A cancelled file write also skips its cleanup and its reconciliation.
    `plans/follow-ups/boat-cancelled-write-skips-cleanup.md` records it,
    because its fix does not need a lease or a stopped sandbox.
  - Bootstrap already takes an attempt lock in `attempt_allocation`
    (`bootstrap.py:122-133`), and the abandon helper takes the same lock
    (`abandon.py:69`). The process path revokes a waiting supervisor with a
    `cancel` marker. The `terminate` action publishes it, and `supervise`
    checks it before it starts the child
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`).
  - The image scrub removes only staging with a trusted `finished` marker,
    and it skips fenced attempts
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:72-94`).
    Read, write, and reconcile attempts write that marker in one completion
    step at the end of `dispatch()`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:124-152`).
    A read is marked whenever its action ends, also on an error (`:129-131`,
    `:149-152`). A write is marked only when the shared writer exits 0, and a
    reconciliation only when the reconciler exits 0 or 51 (`:134-140`).
    - Since commit `62ace00` of 1 December 2026, a write that exits with
      another code keeps its staging without a marker until a reconciliation
      resolves it. The test
      `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:184-245`)
      covers it. A fence sync fails after the commit, so the write exits 49.
      The scrub keeps the bundle, `reconcile-resolved` exits 51, and the next
      scrub removes the attempt.
    - So the image scrub now removes the chunks of a file read whose `read`
      action ran, also when the caller dropped the read or its `clean`
      failed. The test
      `image_staging_cleanup_removes_completed_file_reads_without_clean`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:140-164`)
      covers it. Outside image preparation, those chunks still stay until
      the sandbox is deleted.
    - A read that stops before its `read` action runs leaves its bundle
      without a marker. None of the other cases above writes that marker.
    - The completion step is best effort. A failure to save the marker
      (`OSError` or `ValueError`) does not change the exit status of the
      action. The test
      `completion_record_failures_preserve_committed_and_missing_file_results`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/file_tests.rs:33-63`)
      covers it.
    - So when the save of the marker fails and the bounded `clean` also
      fails, the staging of a completed read, write, or reconciliation stays
      without a marker. `Attempt::cleanup` gives `clean` 2 seconds
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`). The
      image staging step keeps that staging, because it removes only staging
      with a valid marker.
  - `docs/boat-runtime.md:169-174` states the result for input today: "The
    input helper removes the input bytes after delivery and after a failure
    that it detects. When the helper never runs, for example because the
    sandbox stops after the upload, the bytes stay in private controller
    staging. Today only sandbox deletion removes them. The image scrub
    removes only completed staging, so a saved snapshot of that sandbox can
    contain those bytes." An orchestrator call of 2026-11-29 narrowed that
    text until this fix.
  - `crates/sandbox-boat/README.md:227` says: "Normal completion and
    confirmed cleanup remove transient attempt staging." No protocol doc
    requires the removal of the staging of a terminal launch that never ran.
  - The finding check of 2026-11-29 graded the finding Low. It measured the
    launch leftover at about 97 KB: the 72,444 bytes of helper sources, which
    were 96,604 bytes as base64, and the manifest. The sources grew since
    then: at commit `f8f7956`, the 11 sources of `source_map()`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:175-203`)
    hold 80,725 bytes, or 107,644 bytes as base64, about 108 KB. The
    workload cannot read the leftover. The same check then found the input
    bytes and the process bundles. They hold caller data, so this item grades Medium.
  - The review of 2026-11-29 recommended B. The finding check changed the
    recommendation to D.
  - The Agent37 adapter has the same class. It runs a copy of the same
    bootstrap and abandon helpers (`crates/sandbox-agent37/src/trusted_runtime/`).
    - Its terminal launch hands cleanup to the supervisor before it sends the
      start (`crates/sandbox-agent37/src/runtime/terminal.rs:76-91`). So after
      a start error, the launch bundle stays in private controller staging
      until the instance is deleted. The bundle holds the working directory
      and the terminal identity.
    - Process and terminal attempts run the abandon helper when their call
      ends or their `Attempt` drops, with a 2-second budget
      (`crates/sandbox-agent37/src/runtime/attempt.rs:208-259`). File
      attempts disarm that abandon
      (`crates/sandbox-agent37/src/runtime/file.rs:86`) and run their own
      `clean` step with a 25-second budget instead, also when the attempt
      drops (`file.rs:28`, `:232-236`, `:239-252`). When the cleanup exec
      fails, the staging stays too. For terminal input, that staging holds
      the input bytes.
    - Since commit `a52a943` of 2026-12-03, after an exec answer that shows
      that the instance is not running, a call that must not wake the
      instance sends its abandon exec only after a new control read shows
      `running` (`crates/sandbox-agent37/src/transport/exec.rs:137-141`).
      While the instance sleeps, the staging of an attempt whose supervisor
      never started stays, with the caller's argv, cwd, and environment.
      `docs/agent37-adapter.md`, section "Processes And Files", states this
      case.
    - A process run that cannot prove that its supervisor stopped hands
      cleanup to the supervisor. So does a run whose abandon exec that rule
      blocks after its launch may have been sent
      (`crates/sandbox-agent37/src/process/reader.rs:97-115`).
    - `docs/agent37-adapter.md`, section "Image Preparation, Terminals, And
      Screens", states the terminal cases.
    - Option D, built in the shared bootstrap and abandon helpers, also
      covers Agent37 after
      `plans/follow-ups/agent37-copied-trusted-runtime.md` replaces its copy.
- **Problem:** Staging that no live attempt owns stays on the sandbox disk
  until the sandbox is deleted. For example, the Boat terminal launch
  disarms its cleanup guard before the start (`terminals.rs:108`), and a
  refused or lost start returns through the catch-all arm with no cleanup
  (`terminals.rs:126`). This covers five cases:
  - the bundle of a terminal launch that never ran
  - the caller's terminal input bytes
  - a process bundle with argv, cwd, and environment
  - the chunks of a dropped file read
  - the staging of a completed read, write, or reconciliation whose marker
    save and bounded `clean` both failed
- **Impact if no action:** The workload cannot read the leftovers, and the
  caller still gets `BackendUnavailable` and a correct recovery. But caller
  data, such as terminal input, can stay on disk and reach a saved snapshot
  and each sandbox made from it.
- **Root question:** How does the adapter remove the staging of an attempt
  that never ran, or that its owner left, once helpers can run again?
- **Options:**
  - **A.** Add typed start refusals to the runtime transport, which maps a
    409 to `Unavailable` today. Track the attempt IDs of refused starts, so
    that the next running access cleans them. Effort: Medium.
    - Cost: the IDs live in adapter memory, so an adapter restart loses
      them. A start that never reached Boat gives no refusal to track.
  - **B.** Add a durable staging owner for detached starts. It covers only
    detached starts, but the same stop also strands the staging of collected
    helpers, such as terminal input. Effort: Large.
  - **C.** Key the launch staging to the create. Effort: Medium.
    - Derive the launch attempt ID from the terminal ID and the
      create-operation ID.
    - For `terminal-supervise`, the loader takes the attempt lock that
      `abandon.py` takes. It takes the lock before it reads the bundle and
      holds it until the supervisor removes its staging. This follows the
      rule of `attempt_allocation` and the `cancel` marker: revoke before
      use.
    - Recovery runs the abandon helper for that attempt before it reads the
      record. If the abandon helper fails, recovery returns
      `BackendUnavailable`, not `None`.
    - It also removes the staging of a start that never reached Boat. A
      supervisor that starts after the revocation finds no bundle and writes
      no record.
    - Cost: cleanup happens only when the caller recovers on a running
      sandbox. The lock order needs real-UID tests. Terminal input and
      process and file attempts stay uncovered.
    - If a branch splits the work, C is a better direct fix than A. It
      survives an adapter restart, needs no typed transport errors, and also
      covers starts that never reached Boat.
  - **D.** Give every attempt a lease. Effort: Large.
    - Bootstrap writes a root-owned expiry into the state directory of each
      attempt. The expiry is the attempt budget plus Boat's longest command
      timeout and start wait. The values today:
      - The longest attempt budget is a stream, at most
        `PROCESS_STREAM_MAX_DEADLINE`, 3,600 seconds
        (`crates/sandbox-interface/src/process_stream.rs:12`).
      - A detached start has the command timeout
        `DETACHED_COMMAND_TIMEOUT`, 600 seconds
        (`crates/sandbox-boat/src/runtime/configured/terminals.rs:31`).
      - A trusted helper call has at most 300 seconds
        (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:133`).
    - Bootstrap runs for every later attempt. Under the attempt lock, it
      reclaims expired attempts by one reclaim rule, which the InstaBox lease
      shares. The kind of the attempt, which its bundle gives, decides:
      - A process attempt: first stop a child that still matches its PID,
        start time, and boot ID through `terminate_group`, which binds the
        stop to the verified group members. Then remove the staging and the
        state.
      - A write attempt with a `finished` marker: remove the staging and the
        state. The writer or the reconciler that published the marker
        already removed the destination temporary.
      - A write attempt with no fence or a `revoked` fence, and no
        `finished` marker: first run `reconcile`. It writes a `revoked`
        fence when none exists, removes the payload, and removes a
        destination temporary that a killed writer left
        (`.sandbox-boat-write-<ID>` beside the destination,
        `crates/sandbox-boat/src/trusted_runtime/layout.rs:14`). It renames
        nothing over the destination. Only the bundle names the destination,
        and `docs/sandbox-file-safety.md:13-16` requires that cleanup. Remove
        the staging and the state only after exit 0 or 51. After exit 52,
        keep the attempt for the next reclaim.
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
      for example after a stop and resume that kept a writer process. The
      marker rule of `docs/sandbox-file-safety.md:25-30` keeps the fence of
      an uncertain writer.
    - The terminal loader holds that lock, as in C.
    - It covers terminal launches, collected helpers, terminal input, process
      starts, and file reads. It still covers file reads outside image
      preparation. It can also let the image staging step accept an expired
      lease.
    - It also covers the staging of a completed read, write, or
      reconciliation that has no marker, because the save of the marker and
      the bounded `clean` both failed. The lease expires, and bootstrap
      removes that staging under the reclaim rule above. The one exception is
      a reconciliation that kept a `commit:` fence: without its marker, the
      rule cannot tell it from a pending handoff, so that attempt stays.
    - Cost: a new trusted deletion path in shared code. It reaches process
      and file attempts. Each lease must outlast every live use, including a
      detached supervisor that keeps its bundle until it publishes its record.
  - **E.** Accept the leftover. Record the limit in a code comment at
    `runtime/configured/terminals.rs:108` and in the docs. The leftover stays,
    and a later image can capture it. Effort: Small.
  - With C or D, add the missing `abandon_on_drop` guard to `files/read.rs`
    too, as `transcript.rs:32` does.
  - When the fix lands, update `docs/boat-runtime.md:169-174` and
    `crates/sandbox-boat/README.md:227`.
  - The options keep the letters of their source item, so they are not in
    effort order.
- **Left out:**
  - A typed refusal with an immediate cleanup: it fails the goal. Boat
    refuses the cleanup helper on a stopped sandbox, as it refuses the start.
  - Memory-backed staging: it fails the goal, because a resume on the same
    machine keeps memory, and Boat uploads land under `/home/user` on disk.
  - A resident sweeper in the sandbox: D is better on every point. The
    sweeper needs the same lease logic plus a resident process, and a stop
    pauses it too.
  - A release gate in the terminal supervisor, like the gate of the process
    path: it fails the goal. Boat refuses the cancel and clean helpers on a
    stopped sandbox too.
  - A start without staging: the caller's cwd must travel in a private
    manifest, not in the provider shell command (`docs/boat-runtime.md:24-26`).
- **Wider fix:** D. One lease in the shared bootstrap reclaims every
  unowned attempt, whatever operation left it.
- **Previous examples:** The image scrub's completed-staging removal
  (`image_staging.py:72-94`) is the only reclaim path today. It needs a
  `finished` marker. Process supervisors publish it. Since 1 December 2026,
  the completion step of `dispatch()` also publishes it for each read, for a
  write that exits 0, and for a reconciliation that exits 0 or 51
  (`files.py:124-152`).
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: the Agent37 copy
    of the bootstrap and abandon helpers gets option D only through that
    swap. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    attempt lifecycle in `attempt.rs` and `process/cleanup.rs`. Its option B
    changes the `release` command. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same code. Its option C replaces the transcript export whose drop
    guard this item copies to `files/read.rs`.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: its option
    D replaces `python` (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:132-141`),
    which starts the bootstrap and abandon helpers that options C and D here
    change. If both land, test the new helper work through the new builder.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same loader,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py`. Its
    option B adds a module to the source lists at `loader.py:121-133`. The
    changes do not conflict.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    code. That item gives the trusted helpers one descriptor-based directory
    API for creation, opening, and removal, including bootstrap and
    `clean_attempt` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py`.
    Option D here adds a trusted deletion path for expired attempts to
    bootstrap. Build that deletion on the API of that item if it lands
    first. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same
    function, `Attempt::cleanup`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`). That
    item gives reconciliation a longer limit, and it keeps the 2 seconds of
    `clean`. The record-failure leftover here occurs when that bounded
    `clean` fails. Neither item waits for the other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    a weaker link, the same file, `bootstrap.py`. Its option A adds a Python
    version check at the start of bootstrap, and option D here adds the
    removal of expired attempts to bootstrap. The changes do not conflict,
    and neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same staging code. Its option D keeps each staging until the adapter
    releases it or a lease expires. Option D here plans that lease, so build
    both on one lease. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    the same staging code. Its option C gives each read a lease through its
    download. Build it on the lease of option D here. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same lease for InstaBox, as its option C, with the same reclaim rule,
    the stop of a matching process child included. Build one lease in the
    shared helpers for both adapters. Its option C also takes the attempt
    lock in the shared loader before it reads a launch bundle, as options C
    and D here do, so build that lock once too. Neither item waits for the
    other.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: the same file
    family and the same leftover. A cancelled write skips its cleanup and its
    reconciliation. Its fix is a task that owns the write, and the lease of D
    later reclaims what that task cannot clean. Its option D, one owner for
    every Boat route, would give the file read that owner instead of the
    `abandon_on_drop` guard that this item adds. Neither item waits for the
    other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: the same leftover.
    There a failed `reconcile-resolved` after a definitive writer rejection
    skips `clean`, and the fence stays `revoked`. The lease of D reclaims
    that staging later. Neither item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: the same
    transport cause. Option A here adds typed start refusals to the runtime
    transport, and that item needs the same typed refusal for a refused
    writer. Build one typed refusal for both. Neither item waits for the
    other.
  - `plans/follow-ups/boat-release-wait-hides-late-pid.md`: the same
    leftover. Its no-PID drop path sends no `clean`, so a process bundle with
    argv, cwd, and environment stays. The lease of option D here would
    reclaim it. Neither item waits for the other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: a weaker
    link, the same reconciler. The Background here says that
    `reconcile-resolved` exits 51 in
    `image_staging_keeps_a_write_with_a_late_sync_failure_until_reconciled`.
    Option D of that item changes that exit to 0, so the fix of that item
    also updates that sentence. Neither item waits for the other.
  - `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`:
    a weaker link, the same transport function, `runtime_response`
    (`crates/sandbox-boat/src/transport/runtime.rs:66-71`). Option A here
    adds typed start refusals to its status mapping, and that item changes
    the client of the runtime requests. The changes do not conflict.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: the same
    stop of an orphaned process attempt. The reclaim of option D here stops
    a matching child through `terminate_group`, and option A there gives
    that stop a process scope, so it also reaches processes that left the
    group. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    transport cause. Option A here adds typed start refusals to the Boat
    runtime transport, and the refusal of `release` in option A there needs
    the same typed refusal. Build one typed refusal for that item, this
    item, and `boat-refused-writer-reports-unconfirmed.md`. Neither item
    waits for the other.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: the
    Agent37 process reader. Its option B moves the delegation path that the
    Agent37 facts here cite (`reader.rs:97-115`) into a cleanup worker.
    Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-slot-limits-reset.md`: the same Agent37
    code, the attempt cleanup (`attempt.rs:208-259`) and the delegated hold
    (`reader.rs:97-115`). That item keeps the supervisor slot of these
    paths. Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: its option
    B lets the Agent37 terminal launch remove a launch bundle that no send
    delivered, one of the Agent37 cases here. Neither item waits for the
    other.
- **Recommendation:** D. It covers every attempt kind that a stop can
  strand, not only detached starts.
- **Action:** fix after merge, apply D, because the case is rare and the
  lease reaches shared bootstrap, process, and file code outside the
  terminal work.
