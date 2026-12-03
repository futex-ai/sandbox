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
- **Location:** `crates/sandbox-boat/src/runtime/configured/terminals.rs:109`,
  `crates/sandbox-boat/src/runtime/configured/terminals.rs:140`,
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:200`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/bootstrap.py:59`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/abandon.py:49`,
  `crates/sandbox-boat/src/process/launch.rs:64`,
  `crates/sandbox-boat/src/process/cleanup.rs:12`,
  `crates/sandbox-boat/src/files/read.rs:47`, `docs/boat-runtime.md:169-174`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:76-91`,
  `crates/sandbox-agent37/src/runtime/attempt.rs:208-259`,
  `crates/sandbox-agent37/src/process/reader.rs:97-115`.
- **Reason:** The case is rare, and the fix adds a trusted deletion path to
  the shared bootstrap, outside the terminal work.

- **Terms:**
  - **Attempt:** one trusted runtime operation with a random 32-character
    hex ID. Its controller staging is `/home/user/.sandbox-boat/<ID>/`, and
    its root state is `/var/lib/sandbox-boat/<ID>/` (`attempt.rs:23-24`,
    `:104-106`). Bootstrap creates both as private `0700` directories
    (`bootstrap.py:79`, `:147`), and the loader checks their owners and modes
    (`crates/sandbox-boat/src/trusted_runtime/helpers/loader.py:55-58`).
  - **Bundle:** the staged `bundle.json` of an attempt, with the helper
    sources and the manifest. A process manifest holds the caller's argv,
    cwd, and environment.
  - **Abandon helper:** `abandon.py`. It removes the two directories of one
    attempt under the attempt lock. `AbandonAttempt` runs it when a cleanup
    guard drops (`attempt.rs:200-220`).
  - **Write fence:** the root record `/var/lib/sandbox-boat/fences/<ID>`
    that an uncertain file write keeps, so that its attempt is not removed
    while the write could still commit
    (`crates/sandbox-boat/src/trusted_runtime/helpers/files.py:79`).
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
    (`runtime/configured/terminals.rs:108-109`).
  - A refused or lost start returns `BackendUnavailable` and removes
    nothing (`terminals.rs:127`). Recovery then opens a different attempt.
    Only a start that Boat rejects as invalid, not found, or unauthorized
    runs `clean` (`terminals.rs:118-126`).
  - Terminal input uploads the bytes and then runs the input helper
    (`terminals.rs:137-158`). If the sandbox stops after the upload, Boat
    refuses the input helper, the `clean` helper, and the abandon helper that
    runs when the guard drops.
  - A process start and a stream stop run the `terminate` and `clean`
    helpers (`process/launch.rs:64-72`, `:75-89`, `process/cleanup.rs:12-55`).
    After a refused start, or a stop during a stream, these helpers fail in
    the same way.
  - A file read sets no `abandon_on_drop` guard after `Attempt::prepare`,
    and it ignores the result of its `clean` call (`files/read.rs:47-61`). If
    a caller drops the read, or `clean` fails, the staged chunks stay. The
    transcript read sets the guard
    (`crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:38`).
  - Bootstrap already takes an attempt lock in `attempt_allocation`
    (`bootstrap.py:59-70`), and the abandon helper takes the same lock
    (`abandon.py:71`). The process path revokes a waiting supervisor with a
    `cancel` marker (`crates/sandbox-boat/src/trusted_runtime/helpers/process.py:9`).
  - The image scrub removes only staging with a trusted `finished` marker,
    and it skips fenced attempts
    (`crates/sandbox-boat/src/trusted_runtime/helpers/image_staging.py:72-94`).
    None of the cases above writes that marker.
  - `docs/boat-runtime.md:169-174` states the result for input today: "The
    input helper removes the input bytes after delivery and after a failure
    that it detects. When the helper never runs, for example because the
    sandbox stops after the upload, the bytes stay in private controller
    staging. Today only sandbox deletion removes them. The image scrub
    removes only completed staging, so a saved snapshot of that sandbox can
    contain those bytes." An orchestrator call of 2026-11-29 narrowed that
    text until this fix.
  - `crates/sandbox-boat/README.md:213` says: "Normal completion and
    confirmed cleanup remove transient attempt staging." No protocol doc
    requires the removal of the staging of a terminal launch that never ran.
  - The finding check of 2026-11-29 graded the finding Low. The launch
    leftover is about 90 KB of helper sources and the manifest, which the
    workload cannot read. The same check then found the input bytes and the
    process bundles. They hold caller data, so this item grades Medium.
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
  disarms its cleanup guard before the start (`terminals.rs:109`), and a
  refused or lost start returns through the catch-all arm with no cleanup
  (`terminals.rs:127`). This covers four cases:
  - the bundle of a terminal launch that never ran
  - the caller's terminal input bytes
  - a process bundle with argv, cwd, and environment
  - the chunks of a dropped file read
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
        (`crates/sandbox-boat/src/runtime/configured/terminals.rs:32`).
      - A trusted helper call has at most 300 seconds
        (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:149`).
    - Bootstrap runs for every later attempt. Under the attempt lock, it
      removes expired attempts that hold no write fence. The terminal loader
      holds that lock, as in C.
    - It covers terminal launches, collected helpers, terminal input, process
      starts, and file reads.
    - Cost: a new trusted deletion path in shared code. It reaches process
      and file attempts. Each lease must outlast every live use, including a
      detached supervisor that keeps its bundle until it publishes its record.
  - **E.** Accept the leftover. Record the limit in a code comment at
    `runtime/configured/terminals.rs:109` and in the docs. The leftover stays,
    and a later image can capture it. Effort: Small.
  - With C or D, add the missing `abandon_on_drop` guard to `files/read.rs`
    too, as `transcript.rs:38` does.
  - When the fix lands, update `docs/boat-runtime.md:169-174` and
    `crates/sandbox-boat/README.md:213`.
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
  `finished` marker, which only process supervisors publish.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: the Agent37 copy
    of the bootstrap and abandon helpers gets option D only through that
    swap. Neither item waits for the other.
  - `plans/follow-ups/boat-file-staging-lacks-completion-record.md`: the
    same code and an overlap. Both cover the chunks of a file read whose
    `clean` fails (`files/read.rs:47-61`, `image_staging.py:72-94`). That
    item adds one completion record, so that the image scrub removes
    completed staging at once. Do both in one branch, or let the staging
    step also accept an expired lease.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    attempt lifecycle in `attempt.rs` and `process/cleanup.rs`. Its option B
    changes the `release` command. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same code. Its option C replaces the transcript export whose drop
    guard this item copies to `files/read.rs`.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: its option
    D replaces `python` (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:187-196`),
    which starts the bootstrap and abandon helpers that options C and D here
    change. If both land, test the new helper work through the new builder.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same loader,
    `crates/sandbox-boat/src/trusted_runtime/helpers/loader.py`. Its option B
    adds a module to the source lists at `loader.py:82-89`. The changes do
    not conflict.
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
