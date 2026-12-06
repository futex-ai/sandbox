# A synced capture can report `Failed`

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 3
  finding 402 and its finding check of 2026-11-30. The review asked the user
  to choose between A and B. The check confirmed the finding, found the
  full-disk case, added options C and D, and recommended D. D keeps lookups
  read-only, so the trade-off of the review does not apply. On 2026-12-02 the
  branch `calummoore/agent37-sandbox-provider-jnf8` added the Agent37 facts.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:98-119`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_identity.py:54-66`,
  `docs/boat-runtime.md:177-196`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_capture_tests.rs:141`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal.py:98-119`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_identity.py:54-66`.
- **Reason:** The source branch used both review fix rounds, and a false
  `Failed` needs a rare interruption or a full disk during completion.

- **Terms:**
  - **Supervisor:** the root Python process that owns the PTY, the
    transcript, and the control socket of one Boat terminal
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py`).
  - **Transcript:** the root-owned file `<terminal ID>.log` under
    `/var/lib/sandbox-boat/terminals` that keeps the terminal output.
  - **Capture entry:** the root-owned file `<terminal ID>.capture.json`
    beside the transcript. It binds to the PID, start time, boot ID, tag,
    and operation ID of the identity record. Its state is `pending` or
    `complete`.
  - **Pending link:** the hard link `.<entry name>.pending` that completion
    makes to the pending entry before it replaces the entry
    (`terminal_identity.py:50-51`).
  - **Identity helper:** the trusted action `terminal-identity`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:180-204`).
    Inspection, output reads, and input use it to resolve a terminal to
    `ready`, `exited`, or `failed`.
- **Background:**
  - The terminal capture decision of 30 November 2026 chose a durable
    capture outcome. The supervisor creates the pending entry under the
    storage lock before it publishes the identity record. It marks the entry
    complete only after the final transcript fsync.
  - By that decision, the identity helper reports a failed capture when the
    recorded process exited on the same boot without that mark. The adapter
    maps it to `TerminalState::Failed`. A record from another boot stays
    `Exited`. Close stays idempotent.
  - The chosen option creates the entry at startup, because a full disk can
    block it later.
  - The third fix round of 1 December 2026 added a condition. The supervisor
    also needs the completion result of the recorder before it marks the
    entry complete (`docs/boat-runtime.md:185-191`).
  - Since 1 December 2026, the recorder uses one nonblocking PTY read,
    `terminal_pty_chunk`, for capture and for the end of the drain window
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_pty.py:83-92`,
    `:127-131`). `FIONREAD` and `terminal_pty_empty` are gone from the
    helpers. A read that finds data at the window end leaves capture
    unconfirmed, so the terminal reports `Failed`.
    - The test
      `terminal_capture_reports_failed_when_output_remains_at_the_drain_cutoff`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_capture_tests.rs:76-96`)
      and its hook `expire_drain_on_pty_read`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_recorder_faults.py:102-132`)
      freeze the recorder clock and advance it at a PTY read after a natural
      shell exit. The hook also makes `FIONREAD` report 0 in the recorder
      (`terminal_recorder_faults.py:125-128`), so a return to a `FIONREAD`
      check fails that test.
    - That read decides only when the recorder sends the completion result.
      This item decides how the supervisor publishes the complete mark after
      the result and the transcript sync, so the read does not change the
      options here.
    - The test checks the word `pending` at `terminal_capture_tests.rs:95`.
      Option D counts that place.
  - The transcript worker `terminal_record_transcript` syncs the transcript
    (`terminal.py:93`), and then it requires the completion result
    (`:94-95`). `terminal_supervise` starts that worker (`:190-191`), waits
    for it (`:200`), and then calls `terminal_finish_capture` (`:201`). That
    function does these steps:
    1. It creates the temporary file `.<entry name>.complete`, writes the
       complete payload, and syncs it (`:100-108`).
    2. It hard-links the pending entry to the pending link (`:109`).
    3. It replaces the entry with the temporary file and syncs the directory
       (`:111-112`). After an error, it puts the pending entry back from the
       link (`:113-115`).
    4. It removes the pending link (`:116`).
  - `terminal_capture_complete` (`terminal_identity.py:54-66`) returns false
    when the pending link exists (`:57-58`). Otherwise it requires a regular,
    root-owned, mode 0600 entry with the exact complete payload.
  - `terminal_report_state` (`terminal_identity.py:69-73`) reads the entry
    only for a process that exited on the same boot. On the same boot, the
    replaced entry stays visible without the directory sync.
  - The completion steps copy the publication of the identity record
    (`terminal_publish_record`, `terminal_storage.py:106-121`). The identity
    record needs them, because it must survive a reboot. After a reboot, the
    identity helper ignores the capture entry and reports `Exited`.
  - `docs/boat-runtime.md:191-192` says that the supervisor "syncs a complete
    entry, atomically replaces the pending entry, and syncs the directory".
    Lines 192-193 say that a `SIGKILL` that stops the supervisor before
    capture completes leaves the entry pending.
  - Lines 194-195 say that on the same boot a terminal reports `Failed` if
    its supervisor exits with a pending, missing, or mismatched entry. So by
    that text, a matching complete entry already gives `Exited`.
  - The tests cover a directory sync error
    (`terminal_capture_tests.rs:140-156`) and a kill before completion
    (`:158-177`). The real-UID script
    `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_transcript_failure.py`
    mounts a 64 KiB tmpfs to force `ENOSPC` on the transcript.
  - The real-UID tests run their fixtures with the host `/usr/bin/python3`.
    `crates/sandbox-runtime-assets/README.md:241` sets Python 3.10 as their
    minimum, so a new test must keep to Python 3.10.
    `terminal_transcript_failure.py:17` already uses `fcntl.F_GETPIPE_SZ`, a
    Python 3.10 constant. CI runs the gate on `ubuntu-22.04`, whose
    `/usr/bin/python3` is 3.10, so the gate fails a test that needs a newer
    Python.
  - Each helper call sends the helper sources of the adapter build in its
    bundle (`crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:143-204`).
    A supervisor keeps the code that it started with. So a newer identity
    helper can read an entry that an older supervisor completed.
  - The Agent37 adapter runs a copy of the same helpers with the same
    completion steps
    (`crates/sandbox-agent37/src/trusted_runtime/helpers/terminal.py:98-119`,
    `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_identity.py:54-66`).
    It reports a `failed` capture as `Failed` in the same way, and no Agent37
    wrapper guards the case.
- **Problem:**
  - The supervisor can die after the directory sync succeeds and before it
    removes the pending link. The matching complete entry is durable, but
    the identity helper still reports `failed`, because the link exists.
  - Completion creates and writes a new file after the final transcript
    fsync (`terminal.py:102-106`). If the disk fills after the last transcript
    write, completion fails with `ENOSPC`. The terminal then reports
    `Failed` for a fully stored transcript.
  - No test covers either case.
- **Impact if no action:** A caller can receive `Failed` for a fully stored
  transcript. Later reads continue to report `Failed`. Output reads still
  return every stored byte (`docs/boat-runtime.md:195-196`), so the harm is a
  visible defect, not lost output. That is why the severity is Medium.
- **Root question:** How does the supervisor record a stored capture, so that
  no interruption or full disk after the transcript fsync turns it into
  `Failed`?
- **Options:**
  - **A.** Keep the removal of the pending link as the confirmation point.
    Document that an interrupted confirmation can report `Failed` after both
    syncs succeed, and test that case. Effort: Small.
    - A does not fix the full-disk case.
  - **B.** Under the storage lock, let the lookup recover a matching
    complete entry. Sync the directory before the helper accepts the entry,
    then remove the pending link. Effort: Medium.
    - B adds storage work to each lookup.
    - The identity helper takes the storage lock in shared mode
      (`terminal_storage.py:48`, `:60`, `terminal_control.py:183`). So two
      lookups can repair one entry at the same time.
    - The lookup that loses the `unlink` race gets `FileNotFoundError`.
      `terminal_dispatch` turns it into exit 44 (`terminal_control.py:237-238`).
      The adapter reads exit 44 as no record and reports `NotFound`
      (`crates/sandbox-boat/src/backend/terminal_record.rs:32-34`, `:62`).
    - So B needs the exclusive lock, or an `unlink` that tolerates the race.
      This adds to its cost.
    - B cannot recover a completion that fails before the replace, for
      example with `ENOSPC` when it creates the temporary file.
  - **C.** Make a matching complete entry the only evidence. Effort: Small.
    - Remove the pending-link check from `terminal_capture_complete`.
    - Keep the restore of the pending entry after a directory sync error.
    - Add a real-UID regression test. It writes a matching complete entry
      and a pending link, and it expects `exited`.
    - In `docs/boat-runtime.md:192-193`, say that a `SIGKILL` before the
      replace leaves the entry pending.
    - Risk: two cases now report `Exited`. One is a kill between the replace
      and the directory sync. The other is a sync error whose restore also
      fails. The transcript is stored in both cases.
    - C also covers an `unlink` error after the sync. C does not fix the
      full-disk case.
    - The review left this approach out, because it can report `Exited`
      before any directory sync. The check brought it back: on the same boot
      the entry stays visible, and the doc already gives `Exited` for it.
  - **D.** Mark completion in one in-place step. Effort: Medium.
    - Rewrite the pending entry that startup created with one write of the
      complete payload. The payload must fit the block that the entry
      already holds, for example with state words of equal length.
    - Keep the complete payload byte for byte. If the state words must have
      equal length, change the pending word. An entry that an older
      supervisor completed then still reads as complete.
    - Seven test places check or write the word `pending`, all under
      `crates/sandbox-runtime-assets/tests/trusted_runtime/`:
      `terminal_capture_tests.rs:73`, `:95`, `:153`, and `:176`,
      `terminal_supervisor_tests.rs:65`, `terminal_identity_tests.rs:189`,
      and `terminal_transcript_failure.py:56`. A new pending word changes
      them. The close case of
      `plans/follow-ups/boat-stall-tests-race-and-skip-close.md` adds an
      eighth place if it lands first.
    - Sync the entry. If that sync fails, rewrite the entry to pending.
    - Remove the temporary file, the hard link, the rename, the directory
      sync, and the pending-link check of the reader.
    - Replace the directory-sync failure test with an entry-sync failure
      test.
    - Add a full-disk completion test. `terminal_transcript_failure.py`
      cannot serve as it is: it fills the tmpfs with transcript bytes, so
      the transcript write fails and the state is `failed` (`:42-56`).
    - The new test needs the disk full after the final transcript fsync and
      before completion. For example, mount a small tmpfs as that script
      does. Add a loader prefix, as `terminal_capture_tests.rs:11-30` does,
      that wraps `os.fsync`.
    - After the real fsync of the transcript descriptor, the hook fills the
      tmpfs with a filler file until `ENOSPC`. With D, the test expects
      `exited`. Today's code fails when it writes the temporary file, and
      the state is `failed`.
    - Move the mechanism sentence at `docs/boat-runtime.md:191-192` into the
      code. Keep the requirement sentences.
    - Risk: the overwrite is not atomic on disk. This matters only after a
      reboot, and after a reboot the helper ignores the entry. A
      copy-on-write filesystem still needs space for the overwrite.
    - D keeps lookups read-only.
- **Left out:**
  - A separate unconfirmed state. It changes the shared `TerminalState` set
    and the `Failed` mapping of the capture decision. C and D remove the
    window without it.
  - An extended attribute on the transcript as the mark. D gives the same
    one-step mark with plain file writes. D needs no extended-attribute
    support in the Boat filesystem or in the tmpfs fixture.
  - A change in the Rust adapter only. The adapter sees only the report of
    the identity helper.
  - A change in close. The capture decision keeps close idempotent and
    leaves the transcript storage to the supervisor.
- **Wider fix:** D. It removes the second publication step that makes the
  window, and the new file that a full disk can block. B does not prevent
  this class, because it cannot recover a completion that fails before the
  replace.
- **Previous examples:** Commit `dc77117` of 2026-11-28 on the source branch
  fixed another Boat marker publication window. `write_at` in
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py` now
  fills and syncs a private file before it exposes the final name.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md` and
    `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the Agent37
    copy has this defect, and a shared fix reaches it only through that
    swap. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same code. Its option C moves output reads into one combined helper
    that reuses the identity functions of `terminal_identity.py`. That helper
    must use `terminal_capture_complete` as this item changes it. Neither
    item waits for the other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same code.
    After a close, the two syncs of `terminal_finish_capture` delay the
    supervisor exit that close waits for. Option D here replaces them with
    one sync of the entry. The directory sync of the listener exit stays.
    Neither item waits for the other.
  - `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: the same test
    file, `terminal_capture_tests.rs`. Its close case checks for the word
    `pending`, so option D here must change that place too if the close case
    lands first. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-read-waits-on-missing-transcript.md`:
    a weaker link, the same capture rule. Its option D ends a terminal whose
    transcript is gone without a complete capture, so that
    `terminal_report_state` reports `failed`. Options C and D here change
    `terminal_capture_complete`, and D also changes the complete mark
    (`terminal_identity.py:54-73`, `terminal.py:98-119`). Whichever change lands
    second keeps the rule that a supervisor that ends on the same boot
    without a complete mark reports `failed`. Neither item waits for the
    other.
  - `plans/follow-ups/shared-recorder-shell-start-failures.md`: the same
    function, `terminal_report_state`. Its option C would make it report
    `Failed` for a shell that never started. Whichever change lands second
    keeps the other. Neither item waits for the other.
- **Recommendation:** D. It removes the second publication step that makes
  the window. It also removes the new file that a full disk can block after
  the transcript is stored. C is the direct fix if a later branch splits the
  work.
- **Action:** fix after merge, apply D, because the source branch used both
  review fix rounds, and D keeps lookups read-only, so no trade-off remains.
