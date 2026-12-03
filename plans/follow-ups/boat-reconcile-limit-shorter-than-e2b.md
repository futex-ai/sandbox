# Boat reconcile limit is shorter than E2B's

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, a problem outside the
  scope that the finding check of review round 1 finding 2 found.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`,
  `crates/sandbox-boat/src/files/write.rs:99-118`,
  `crates/sandbox-e2b/src/process/regular_file_cleanup.rs:14`.
- **Reason:** The 2-second limit is older than the reviewed diff, and a
  timeout needs both a writer that gives no clear result and a large file.

- **Terms:**
  - **Shared reconciler:** the trusted Python script `REGULAR_FILE_CLEANUP`
    of `sandbox-runtime-assets`
    (`crates/sandbox-runtime-assets/src/regular_file_cleanup.py`). It proves
    whether an uncertain write committed, or it revokes the writer. Both
    adapters run it as root.
  - **Attempt:** one trusted runtime operation of Boat, with its own staging
    and helper calls (`crates/sandbox-boat/src/trusted_runtime/attempt.rs`).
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
  - A file can hold up to `FILE_TRANSFER_MAX_BYTES`, 256 MiB
    (`crates/sandbox-interface/src/constants.rs:26`).
  - `docs/sandbox-file-safety.md:23-25` says: "If no outcome can be proven,
    the backend returns `FileWriteUnconfirmed`; the caller must not retry on
    that sandbox until it is reconciled or destroyed."
    `docs/boat-runtime.md:48-49` says that uncertain writes "return
    `FileWriteUnconfirmed` unless exact commit or revocation is proven."
  - Nobody measured the reconcile time of a large file on Boat.
- **Problem:** Boat stops the shared reconciler after 2 seconds, and E2B
  allows 30. A reconciliation that hashes a large file twice can take longer
  than 2 seconds. Boat then returns `FileWriteUnconfirmed` for a write that
  the reconciler could prove.
- **Impact if no action:** After a write that did commit, the caller must
  stop using the sandbox until it is reconciled or destroyed. The case is
  rare, because it needs a writer that gives no clear result and a large
  file.
- **Root question:** How long does Boat let the shared reconciler run, so
  that it can prove the outcome of the largest allowed write?
- **Options:**
  - **A.** Give reconciliation its own limit in Boat, equal to the 30 seconds
    of E2B. `clean` keeps its 2 seconds. Effort: Small.
    - Cost: a write with an uncertain writer can return up to 28 seconds
      later than today.
  - **B.** Define one reconcile limit in `sandbox-runtime-assets`, beside the
    reconciler, and let both adapters use it. Size it for two hashes of
    `FILE_TRANSFER_MAX_BYTES`. `clean` keeps its 2 seconds. Effort: Small.
    - B gives no value yet. Each hash is SHA-256 over reads of 64 KiB
      (`regular_file_cleanup.py:124-129`, `:157-162`), and nobody measured
      that hash rate. So B needs a measurement first: the time of two such
      hashes of a 256 MiB file in a Boat sandbox, plus a margin.
    - If the measured time fits in 30 seconds, the shared limit stays at
      30 seconds, and E2B keeps its present limit. If it does not fit, E2B
      gets the longer limit too.
    - E2B already depends on that crate
      (`crates/sandbox-e2b/Cargo.toml:12`).
    - Cost: the same delay as A, and one more public item in the shared
      crate.
  - **C.** Take the reconcile limit from the remaining budget of the attempt,
    as `Attempt::run` does (`attempt.rs:131-146`). Effort: Small.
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
    files, and its 2 seconds bound the cleanup of every attempt.
- **Wider fix:** B. One limit for both adapters keeps the two copies of the
  same bound in step.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same
    function, `Attempt::cleanup` (`attempt.rs:148-157`). That item records
    the staging that stays when the bounded `clean` fails. Each option here
    changes only the limit of reconciliation, so `clean` keeps its
    2 seconds. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    function. Its option D must keep `terminate` and `wait_finished` inside
    the 2-second cleanup call. Each option here keeps that limit for every
    action except reconciliation. Neither item waits for the other.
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
- **Recommendation:** B. It gives the largest allowed write enough time on
  both adapters, and one value keeps them in step.
- **Action:** fix after merge, apply B, because the limit is older Boat code
  outside the reviewed diff, and B changes no protocol rule.
