# Terminal close hides a transcript storage failure

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #18, review finding 4 of round
  1 and its finding check of 2026-11-28. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:186`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:174`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:165`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py:74`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py:154`,
  `crates/sandbox-boat/src/backend/terminal_record.rs:103`.
- **Reason:** Every option adds or changes a terminal requirement that no
  user decision covers, so the work waits for the user's choice.

- **Terms:**
  - **Supervisor:** the root Python process that owns the PTY, the
    transcript, and the control socket of one Boat terminal. Its code is
    `crates/sandbox-boat/src/trusted_runtime/helpers/terminal.py`.
  - **Recorder:** the forked child of the supervisor. It copies PTY output
    into a private pipe and starts the workload shell.
  - **Transcript:** the root-owned file `<terminal ID>.log` under
    `/var/lib/sandbox-boat/terminals` that keeps the terminal output.
  - **Identity record:** the root-owned file `<terminal ID>.identity.json`
    that binds a terminal and its create operation to a PID, a start time, a
    boot ID, and a tag.
  - **Identity helper:** the trusted action `terminal-identity`
    (`terminal_control.py:165-171`). Create, inspection, output reads, and
    input use it to resolve a record to `ready` or `exited`.
- **Background:**
  - The supervisor writes recorder output to the transcript up to the byte
    limit. After the recorder closes its pipe, it runs `os.fsync` on the
    transcript (`terminal.py:74-90`).
  - After a transcript write error, the supervisor keeps draining the pipe
    and discards the rest. It stops the recorder, raises the error again, and
    exits with code 49 (`terminal.py:82-89`, `:101-102`, `:165`). The
    real-UID test `crates/sandbox-boat/tests/trusted_runtime/terminal_transcript_failure.py`
    fills a 64 KiB tmpfs and expects that exit 49.
  - Close (`terminal_close`, `terminal_control.py:186-193`) sends TERM to a
    ready supervisor. It returns success when the supervisor exits within
    2.75 seconds (`terminal_stop_supervisors`, `terminal_control.py:174-183`).
    It does not read the exit status.
  - Close is not the parent of the supervisor, so its pidfd gives it no exit
    status. The status also mixes the shell exit code with helper failures
    (`terminal.py:161-166`).
  - Restored cleanup calls the same stop function before it deletes all
    terminal state (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_cleanup.py:99-102`).
  - The identity helper reports `exited` for a record whose process is gone.
    The Rust adapter maps only the states `ready` and `exited`
    (`crates/sandbox-boat/src/backend/terminal_record.rs:103-106`).
  - The interface defines `Exited` as "The shell exited independently" and
    `Failed` as "The terminal cannot continue normally"
    (`crates/sandbox-interface/src/states.rs:53-56`).
  - The contract says: "Explicit close stays idempotent and retains its
    identity record so final transcript bytes remain readable"
    (`docs/sandbox-terminal-screen-contract.md:54-56`). The interface says
    the same (`crates/sandbox-interface/src/capability_terminals.rs:52-53`).
    Neither requires close to confirm the transcript.
  - A shared-contract decision of 2026-09-22 is in force: "Close does not
    drain or persist the transcript before it returns. Later cursor reads
    return the final bytes through the kept identity record. A drain at close
    was rejected, because it adds an ingestion path beside the cursor-based
    read API." No doc states it yet.
  - E2B's close sends `SIGNAL_SIGKILL` and does not drain
    (`crates/sandbox-e2b/src/process/wire.rs:103-107`). After a resume on a
    new machine, Boat reports `Exited` with the transcript that the disk kept
    (`docs/boat-runtime.md:177-178`).
  - The review of 2026-11-28 graded this finding High and recommended B.
    Its finding check of the same day confirmed it and graded it Medium. The
    storage failure loses the bytes, and no option gets them back. The defect
    only hides the failure. The check changed the recommendation to C.
- **Problem:** If a transcript write or sync fails, the supervisor exits
  with code 49, but close still returns success once the process exits. A
  write error during the session also stops the shell, and the identity
  helper then reports `exited`. So no operation reports the capture failure.
- **Impact if no action:** A caller can accept a successful close, or an
  `Exited` terminal, with a truncated or unsynced transcript. The caller
  then treats incomplete output as the final output.
- **Root question:** Which operation, if any, must report a transcript
  storage failure, both after close stopped the terminal and after the
  failure stopped it?
- **Options:**
  - **A.** Add an authenticated close reply that the supervisor sends after
    it drains and syncs the transcript. Close also confirms that the process
    exits. Effort: Medium.
    - A supervisor that a capture failure stopped before close sends no
      reply, so this case stays silent.
    - Close then waits for the transcript to persist, which goes against the
      decision of 2026-09-22.
  - **B.** Publish a root-owned completion result, tied to the identity
    record, after capture completes. Close verifies this result, apart from
    the shell exit code. Effort: Medium.
    - The result is absent after a failed capture, after a machine stop, and
      when a full disk blocks the result itself. So close must treat an
      absent result as unconfirmed.
    - A retried close then fails forever. That breaks idempotent close and
      the conformance cleanup, which counts every close error except
      `NotFound` as a failure
      (`crates/sandbox-interface/src/conformance_resources/ledger.rs:187-198`).
    - If only the close that stops a live supervisor checks the result, B
      loses its advantage over A.
  - **C.** Create one root-owned capture-outcome entry for each terminal
    before the record is published. Mark it complete only after the final
    transcript fsync. Effort: Medium.
    - The identity helper, which inspection and reads share, reports a failed
      capture when the recorded process exited on the same boot without that
      mark. The Rust adapter maps that report to `TerminalState::Failed`.
    - Close stays idempotent and returns success. A record from another boot
      stays `Exited`, as the resume rule requires.
    - The entry must exist before the record is published, because a full
      disk can block it later. It joins the startup entries that the
      supervisor checks and creates under the exclusive storage lock
      (`terminal.py:129-147`).
    - The entry binds to the same record that the shared selector checks:
      the PID, the start time, the boot ID, and the tag (`terminal_selector`,
      `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_identity.py:153-172`).
    - It also binds to the operation ID. `terminal_request_record` checks
      that ID when the manifest carries one (`terminal_identity.py:82-83`).
    - Cost: one more entry for each terminal, a new identity-helper state,
      and a new boundary meaning for `Failed`.
    - Test: a real-UID test that forces a write failure with a small tmpfs,
      as `terminal_transcript_failure.py` does, and expects `Failed` from
      inspection and reads.
  - **D.** Before the record is published, reserve the transcript blocks up
    to the byte limit with `fallocate(2)` and `FALLOC_FL_KEEP_SIZE`. Capture
    writes then need no new space, and the file size stays the stored byte
    count. Effort: Medium.
    - Each terminal holds up to its byte limit of disk, at most 256 MiB.
    - Create fails earlier on a nearly full disk, which is a new rejection.
    - I/O and sync errors still need A, B, or C.
  - **E.** Keep close as it is. Add one sentence to
    `docs/sandbox-terminal-screen-contract.md`: close success confirms the
    stop and the kept record, not a complete transcript after a storage
    failure. A storage failure stays silent, as on E2B. Effort: Small.
  - For A and B, put the capture check in `terminal_close`, not in
    `terminal_stop_supervisors`. Otherwise restored cleanup fails on
    transcripts that it deletes in its next step.
- **Left out:**
  - Process exit as the close outcome, with no doc change: it fails the goal
    of the root question. E brings it back with a contract sentence.
  - Reading the supervisor exit status in close: close is not the parent,
    and the status mixes the shell exit code with helper failures.
  - A change only in the Rust adapter: the adapter can see a capture failure
    only through evidence from a trusted helper.
- **Wider fix:** C. One durable capture outcome in the shared identity
  resolution reaches close, its retries, inspection, and reads. B reaches
  only close.
- **Previous examples:** Commit `fe26c58` of 2026-11-25 made E2B resize
  cleanup require a known exit outcome before it confirmed cleanup. That
  change needed the user's approval.
- **Related:**
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same code. Its option C moves output reads to one combined helper.
    That helper must reuse the identity functions of `terminal_identity.py`
    and `terminal_record::decode`, so that the capture outcome of C reaches
    reads and inspection alike. The options do not conflict.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: it holds the close
    decision of 2026-09-22 that A and B go against. If the user picks A or
    B, update that item in the same change.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same
    function, `terminal_restore_cleanup`. It calls `terminal_stop_supervisors`
    first (`crates/sandbox-boat/src/trusted_runtime/helpers/terminal_cleanup.py:99`),
    which is why this item keeps options A and B out of that function. Option
    B of that item rewrites the later drive steps of the same function. The
    changes do not conflict.
  - `plans/follow-ups/boat-terminal-input-limit-lacks-requirement.md`: the
    same file, `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py`.
    Its options B and E change the input bounds at `terminal_control.py:81`
    and `terminal_control.py:119`. The changes do not conflict.
- **Recommendation:** C. It reports the failure where the caller reads the
  final bytes, also when a capture failure stopped the terminal first. It
  also keeps close idempotent, as the contract requires.
- **Action:** ask the user, because every option is blocked. A, B, and C add
  failure behaviour at the terminal boundary that no requirement covers. D
  adds a create rejection, and E changes a protocol doc without a decision.
