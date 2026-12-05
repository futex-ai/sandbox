# Boat terminal reads resolve identity and transcript separately

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #22, review finding 11 of round
  3 and its finding check of 2026-11-29. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`. On 2026-12-02 the branch
  `calummoore/agent37-sandbox-provider-jnf8` added the Agent37 facts.
  Updated 2026-12-04, from branch `calummoore/instabox-terminals-4o56`: this
  item took in the item
  `boat-terminal-read-cleanup-delays-export`, a problem outside the scope
  that the finding check of finding 2 of review round 1 of that branch
  found, because option C here fixes both. Its option A is now part of
  options A and B here, its option B is option D, its option C is option C,
  and its option D is option E. Updated again on 2026-12-04, from the same
  branch, after review round 2 of that branch. Option C now keeps the Boat
  mapping of a refused exec. The item now links the InstaBox items on the
  lock timeout and on a missing transcript. Updated a third time on
  2026-12-04, from the same branch. The storage-lock timeout part moved to
  `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`, which
  owns the shared fix for both adapters, by an orchestrator call of that day.
  Option C now names the Boat steps that skip `TerminalAccess::step_error`.
  Updated 2026-12-05, from branch `calummoore/instabox-terminal-budgets-8jhk`,
  review round 1, finding 3: the InstaBox read budget is the wait plus 20
  seconds since a design call of that day. Boat keeps its values.
- **Location:** `crates/sandbox-boat/src/backend/terminal_output.rs:48-68`,
  `crates/sandbox-boat/src/backend/terminal_output.rs:99`,
  `crates/sandbox-boat/src/backend/terminal_record.rs:45-57`,
  `crates/sandbox-boat/src/backend/terminal_record.rs:76`,
  `crates/sandbox-boat/src/runtime/configured/terminals.rs:75-87`,
  `crates/sandbox-boat/src/runtime/configured/terminals.rs:228-235`
  (`TerminalAccess::step_error`),
  `crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:13-39`,
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:131-146`,
  `crates/sandbox-boat/src/backend/_tests_/terminal_output_tests.rs`,
  `crates/sandbox-boat/tests/boat_control/terminal_state_tests.rs`
  (`terminal_provider_absence_during_identity_is_not_record_absence`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:180-204`
  (`terminal_identity`, the read form),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:79-102`,
  `crates/sandbox-agent37/src/backend/terminal_output.rs:92-178`,
  `crates/sandbox-agent37/src/runtime/helpers/terminal_action.py:15-66`.
- **Reason:** The fix changes the Boat read path outside the branches that
  found these problems, and the private helper protocol keeps it as cheap
  later.

- **Terms:**
  - **Storage lock:** the `flock` on the parent directory of
    `/var/lib/sandbox-boat/terminals` that `terminal_storage` takes
    (`terminal_storage.py:46-89`). Reads take it shared. The supervisor start
    and restored cleanup take it exclusive. A helper waits at most 2 seconds
    for it.
  - **Identity helper:** the shared trusted action `terminal-identity`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:180-204`).
    It resolves the identity record to `ready`, `exited`, or `failed`, and it
    prints the record with that state.
  - **Read form:** the optional argument `<offset>:<max_bytes>:<budget_ms>`
    of `terminal-identity`, which also exports a transcript range in the
    same helper run.
  - **Restored cleanup:** the trusted action `terminal-restore-cleanup`
    (`terminal_cleanup.py:77-105`). It removes all terminal state after a
    restore.
  - **Helper call:** one trusted attempt. It costs four Boat requests: a
    bootstrap, an upload, a run, and a cleanup.
  - **Execution cutoff:** the completion deadline of a call less the 3-second
    termination reserve, after which no helper may start or run. Only the
    cleanup of an attempt runs after it, until the completion deadline.
  - **Cleanup guard:** an armed `AbandonAttempt`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:169-190`). When it
    drops, it runs the abandon helper, which removes the staging of its
    attempt, in a spawned task. A successful `clean` disarms it.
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
  - Restored cleanup removes the whole terminal storage while it holds the
    exclusive storage lock (`terminal_cleanup.py:79-102`). The identity
    helper of a poll holds the shared lock only while it runs, and the
    transcript export takes no lock. So restored cleanup can run between the
    two helper calls of one poll.
  - The budget of an output read:
    - Its completion deadline is the wait end plus 4.9 seconds:
      `READ_ALLOWANCE`, 5 seconds, less `HELPER_RETURN_RESERVE`, 100
      milliseconds (`terminal_output.rs:20-21`, `:48-50`).
    - Both helper calls of each poll get that completion deadline
      (`:60-68`). The identity helper runs through
      `terminal_record::resolve`. Its completion is the earlier of the
      read's completion and 10 seconds from now (`IDENTITY_READ_LIMIT`,
      `terminal_record.rs:15`, `:45`). Near the wait end, that is the read's
      completion. The export runs through `TerminalAccess::read_transcript`
      (`transcript.rs:13-39`).
    - `TerminalAccess::helper` runs the identity helper before its execution
      cutoff. Then it cleans the attempt before it returns the output of the
      helper (`crates/sandbox-boat/src/runtime/configured/terminals.rs:75-87`,
      the clean at `:85`). `clean` gives the cleanup until the completion
      deadline (`:206-215`). `Attempt::cleanup` gives it at most 2 seconds
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:148-157`).
    - The export then starts with the same completion deadline. Its
      execution cutoff is the wait end plus 1.9 seconds (`transcript.rs:20`).
      When that cutoff has passed, `execution_cutoff` returns
      `BackendUnavailable` (`terminals.rs:184-189`). The prepare, the `read`
      run, and the chunk downloads must also end before the cutoff
      (`transcript.rs:21-38`).
    - So in the last poll of a read, and in every read without a wait, the
      identity helper, its cleanup, and the whole export share the time
      until the wait end plus 1.9 seconds. In that time the read sends seven
      Boat requests and the chunk downloads: the bootstrap, the bundle
      upload, the run, and the cleanup of the identity helper, and the
      bootstrap, the bundle upload, and the run of the export
      (`Attempt::prepare` in `crates/sandbox-boat/src/trusted_runtime/attempt.rs`).
      A read without a wait also opens its sandbox access in that time.
    - `docs/boat-runtime.md:174-175` (Terminals) says: "Output reads keep
      the 3-second termination reserve. Identity reads keep the 10-second
      limit."
    - Nobody has measured how long a Boat cleanup takes, or how long the
      seven requests take together. Each one is an HTTPS call to Boat, and
      each helper run starts `sudo` and Python in the sandbox. The
      paused-clock tests of the read are in
      `crates/sandbox-boat/src/backend/_tests_/terminal_output_tests.rs`.
      Their mocked helpers take no time: the test
      `terminal_output_runs_helpers_just_before_the_reserve_cutoff` spends
      1,899 milliseconds in the access and still succeeds.
  - The likelihood is Common. The first problem below needs restored cleanup
    during a call, which is rare. The second problem meets normal use: every
    read without a wait, and the last poll of every read with a wait, must
    fit the requests above before the wait end plus 1.9 seconds.
    So one slow request, such as a cleanup near its 2-second limit, can fail
    a normal read.
  - The shared identity helper has a read form. The InstaBox output read
    uses it since the change of branch `calummoore/instabox-terminals-4o56`
    of 4 December 2026:
    - The argument is `<offset>:<max_bytes>:<budget_ms>` (`terminal_arguments`
      in `loader.py:34-46`). The offset and `max_bytes` are 0 to 256 MiB,
      `TERMINAL_IDENTITY_MAX_RANGE` (`loader.py:12`, `:42-43`). The budget is
      0 to 30,000 milliseconds, and 0 gives one check. The loader refuses any
      other value with exit 49 (`:45`, `:139-145`).
    - With a budget, the helper waits for new output. At its final check,
      while it holds the shared storage lock, it resolves the record and
      opens `<terminal ID>.log` without following a symlink
      (`terminal_identity` in `terminal_control.py:180-204`). After it
      releases the lock, it prints the record line. Then it exports the range
      from the open descriptor into staging chunks, with the header of a file
      export as a second line (`export_descriptor` in
      `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:31-52`).
    - A record without its transcript ends with exit 44 and empty stdout.
    - The read form runs through `terminal_dispatch`, not `dispatch()`, so it
      publishes no `finished` marker.
    - The real-UID test `terminal_read_retains_the_log_opened_before_unlock`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_wait_tests.rs`)
      replaces the transcript as soon as the helper releases the lock. The
      read still exports the bytes of the transcript that it opened under the
      lock. Its check `assert_read`, in the same file, also proves that a
      read leaves no `finished` marker.
    - The InstaBox caller is `crates/sandbox-instabox/src/terminal/transcript.rs`.
      It clamps the offset to 256 MiB before it builds the argument
      (`Attempt::prepare_terminal_read` in
      `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`).
      It downloads and verifies the chunks in the same attempt, and it cleans
      that attempt once, after the download.
    - Boat sends no argument today. Its runner `Attempt::run` adds an
      argument only for `terminal-input`
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:131-146`).
  - The Agent37 adapter runs a copy of the same helpers
    (`crates/sandbox-agent37/src/trusted_runtime/`), and its read has the same
    split. Each poll runs the identity action and then a separate `read`
    export (`crates/sandbox-agent37/src/backend/terminal_output.rs:92-131`,
    `:140-178`).
    - Its export answers a missing transcript with `NotFound { Terminal }`
      (`terminal_output.rs:168`), which is option A below. So the false
      `Ready` does not occur on Agent37, but one poll still reads two storage
      states.
    - A root wrapper runs each collected Agent37 terminal action
      (`crates/sandbox-agent37/src/runtime/helpers/terminal_action.py`). For
      init, identity, input, and close, it takes the shared storage lock
      within the remote budget of the call (`:15-24`, `:41-44`). When that
      wait ends, it exits 85, which the adapter reports as
      `BackendUnavailable`
      (`crates/sandbox-agent37/src/runtime/terminal_action.rs:44-49`).
    - Restored cleanup has no such wait, so its 2-second lock timeout still
      exits 49, and the adapter reports an internal error.
      `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`
      owns the shared fix of that lock timeout.
- **Problem:**
  - Restored cleanup can remove the storage between the two helper calls of
    one poll. A zero-wait read then returns `Ok` with the state `Ready` and
    `total_size` equal to the caller's offset. The adapter never observed
    that size.
  - The output read cleans the identity attempt before it starts the
    transcript export, and both share the execution cutoff at the wait end
    plus 1.9 seconds. A cleanup that takes up to its 2-second limit can use
    the whole window, so the export starts after the cutoff or cannot end
    before it.
- **Impact if no action:**
  - A caller can get one false `Ready` result with an unobserved
    `total_size`, until the next call fails with `NotFound(Terminal)`.
  - A read can fail with `BackendUnavailable` although the transcript holds
    new bytes. A read without a wait meets this window in each call, so a
    retry meets it again.
- **Root question:** How does a Boat output read report, within its fixed
  budget, only what it observed in one storage state?
- **Options:**
  - **A.** Return a typed absence error when the transcript is missing, and
    keep the cleanup guard of the identity attempt until the export ends.
    Effort: Small.
    - The typed error is correct today, because every Boat record has a
      transcript.
    - Clean both attempts at the end of the poll. The staged bundle of the
      identity attempt stays for the rest of the poll.
    - Cost: each poll keeps two helper calls and reads two storage states.
      A later change that lets a transcript go missing brings the gap back.
      The window still holds six Boat requests and the chunk downloads.
  - **B.** Check the identity again after the export, and keep the cleanup
    guards of the poll until its end, as in A. Effort: Medium.
    - Cost: it adds a helper call to each poll and still reads two storage
      states. The window at the wait end plus 1.9 seconds then holds nine
      Boat requests and the chunk downloads.
  - **C.** Use the read form of the shared identity helper, as InstaBox
    does. One helper call in each poll resolves the record and opens the
    transcript under one storage lock, and it exports from that descriptor
    within the read deadline. Effort: Medium.
    - Reuse what exists: the read form, `export_descriptor`, and the
      real-UID test `terminal_read_retains_the_log_opened_before_unlock`. C
      needs no new helper, no new exporter, and no new lock test. The work is
      the Boat read path, the Boat runner, the fake Boat server, and the
      tests. The InstaBox read and its fake terminal route
      (`crates/sandbox-instabox/tests/instabox_control/support/terminal_routes.rs`)
      are the precedent.
    - Send `<offset>:<max_bytes>:0` in each poll, so that the adapter keeps
      its poll loop and the 10-second identity limit of
      `docs/boat-runtime.md`.
    - Clamp the offset to 256 MiB before you build the argument, as InstaBox
      does. The loader refuses a larger offset with exit 49, and the Boat
      identity read maps exit 49 to "Boat terminal identity record is
      invalid or conflicts" (`terminal_record.rs:76`, `:81-83`).
    - Give the Boat runner a way to send that argument, because
      `Attempt::run` adds an argument only for `terminal-input` today.
    - Split the reply into the record line and the export header. Decode the
      record with `terminal_record::decode`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/terminal_record.rs:67-106`),
      so that reads and inspection keep one identity resolution, as the
      contract requires (`docs/sandbox-terminal-screen-contract.md:62-63`).
      Check the chunks with `read_verified_chunks`
      (`crates/sandbox-boat/src/trusted_runtime/staged.rs:19-40`), which keeps
      the `ReadResult` format
      (`crates/sandbox-runtime-assets/src/trusted_runtime/staged.rs:28-113`).
    - Map the exits as the InstaBox read does (`read_range` in
      `crates/sandbox-instabox/src/terminal/transcript.rs`):
      - exit 44 with empty stdout to `NotFound` for the terminal
      - exits 46 and 49 to the invalid record error
      - exit 47 to `FileTooLarge`
      - the lock-timeout code of
        `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`
        to `BackendUnavailable`, if that item lands first
    - Keep the Boat mapping of a failed step. Today the identity helper and
      `read_transcript` send a failed preparation and a failed helper run
      through `TerminalAccess::step_error`
      (`crates/sandbox-boat/src/runtime/configured/terminals.rs:228-235`).
      It gives `NotFound` for the sandbox when the Boat transport reports
      `NotFound`, and `BackendUnavailable` for every other failure. A timeout
      and a failed chunk download give `BackendUnavailable` directly
      (`crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:35-38`,
      `:67-70`). So the result differs from `step_error` only for a chunk
      download that fails with `NotFound`.
    - Send the preparation and the run of the read form through
      `step_error`. Keep `BackendUnavailable` for a timeout and for a failed
      chunk download, as today and as the InstaBox read does.
    - The InstaBox read is the warning. Commit `384f9bc` of branch
      `calummoore/instabox-terminals-4o56` combined its identity check and
      its export in one helper run. That run lost the mapping of a refused
      exec. A later fix of 4 December 2026 on the same branch got the mapping
      back. The read now shares the runner `TerminalAccess::run_helper` with
      `TerminalAccess::helper`, which runs the other InstaBox identity
      reads.
    - Extend the Boat test
      `terminal_provider_absence_during_identity_is_not_record_absence`
      (`crates/sandbox-boat/tests/boat_control/terminal_state_tests.rs`) to
      the output read. Today it checks only inspection. The InstaBox test of
      the same name checks both.
    - Keep the attempt and its cleanup guard until the download ends, and
      clean the attempt once, after the download. So no cleanup runs between
      the identity check and the export. C halves the helper calls of each
      poll: three Boat requests and the chunk downloads come before the
      cutoff, not seven.
    - The read form reports its state through `terminal_report_state` in
      `terminal_identity.py`. Reuse `terminal_record::decode`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/terminal_record.rs:67-106`)
      so that reads and inspection share identity resolution, as the
      contract requires (`docs/sandbox-terminal-screen-contract.md:62-63`).
      Reads then keep the capture outcome.
    - The `finished` marker:
      - Today the transcript export runs the generic `read` action
        (`transcript.rs:47`). `dispatch()` writes the marker in one
        best-effort completion step
        (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:124-152`).
        A read is marked whenever its action ends, also on an error, so the
        marker exists before the adapter downloads the chunks (`:129-131`,
        `:149-152`). A write is marked only when the shared writer exits 0,
        and a reconciliation only when the reconciler exits 0 or 51
        (`:134-140`). A failure to save the marker (`OSError` or
        `ValueError`) does not change the exit status. The test
        `completion_record_failures_preserve_committed_and_missing_file_results`
        (`crates/sandbox-runtime-assets/tests/trusted_runtime/file_tests.rs:33-63`)
        covers it.
      - The image staging step removes an attempt that has a valid marker
        and no write fence
        (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:72-94`).
        So today a scrub between the export and the download can remove the
        chunks of the transcript export.
        `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
        covers that race for the `read` action. The tests
        `image_staging_cleanup_removes_completed_file_reads_without_clean`
        and `image_staging_cleanup_removes_completed_file_write_without_clean`
        (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:140-164`,
        `:166-182`) cover the removal of completed reads and writes.
      - The read form publishes no marker. So under C, a scrub cannot remove
        the chunks before the download. But the image staging step also never
        removes the chunks that the adapter failed to clean. When the `clean`
        after the download and the abandon helper of the guard both fail, the
        chunks stay until the sandbox is deleted, and an image saved from
        that sandbox can carry them.
      - If option F of
        `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
        lands first, the read form streams its bytes in the same way. Then
        the chunk staging and `read_verified_chunks` go.
    - Update the expected call counts of the paused-clock tests in
      `crates/sandbox-boat/src/backend/_tests_/terminal_output_tests.rs`.
      Today a zero-wait read there makes one access, six helper commands,
      two uploads, and one read.
    - Cost: the Boat read path, its runner, and the fake Boat server change.
      Chunks that both cleanups miss stay out of reach of the image staging
      step, as the bullet above says. The read form is shared, so a later
      change to it for one adapter reaches the other.
  - **D.** Return the typed absence error of A, and start the bounded
    cleanup of the identity attempt in a separate task when the identity
    reply arrives. Effort: Medium.
    - Cost: each poll keeps two helper calls and reads two storage states,
      as in A. The cleanup and the export then compete for Boat requests,
      and the cleanup continues after the call returns.
  - **E.** Return the typed absence error of A, and give each public
    terminal call one cleanup scope in `TerminalAccess`, which cleans every
    attempt of the call after the last provider step. Effort: Medium.
    - Cost: each poll keeps two helper calls and reads two storage states,
      as in A. A read with a wait keeps the attempts of all its polls until
      the call ends, so their cleanups all come after the last step.
  - Each option needs its regression tests:
    - In the fake server, keep the record and remove only the transcript
      from `runtime.files`. A zero-wait read must then not return `Ready`.
      Today it returns `Ok`, `Ready`, and `total_size` equal to the offset.
    - In the paused-clock tests, hold a cleanup reply for up to its 2-second
      limit during a read without a wait. The read must still return the new
      bytes.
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
    helper: C is better on every point. That export needs new helper work,
    while C reuses the read form, and C needs one helper call for each poll
    instead of two.
  - A longer read budget. It fails the goal, which keeps the read budget
    fixed, and one poll still reads two storage states. The Boat read budget
    stays the wait plus 5 seconds, and a longer Boat timeout is the user's
    choice. InstaBox has had the wait plus 20 seconds since a design call of
    5 December 2026, which sized its budgets on the exec latency of a live
    InstaBox run.
  - A shorter limit on the identity cleanup. The round trip of the cleanup
    request still stays inside the window.
  - Ending the wait earlier. A read without a wait has no wait to shorten.
  - No export when no new output exists. The read needs the export to know
    the size, and a read with new bytes still needs it.
  - An empty `Ready` result at the cutoff. The read would report a size that
    it did not observe, which is the first problem above.
- **Wider fix:** C. One lock and one open descriptor for each read make it
  impossible to mix two storage states, and one helper call for each poll
  keeps the identity cleanup out of the export window. The cleanup scope of
  E is the wider fix for a cleanup inside the window of a later step in the
  other Boat terminal calls. None of them has a tight window today, so C is
  enough for now.
- **Previous examples:**
  - The Boat read copies the order of the E2B read. The E2B read has the
    same split between the record read and the transcript read
    (`crates/sandbox-e2b/src/backend/terminal_output.rs:73-124`). It calls
    `empty_output` at `:123`, and that function sets `total_size` to the
    offset (`:163-172`).
    `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md` holds
    the E2B case. This item covers only Boat.
  - The InstaBox output read had the same order of an identity exec, its
    cleanup, and a separate export, until branch
    `calummoore/instabox-terminals-4o56` replaced it with the read form
    (`crates/sandbox-instabox/src/terminal/transcript.rs`).
- **Related:**
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    owner of the storage-lock timeout on both adapters. This item held the
    Boat part of it until 4 December 2026. A lock timeout in the Boat
    identity read, input, close, storage setup, and restored cleanup gives an
    internal error today, and that item maps it to `BackendUnavailable`. The
    read form of option C here also exits 49 on a lock timeout. Whichever
    change lands second maps the new lock-timeout code in the Boat read-form
    path. Neither item waits for the other.
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: the Agent37 copy
    of these helpers gets a shared fix only through that swap. Option C here
    also changes the Agent37 read in `terminal_output.rs`, and the distinct
    lock-timeout code of
    `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md` lets
    the Agent37 wrapper drop its own lock wait. Neither item waits for the
    other.
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: it lists
    the lock-timeout exit code among the defects of the Agent37 copy. Since
    4 December 2026,
    `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md` owns
    that fix.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same
    storage lock. Restored cleanup holds it while it runs the drive steps, so
    a concurrent read can wait the whole 2 seconds of its lock wait and then
    fail with exit 49 (`terminal_storage_lock` in `terminal_storage.py`).
    That item changes the drive steps. Neither item waits for the other.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: the
    terminal lock-timeout item adds a cause of `BackendUnavailable` that
    the shared doc comment needs to name.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same code,
    and a weaker link, the same Boat terminal attempt cleanup. That item
    copies the cleanup guard of the transcript export (`transcript.rs:32`)
    to `files/read.rs`, and option C here replaces that export with the read
    form. Keep the guard on the attempt of the read form. The lease of its
    option D would also reclaim read-form chunks that both cleanups missed,
    which the image staging step never removes. Neither item waits for the
    other.
  - `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md`: the
    same problem in the E2B read. The fixes are separate, because E2B has no
    storage lock. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: the
    fake-server regression test of this item runs in that harness. Under its
    option C, the test runs on virtual time.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: the
    same code. Its option D removes the pending-link check from
    `terminal_capture_complete` in `terminal_identity.py`. The read form of
    option C here reports its state through `terminal_report_state`, which
    calls that function, so reads follow that change with no extra work.
    Neither item waits for the other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: a weaker link,
    the same Boat runner. Option A there sends a budget argument through
    `Attempt::run`, as option C here sends the read argument. Build one
    argument path in the Boat runner for both. Neither item waits for the
    other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    walk, `terminal_path_parent`. That item gives the trusted helpers one
    directory API. The read form of option C here opens terminal storage
    through `terminal_storage`, which uses that walk, so the read form moves
    to that API with the rest of terminal storage, with the root rule of
    terminal storage. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    the same export. Today the transcript export runs the generic `read`
    action, so a scrub can remove its chunks before the download. The read
    form of option C here publishes no `finished` marker, so the scrub never
    removes its chunks. If option F of that item lands first, the read form
    streams its bytes, and the chunk staging and `read_verified_chunks` go.
    Neither item waits for the other.
  - `plans/follow-ups/boat-cancelled-write-skips-cleanup.md`: a weaker link,
    the same Boat terminal attempt cleanup. Its option D gives every Boat
    route, the terminal routes included, one armed attempt owner. If that
    owner lands first, build the cleanup scope of option E here, or the
    cleanup of the read-form attempt of option C, on it. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: a
    weaker link, the same kind of read window on InstaBox, whose cutoff is
    the wait end plus 13.9 seconds since 5 December 2026. Boat also stops
    the wait for a helper reply at the execution cutoff (`terminals.rs:84`).
    Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same Boat attempt code. Its option B sends a budget argument
    with `release`, and option C here sends the read argument. Both pass an
    argument to `Attempt::loader_command`
    (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:122-124`), which
    gets one today only from `Attempt::run` for `terminal-input`. Build one
    argument path for both. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: a weaker
    link. The bullet of option C here on the InstaBox read repeats the
    previous example of that item: commit `384f9bc` put the identity check
    and the export in one helper run, which lost the mapping of a refused
    exec. That item gives every InstaBox exec call site one mapping. The Boat
    mapping of a failed step stays separate. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-terminal-read-waits-on-missing-transcript.md`:
    the same helper. While its budget runs, the read form counts a missing
    transcript as zero bytes and waits until the budget ends. Option C here
    sends a zero budget, so a Boat read never waits. Option B there changes
    how each poll measures the transcript, and a zero budget still gives one
    check. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: the same
    helper, `terminal_identity`. That item makes it the only storage step of
    Boat create and recovery. Neither item waits for the other.
- **Recommendation:** C. It reads the record and the transcript under one
  lock in one helper call, which also removes the identity cleanup from the
  export window.
- **Action:** fix after merge, apply C, because the fix changes Boat code
  outside the branches that found these problems, and it stays as cheap
  later.
