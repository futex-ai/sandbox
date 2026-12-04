# Terminal reads resolve identity and transcript separately

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #22, review finding 11 of round
  3 and its finding check of 2026-11-29. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-boat/src/backend/terminal_output.rs:60`,
  `crates/sandbox-boat/src/backend/terminal_output.rs:99`,
  `crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:13`,
  `crates/sandbox-boat/src/backend/terminal_record.rs:76`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:42`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:79`.
- **Reason:** The false result needs a rare interleaving with restored
  cleanup, and the private helper protocol keeps the fix as cheap later.

- **Terms:**
  - **Storage lock:** the `flock` on the parent directory of
    `/var/lib/sandbox-boat/terminals` that `terminal_storage` takes
    (`terminal_storage.py:42-80`). Reads take it shared. The supervisor start
    and restored cleanup take it exclusive. A helper waits at most 2 seconds
    for it.
  - **Identity helper:** the trusted action `terminal-identity`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:165-172`).
    It resolves the identity record to `ready`, `exited`, or `failed`.
  - **Restored cleanup:** the trusted action `terminal-restore-cleanup`
    (`terminal_cleanup.py:77-105`). It removes all terminal state after a
    restore.
  - **Helper call:** one trusted attempt. It costs four Boat requests: a
    bootstrap, an upload, a run, and a cleanup.
- **Background:**
  - Each poll of a Boat output read runs two helper calls
    (`terminal_output.rs:59-113`). First, the identity helper resolves the
    record under the shared storage lock. The lock ends when that helper
    exits. Then a separate `read` attempt exports the transcript through the
    generic file export, without the storage lock (`transcript.rs:13-39`).
  - When the export finds no transcript and the record is `Ready`, the read
    polls again. Any other state returns `NotFound(Terminal)`. At the end of
    the wait, it returns empty bytes with the state `Ready` and `total_size`
    equal to the caller's offset (`terminal_output.rs:91-108`).
  - This copies the E2B rule that a missing transcript means "no output
    yet". On Boat, that rule has no valid case. The supervisor creates the
    transcript before it publishes the record
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:155-177`).
    Only restored cleanup removes it. Boat has no terminals without a record
    (`docs/boat-runtime.md:163-164`).
  - The interface defines `total_size` as "Provider-log size observed by the
    same read" (`crates/sandbox-interface/src/backend_terminal.rs:63`). The
    contract says that inspection and output reads share the same
    record-aware identity resolution
    (`docs/sandbox-terminal-screen-contract.md:62-63`).
  - Restored cleanup holds the exclusive storage lock through all its steps
    (`terminal_cleanup.py:79-105`). It stops the supervisors, removes the
    storage, unmounts the drive, stops the drive helpers, and removes the
    drive directory. The drive-helper stop alone can poll for about 4
    seconds.
  - A helper that cannot take the storage lock within 2 seconds raises
    `TimeoutError` (`terminal_storage.py:42-52`).
  - `terminal_dispatch` maps `FileNotFoundError` to exit 44. It maps every
    other `OSError` except `ELOOP` and `ENOTDIR` to exit 49, and the lock
    `TimeoutError` is one of them (`terminal_control.py:205-208`).
  - The loader also maps every other exception, such as the `ValueError` of
    an invalid record, to exit 49
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:125-130`).
  - The Rust identity read maps exits 46 and 49 to the internal error "Boat
    terminal identity record is invalid or conflicts"
    (`terminal_record.rs:76`, `:81-83`). Input maps them to "Boat terminal
    input was refused" (`crates/sandbox-boat/src/runtime/configured/terminals.rs:164-166`).
    Close maps every exit except 0 and 44 to "Boat terminal close could not
    confirm the selector" (`crates/sandbox-boat/src/backend/terminal_operations.rs:81-92`).
- **Problem:**
  - Restored cleanup can remove the storage between the two helper calls of
    one poll. A zero-wait read then returns `Ok` with the state `Ready` and
    `total_size` equal to the caller's offset. The adapter never observed
    that size.
  - A read, inspection, input, or close can wait more than 2 seconds for the
    lock of restored cleanup. It then reports an invalid record or an
    internal error, not an unavailable backend.
- **Impact if no action:** A caller can get one false `Ready` result with an
  unobserved `total_size`, until the next call fails with
  `NotFound(Terminal)`. A lock timeout looks like a corrupt record, so a
  caller can treat a busy sandbox as broken.
- **Root question:** How does each Boat terminal call report only what it
  observed in one storage state, and a lock timeout as an unavailable
  backend?
- **Options:**
  - **A.** Return a typed absence error when the transcript is missing. It
    is correct today, because every Boat record has a transcript. Effort:
    Small.
    - Cost: each poll keeps two helper calls and reads two storage states.
      A later change that lets a transcript go missing brings the gap back.
  - **B.** Check the identity again after the export. It adds a helper call
    to each poll and still reads two storage states. Effort: Medium.
  - **C.** Resolve the identity and open the transcript descriptor under one
    storage lock, in one combined helper. Export from that descriptor within
    the read deadline. Effort: Medium.
    - Keep the `ReadResult` format
      (`crates/sandbox-runtime-assets/src/trusted_runtime/staged.rs:28-113`)
      and the chunk staging. Export through a shared exporter in `files.py`,
      so that the shared verified chunk reader `read_verified_chunks`
      (`crates/sandbox-boat/src/trusted_runtime/staged.rs:19-40`) still checks
      the result.
    - If option F of
      `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
      lands first, the combined helper streams its bytes in the same way.
      Then the chunk staging and `read_verified_chunks` go.
    - Do not publish the root-owned `finished` marker before the adapter has
      downloaded the chunks of the combined helper. The image staging step
      removes an attempt that has a valid marker and no write fence
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:72-94`),
      so a scrub could then remove the chunks before the download. Follow the
      fix of `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`,
      which covers the same race for the `read` action today. The chunks must
      still leave staging after the read. A failure to save the marker must
      not change the exit status of the action, as in `dispatch()`.
      - Today `dispatch()` writes the marker in one best-effort completion
        step
        (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:120-148`).
        A read is marked whenever its action ends, also on an error, so the
        marker exists before the adapter downloads the chunks (`:125-127`,
        `:145-148`). A write is marked only when the shared writer exits 0,
        and a reconciliation only when the reconciler exits 0 or 51
        (`:130-136`). A failure to save the marker (`OSError` or
        `ValueError`) does not change the exit status. The test
        `completion_record_failures_preserve_committed_and_missing_file_results`
        (`crates/sandbox-runtime-assets/tests/trusted_runtime/file_tests.rs:33-63`)
        covers it.
      - The transcript export runs the same `read` action
        (`transcript.rs:47`), so it has the same race today.
      - The tests
        `image_staging_cleanup_removes_completed_file_reads_without_clean`
        and `image_staging_cleanup_removes_completed_file_write_without_clean`
        (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:119-143`,
        `:145-161`) cover the removal of completed reads and writes.
    - Reuse the identity functions of `terminal_identity.py` and
      `terminal_record::decode`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/terminal_record.rs:67-106`),
      so that reads and inspection keep one identity resolution, as the
      contract requires
      (`docs/sandbox-terminal-screen-contract.md:62-63`). Reads then keep the
      capture outcome.
    - C halves the helper calls of each poll.
    - Update the expected call counts of the paused-clock tests in
      `crates/sandbox-boat/src/backend/_tests_/terminal_output_tests.rs`.
      Today a zero-wait read there makes one access, six helper commands, two
      uploads, and one read.
  - In each option, give the storage-lock timeout its own exit code. Map it
    to `BackendUnavailable` in the identity read, in input, and in close.
    Keep exits 46 and 49 for real record faults. This part has one clear
    fix, so it is not a separate choice: a lock timeout proves no record
    fault.
    - Catch only the lock timeout. The supervisor wait of close also raises
      a plain `TimeoutError` (`terminal_storage.py:51`,
      `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:184`).
  - Each option needs its regression test. In the fake server, keep the
    record and remove only the transcript from `runtime.files`. A zero-wait
    read must then not return `Ready`. Today it returns `Ok`, `Ready`, and
    `total_size` equal to the offset.
  - C also needs a real-UID test that shows that the combined action opens
    the transcript while it holds the shared storage lock. A lock-timeout
    test expects `BackendUnavailable`.
- **Left out:**
  - A contract rule that restored cleanup must end before any terminal
    call: it adds a protocol requirement. The adapter could also still
    return a size that it did not observe.
  - Reading the transcript first and the identity second: it fails the goal.
    A terminal that writes and exits between the two calls reads as `Exited`
    with a stale size. The caller then stops before the final bytes.
  - A change to restored cleanup: the contract requires it to remove all
    retained terminal identity state
    (`docs/sandbox-terminal-screen-contract.md:60-61`).
  - An optional `total_size` in the shared output type: it fixes only the
    size, keeps the false `Ready`, and changes the interface of both
    adapters.
  - A locked export that checks the record but keeps the separate identity
    helper: C is better on every point. It needs the same helper work and
    one helper call for each poll instead of two.
- **Wider fix:** C. One lock and one open descriptor for each read make it
  impossible to mix two storage states.
- **Previous examples:** The Boat read copies the order of the E2B read.
  The E2B read has the same split between the record read and the transcript
  read (`crates/sandbox-e2b/src/backend/terminal_output.rs:72-124`). It calls
  `empty_output` at `:123`, and that function sets `total_size` to the offset
  (`:163-172`). `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md`
  holds the E2B case. This item covers only Boat.
- **Related:**
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same code.
    Restored cleanup runs its drive steps while it holds the exclusive
    storage lock, so a concurrent read can wait past 2 seconds. That item
    changes those drive steps. Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same code.
    That item copies the drop guard of the transcript export
    (`transcript.rs:32`), and option C here replaces that export. Keep the
    guard in the combined helper.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: the
    lock timeout becomes one more cause of `BackendUnavailable`. That item
    rewrites the doc comment that lists the causes, so name this cause too.
  - `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md`: the
    same problem in the E2B read. The fixes are separate, because E2B has no
    storage lock. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: the
    fake-server regression test of this item runs in that harness. Under its
    option C, the test runs on virtual time.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the
    same code. Its option D removes the pending-link check from
    `terminal_capture_complete` in `terminal_identity.py`. The combined
    helper of option C here must reuse that function as that item changes
    it, so that reads keep the capture outcome. Neither item waits for the
    other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same close
    path and the same exception. Here a storage-lock timeout gets its own
    exit code and maps to `BackendUnavailable` in close. There a
    supervisor-wait timeout goes through exit 49 to an internal error.
    - Both waits raise a plain `TimeoutError`, so the new code here must
      catch only the lock timeout. Otherwise the supervisor-wait timeout
      becomes `BackendUnavailable` too.
    - Option A there also releases the storage lock before the close waits.
      Neither item waits for the other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    walk, `terminal_path_parent`. That item gives the trusted helpers one
    directory API. If it lands first, the combined helper of option C here
    opens terminal storage through that API, with the root rule of terminal
    storage. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    the same export. The combined helper of option C here must follow its
    fix, so that a scrub cannot remove the chunks before the download. If
    its option F lands first, the combined helper streams its bytes, and the
    chunk staging and `read_verified_chunks` go. Neither item waits for the
    other.
- **Recommendation:** C. One shared lock covers the record, the selector,
  and the transcript open, so no interleaving can mix two storage states. It
  also halves the helper calls of each poll.
- **Action:** fix after merge, apply C, because the false result lasts one
  read and the case is rare. The private helper protocol keeps the fix as
  cheap after the merge.
