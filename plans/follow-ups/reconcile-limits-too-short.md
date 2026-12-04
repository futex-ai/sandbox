# Boat and InstaBox reconcile limits are too short

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, a problem outside the
  scope that the finding check of review round 1 finding 2 found. Updated
  2026-12-03, from branch `calummoore/instabox-runtime-base-ip5a`, review
  round 1: the new problems of the checks of findings 4, 6, 7, and 51 found
  the same limit in InstaBox. That branch deferred its InstaBox copy to this
  item, so the kind changed from Outside the scope to Fix after merge.
  Updated 2026-12-05, from branch `calummoore/instabox-terminal-budgets-8jhk`,
  review round 1, finding 3: a design call of that day raised the InstaBox
  limit from 2 to 5 seconds. Boat keeps 2 seconds.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`,
  `crates/sandbox-boat/src/files/write.rs:99-118`,
  `crates/sandbox-e2b/src/process/regular_file_cleanup.rs:14`,
  `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:37`
  (`CLEANUP_TIMEOUT`), `:220-224` (`Attempt::cleanup`), and `:246-252`
  (`bounded_cleanup`), and `crates/sandbox-instabox/src/files/write.rs:144-148`
  and `:154-166` (its `reconcile-resolved` and `reconcile` calls).
- **Reason:** A timeout needs both a writer that gives no clear result and a
  large file, and the fix reaches the Boat limit, which commit `9658361` of
  5 November 2026 added, long before both reviewed diffs.

- **Terms:**
  - **Shared reconciler:** the trusted Python script `REGULAR_FILE_CLEANUP`
    of `sandbox-runtime-assets`
    (`crates/sandbox-runtime-assets/src/regular_file_cleanup.py`). It proves
    whether an uncertain write committed, or it revokes the writer. E2B,
    Boat, and InstaBox run it as root.
  - **Attempt:** one trusted runtime operation of Boat or InstaBox, with its
    own staging and helper calls
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs`,
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`).
  - **`FileWriteUnconfirmed`:** the shared error for a write whose outcome
    cannot be proven (`crates/sandbox-interface/src/error.rs:209`).
- **Background:**
  - A Boat write uploads the bytes
    (`crates/sandbox-boat/src/files/write.rs:52-67`), runs `assemble`, and
    runs the shared writer (`:68-84`). When the writer
    gives no clear result, the write runs `reconcile`. After a pre-commit
    rejection, it runs `reconcile-resolved` (`:85-104`).
  - The write runs the reconciler through `Attempt::cleanup`
    (`write.rs:104`). That function gives each helper 2 seconds, as the
    provider timeout and as a local timeout. When the time ends, it returns
    `Error::Unavailable` (`attempt.rs:148-157`). The upload and `assemble`
    failure paths use the same limit for `reconcile-resolved`
    (`write.rs:63`, `:73`).
  - After a reconcile timeout without a pre-commit code, the write returns
    `Error::FileWriteUnconfirmed` (`write.rs:115-118`).
  - InstaBox copied the same 2-second limit. Commit `6ce8785` of 3 December
    2026 added `CLEANUP_TIMEOUT` to
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`, and commit
    `bcd85fc` of the same day uses it for file writes. A design call of
    5 December 2026 on branch `calummoore/instabox-terminal-budgets-8jhk`
    raised it to 5 seconds, to fit the measured exec latency. Boat keeps
    2 seconds. The InstaBox write uses the limit in this way:
    - `crates/sandbox-instabox/src/files/write.rs` runs `reconcile` and
      `reconcile-resolved` through `Attempt::cleanup`.
    - `Attempt::cleanup` runs each cleanup action through `bounded_cleanup`.
      That function uses `CLEANUP_TIMEOUT` as the exec timeout that InstaBox
      gets and as a local timeout. A local timeout gives
      `Error::DeliveryAmbiguous`.
    - After a failed `reconcile` without a pre-commit code, the InstaBox
      write returns `Error::FileWriteUnconfirmed`.
  - InstaBox also spends part of those 5 seconds before the reconciler
    starts: the HTTPS hop through the InstaBox API to the machine, the
    controller's login shell, which `bash -lc` runs before every exec, and
    the start of `sudo` and Python. The local timeout ends the call at the
    same time as the exec timeout, and `docs/instabox-runtime.md:119-120`
    says that InstaBox kills a command when its stream closes.
  - In the live run of 4 December 2026, each InstaBox exec took 1.84 to
    5.44 seconds, and each cleanup exec took 1.86 to 2.00 seconds. One
    cleanup was cut at the 2-second limit of that day.
  - E2B runs the same reconciler with a limit of 30 seconds
    (`CLEANUP_TIMEOUT`,
    `crates/sandbox-e2b/src/process/regular_file_cleanup.rs:14`).
  - The reconciler reads the same bytes twice before it reports a commit:
    - After a revocation, `target_matches` hashes the target
      (`crates/sandbox-runtime-assets/src/regular_file_cleanup.py:114-132`,
      called at `:253`). Then `finish_target` hashes it again
      (`:147-173`, called at `:255-263`).
    - After a commit record, `target_matches` hashes the temporary file
      (`:271-276`), and `finish_target` hashes the target (`:294`).
  - `finish_target` hashes the open descriptor, and then it changes the
    owner and the mode of that descriptor and syncs it (`:157-170`). So its
    hash proves the bytes of the exact file that it hands over.
  - `target_matches` compares the size before it hashes (`:114-122`). So a
    revocation for a target of another size is quick. The slow case is a
    target or a temporary file of the expected size.
  - A Boat reconcile reply sends no bytes until the helper ends. Boat runtime
    requests keep the 30-second read timer of the Boat control client
    (`crates/sandbox-boat/src/transport/settings.rs:24`, applied at
    `crates/sandbox-boat/src/transport/http.rs:63`). So that timer cuts any
    Boat reconcile limit above 30 seconds.
    `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`
    records that timer.
  - Review round 2 of branch `calummoore/instabox-runtime-base-ip5a` gives
    InstaBox runtime requests their own client without a read timer
    (`crates/sandbox-instabox/src/transport/http.rs:91`). Its body reader
    still stops a reply after 35 seconds without a body chunk (`BODY_STALL`,
    `crates/sandbox-instabox/src/transport/runtime_response.rs:17` and
    `:73`). A non-streaming exec asks InstaBox for keepalive bytes while it
    waits (the header `X-Instabox-Exec-Keepalive`,
    `crates/sandbox-instabox/src/transport/runtime.rs:185`, and
    `crates/sandbox-instabox/README.md:305-306`). So an InstaBox reconcile
    limit above 35 seconds depends on those keepalive bytes.
  - The fix got harder. InstaBox copied the limit on 3 December 2026, which
    raised option B from Small to Medium.
  - A file can hold up to `FILE_TRANSFER_MAX_BYTES`, 256 MiB
    (`crates/sandbox-interface/src/constants.rs:26`).
  - `docs/sandbox-file-safety.md:23-25` says: "If no outcome can be proven,
    the backend returns `FileWriteUnconfirmed`; the caller must not retry on
    that sandbox until it is reconciled or destroyed."
    `docs/boat-runtime.md:48-49` says that uncertain writes "return
    `FileWriteUnconfirmed` unless exact commit or revocation is proven."
  - Nobody measured the reconcile time of a large file on Boat or on
    InstaBox. The live run of 4 December 2026 measured only the InstaBox
    exec latency.
- **Problem:** Boat stops the shared reconciler after 2 seconds, InstaBox
  after 5 seconds, and E2B allows 30. A reconciliation that hashes a large
  file twice can take longer than the Boat or InstaBox limit, and InstaBox
  spends part of that time on the API hop and the login shell. Boat and
  InstaBox then return `FileWriteUnconfirmed` for a write that the
  reconciler could prove.
- **Impact if no action:** After a write that did commit, the caller must
  stop using the sandbox until it is reconciled or destroyed. The case is
  rare, because it needs a writer that gives no clear result and a large
  file.
- **Root question:** How long do Boat and InstaBox let the shared reconciler
  run, so that it can prove the outcome of the largest allowed write?
- **Options:**
  - **A.** Give reconciliation its own limit in Boat and in InstaBox, equal
    to the 30 seconds of E2B. `clean` keeps its present limit: 2 seconds on
    Boat and 5 seconds on InstaBox. Effort: Small.
    - Cost: a write with an uncertain writer can return up to 28 seconds
      later than today on Boat, and up to 25 seconds later on InstaBox. On
      Boat, 30 seconds equals the client read timer, so the timer can still
      cut a reconciliation that uses the whole limit.
  - **B.** Define one reconcile limit in `sandbox-runtime-assets`, beside the
    reconciler, and let the three adapters use it. Size it for two hashes of
    `FILE_TRANSFER_MAX_BYTES`. `clean` keeps its present limit, as in A.
    Effort: Medium.
    - B gives no value yet. Each hash is SHA-256 over reads of 64 KiB
      (`regular_file_cleanup.py:124-129`, `:157-162`), and nobody measured
      that hash rate. So B needs a measurement first: the time of two such
      hashes of a 256 MiB file in a Boat sandbox and in an InstaBox machine,
      plus a margin. The InstaBox measurement includes the API hop and the
      login shell.
    - If the measured time fits in 30 seconds, the shared limit stays at
      30 seconds, and E2B keeps its present limit. If it does not fit, E2B
      gets the longer limit too. A Boat limit above 30 seconds takes effect
      only after the Boat read timer stops cutting runtime requests.
    - All three adapters already depend on that crate
      (`crates/sandbox-e2b/Cargo.toml:12`,
      `crates/sandbox-boat/Cargo.toml:16`,
      `crates/sandbox-instabox/Cargo.toml:22`), so B adds no dependency.
    - The measurement needs a live Boat sandbox and a live InstaBox
      machine, so it needs the credentials `BOAT_API_KEY`
      (`crates/sandbox-boat/README.md:361-362`) and `INSTABOX_API_KEY`
      (`crates/sandbox-instabox/README.md:483-485`), and it can cost money.
      A live test for it needs the `live-boat` or `live-instabox` feature
      and `#[ignore]`, so that default tests and `cargo xtask check` never
      run it. A one-time manual run is enough to choose the value.
    - An InstaBox limit above 35 seconds also needs a test that a quiet
      reconciler keeps its reply alive through the keepalive bytes.
    - The two measurements and the change of three adapters make B Medium.
    - Cost: the same delay as A, and one more public item in the shared
      crate.
  - **C.** Take the reconcile limit from the remaining budget of the
    attempt, as the helper calls of Boat (`Attempt::run`,
    `attempt.rs:131-146`) and of InstaBox already do. Effort: Small.
    - Cost: a writer that used the whole budget leaves no time for the
      reconciler. The write then stays unconfirmed in the case that needs
      reconciliation most.
- **Left out:**
  - Hash the file once. The second hash in `finish_target` proves the bytes
    of the descriptor that it hands over and syncs, and E2B runs the same
    reconciler.
  - Run `reconcile` again after a timeout. Each run hashes the file again
    from the start, so a second run does not finish a long hash.
  - A longer limit for `clean` too. `clean` removes only the small staging
    files, and its limit bounds the cleanup of every attempt: 2 seconds on
    Boat and 5 seconds on InstaBox. A longer limit also delays each result
    that waits for its cleanup. The design call of 5 December 2026 sized
    the InstaBox limit for the measured exec latency, not for a hash.
- **Wider fix:** B. One limit for the three adapters keeps the copies of the
  same bound in step.
- **Previous examples:** InstaBox copied the Boat limit in commit `6ce8785`
  of 3 December 2026, and its file writes use it for reconciliation since
  commit `bcd85fc`.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same
    function, `Attempt::cleanup` (`attempt.rs:148-157`). That item records
    the staging that stays when the bounded `clean` fails. Each option here
    changes only the limit of reconciliation, so `clean` keeps its
    2 seconds. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    function. Its option D must keep `terminate` and `wait_finished` inside
    the cleanup call: 2 seconds on Boat and 5 seconds on InstaBox. Each
    option here keeps those limits for every action except reconciliation.
    Neither item waits for the other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same kind
    of cause, a fixed Boat helper wait that is shorter than the work it waits
    for. There the close helper waits a fixed 2.75 seconds for a supervisor
    that still syncs. Its option A takes the wait from the budget of the
    call, as option C here does. The fixes stay separate, and neither item
    waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same reconcile path (`write.rs:99-118`). Both items report a false
    `FileWriteUnconfirmed` for a write that committed. Its option C adds a
    second reconcile call on that path, which the limit of this item also
    bounds. Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same InstaBox function, `Attempt::cleanup`. The drop plan of its option
    E runs `reconcile` under the limit of this item. Neither item waits for
    the other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md`: the same
    `reconcile-resolved` call in the Boat write. A timeout there is one way
    that the resolved step fails, and Boat then skips `clean`. Neither item
    waits for the other.
  - `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`:
    the same kind of cause, a timer that is shorter than valid helper work.
    The Boat read timer of 30 seconds cuts a Boat reconcile limit above
    30 seconds, so that part of B waits for that item. A limit of up to
    30 seconds does not wait.
  - `plans/follow-ups/e2b-cancelled-write-skips-cleanup.md`: the same E2B
    limit, `CLEANUP_TIMEOUT`, bounds the reconciliation that its fix runs
    after a drop. Neither item waits for the other.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: the same Boat
    function. Its fix runs `reconcile` after a drop under the limit of this
    item. Neither item waits for the other.
  - `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: a weaker
    link, the same reconciler. Its fix removes the commit recovery of the
    resolved mode, which also removes its two hashes there. Neither item
    waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a weaker
    link, the same function, `Attempt::cleanup`. Its options A and B add a
    refused-writer arm to `crates/sandbox-boat/src/files/write.rs:77-118`
    that runs `reconcile-resolved` and `clean` under the 2-second limit of
    this item. The changes do not conflict.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: the
    same transport rule. `bounded_cleanup` uses `CLEANUP_TIMEOUT` as the
    provider timeout and as the local timeout, so a reply near that limit is
    lost. Option B of that item gives bounded helper requests separate
    execution and reply limits, which cleanup requests can also use. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: a weaker
    link, the same InstaBox limit, `CLEANUP_TIMEOUT` of `bounded_cleanup` in
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`. Its option A
    cleans up a temporary attempt after each port-ingress call under that
    limit. Each option here keeps the 5 seconds of InstaBox for `clean`, so
    the changes do not conflict.
  - `plans/follow-ups/instabox-quiet-stream-needs-provider-keepalive.md`: the
    same dependency for the other exec form. A quiet streamed exec lives past
    the 35-second stall limit only through provider pings, as an InstaBox
    reconcile limit above 35 seconds lives only through keepalive bytes here.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-process-result-waits-for-cleanup.md`: a weaker
    link, the same limit, `CLEANUP_TIMEOUT` of `bounded_cleanup`. The result
    of an InstaBox process call waits for up to two cleanup requests, each
    with the 5-second limit. The options here keep that limit for `clean`,
    so they add no delay. The design call of 5 December 2026 already raised
    that delay from up to 4 to up to 10 seconds. Neither item waits for the
    other.
  - `plans/follow-ups/boat-process-result-waits-for-cleanup.md`: the same
    function, `Attempt::cleanup` of Boat
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`), which
    both **Location** lines cite. The result of a Boat process call waits for
    its cleanup requests, each with this 2-second limit. The options here
    keep 2 seconds for `clean`, and option A there runs those requests after
    the result. Neither item waits for the other.
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: the
    InstaBox measurement that B here needs. Option A there prints the time
    of each request of a live run. No live test sends a reconcile exec
    today, so the measurement also needs a new live case. Neither item waits
    for the other.
- **Recommendation:** B. It gives the largest allowed write enough time on
  all three adapters, and one value keeps them in step.
- **Action:** fix after merge, apply B, because the case needs a writer with
  no clear result and a large file, B reaches Boat and E2B outside the
  InstaBox branch, and B changes no protocol rule.
