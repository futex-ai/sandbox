# E2B reads can report Ready during restored cleanup

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #22. The finding check of
  review finding 11 of round 3 found it on 2026-11-29. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-e2b/src/backend/terminal_output.rs:111`,
  `crates/sandbox-e2b/src/backend/terminal_output.rs:122`,
  `crates/sandbox-e2b/src/backend/terminal_output.rs:163`,
  `crates/sandbox-e2b/src/backend/terminal_record.rs:80`,
  `crates/sandbox-e2b/src/backend/terminal_record.rs:137`,
  `crates/sandbox-e2b/src/backend/terminals.rs:169`,
  `crates/sandbox-e2b/src/backend/helpers/terminal_restore_cleanup.py:47`,
  `crates/sandbox-e2b/src/backend/_tests_/terminal_wait_tests.rs:206`.
- **Reason:** The review covered the Boat terminal work, and this problem is
  in E2B code that the Boat work did not change.

- **Terms:**
  - **envd:** the E2B service in the sandbox that lists, starts, and kills
    processes for the adapter.
  - **Identity record:** the file `<terminal ID>.identity.json` that the E2B
    PTY wrapper publishes for each terminal. It binds the terminal ID and the
    create operation to a PID and a tag.
  - **Legacy path:** the state lookup for a terminal without an identity
    record. It finds the terminal by its exact process tag only.
  - **Restored cleanup:** `clean_restored`
    (`crates/sandbox-e2b/src/backend/terminal_operations.rs:16-47`). After a
    restore, it removes all inherited terminal state.
- **Background:**
  - Each poll of an E2B output read makes three calls in this order
    (`terminal_output.rs:63-127`):
    1. It lists the processes through envd.
    2. It resolves the state with `resolve_state`
       (`terminal_record.rs:80-112`). With a record, the state comes from the
       record and the list. Without one, the legacy path gives `Ready` for a
       live tagged process.
    3. It reads the transcript (`terminal_output.rs:92-110`).
  - The transcript read counts every `NotFound` kind as a missing transcript
    (`terminal_output.rs:111-115`). The record read counts only
    `NotFound(File)` as a missing record (`terminal_record.rs:137-140`).
  - With a missing transcript, an `Exited` state gives `NotFound(Terminal)`
    (`terminal_output.rs:117-121`). After the wait, any other state gives
    `empty_output` (`:122-124`). It returns empty bytes, `next_offset` and
    `total_size` equal to the caller's offset, and the state `Ready`
    (`:163-172`).
  - The empty `Ready` result has a purpose. A new terminal is live in the
    process list before its wrapper creates the transcript. The test
    `terminal_read_treats_a_missing_log_as_empty_while_the_process_is_alive`
    (`crates/sandbox-e2b/src/backend/_tests_/terminal_wait_tests.rs:206-243`)
    pins it: "a live PTY should outlast provider-log creation latency". Its
    fake transcript read returns `NotFound(Terminal)`.
  - The wrapper creates the transcript with `O_CREAT | O_EXCL` before it
    links the record
    (`crates/sandbox-e2b/src/process/helpers/terminal_transcript.py:201-202`,
    `:228-234`). After the link, no wrapper path removes the transcript.
  - Restored cleanup first kills every inherited tagged terminal through envd
    (`terminal_operations.rs:25-35`). Then a root script stops the drive
    helpers and runs a Python cleaner
    (`crates/sandbox-e2b/src/backend/terminal_storage.rs:19-41`, `:63-80`).
  - The cleaner unlinks the entries of the terminal directory in
    `os.listdir` order. Then it removes the directory itself
    (`terminal_restore_cleanup.py:47-59`).
  - After the directory is gone, the trusted file reader stops at the
    missing root with exit 45
    (`crates/sandbox-e2b/src/process/regular_file.rs:25`, `:67-68`). Exit 45
    maps to `InvalidFilePath { field: "root" }` (`regular_file.rs:125`). The
    record read passes that error on, so reads and inspection fail with it.
  - envd answers HTTP 404 with `NotFound`
    (`crates/sandbox-e2b/src/process/http.rs:283`), and the process mapping
    turns it into `NotFound(Terminal)`
    (`crates/sandbox-e2b/src/process/mapping.rs:9-11`).
  - No lock orders a read against restored cleanup. The E2B helpers take no
    file lock.
  - The interface defines `total_size` as "Provider-log size observed by the
    same read" (`crates/sandbox-interface/src/backend_terminal.rs:63`). The
    contract says: "Only a typed missing-file result may enable the legacy
    fallback; provider-level terminal absence and every other read error
    must propagate" (`docs/sandbox-terminal-screen-contract.md:64-65`).
- **Problem:**
  - Restored cleanup can kill a terminal and unlink its transcript after the
    state step of a poll and before the directory goes. A zero-wait read then
    returns `Ok` with the state `Ready` and a `total_size` that it never
    observed.
  - If cleanup unlinks the record first, a poll whose list came before the
    kill finds no record. The legacy path then gives `Ready` from the stale
    list.
  - After the directory is gone, reads and inspection fail with
    `InvalidFilePath { field: "root" }`, an error about the caller's input,
    not `NotFound(Terminal)`.
  - An envd 404 on the transcript read also takes the missing-transcript
    branch, while the transcript can still exist.
- **Impact if no action:** A caller can get one false `Ready` result for a
  terminal that restored cleanup removed, or a path error instead of
  `NotFound(Terminal)` after it.
- **Root question:** How does an E2B read report a state and a size that it
  observed in one storage state?
- **Options:**
  - **A.** Change nothing. One false `Ready` result, or a path error, can
    follow restored cleanup. Effort: Small.
  - **B.** Return `NotFound(Terminal)` when a record exists and the
    transcript is missing. Keep the empty `Ready` result for a terminal
    without a record. Effort: Small.
    - Cost: it misses the case where cleanup unlinks the record first.
    - `resolve_state` must also report whether a record exists. Its second
      caller is `inspect` (`terminals.rs:169-178`).
  - **C.** After a missing transcript, list the processes and resolve the
    state again before the read returns. Return `NotFound(Terminal)` when
    the terminal is gone. Keep the empty `Ready` result when it is still
    live, as for a new terminal. Effort: Medium, because restored cleanup
    must also confirm each kill.
    - Restored cleanup sends a kill to every terminal before it removes any
      file (`crates/sandbox-e2b/src/backend/terminal_operations.rs:23-40`).
      But `kill` sends one `SendSignal` request and does not wait for the
      process to exit (`crates/sandbox-e2b/src/process/connect.rs:204-216`),
      and cleanup then removes the files at once.
    - So the second list hides a removed terminal only if envd drops a killed
      process from its list before cleanup removes the files. Nobody checked
      that. C must check it first, or restored cleanup must wait until each
      killed terminal leaves the list before it removes files.
    - Cost: two more calls, only on the missing-transcript path.
  - **D.** Add one lock for the record read, the transcript read, and
    restored cleanup. Effort: Large.
    - The lock must be on `/var/lib/sandbox-e2b`, because a lock inside the
      terminal directory cannot order the removal of that directory.
    - Cost: E2B reads the record and the transcript in separate envd calls.
      One lock then needs a new combined helper and a change of the cleanup
      script.
  - For B, C, and D, the fix must also settle two results:
    - Count only `NotFound(File)` as a missing transcript, as the record read
      does and as the contract sentence above asks. Change the fake of the
      new-terminal test to `NotFound(File)`, which the real reader returns
      for exit 44 (`regular_file.rs:122-124`).
    - Map the missing terminal root of a terminal read to
      `NotFound(Terminal)`, because only restored cleanup removes that
      directory after a create.
  - Put the new tests in
    `crates/sandbox-e2b/src/backend/_tests_/terminal_storage_race_tests.rs`,
    which has the helper `identity_record` at line 148.
    `terminal_wait_tests.rs` already has 298 of its 300 allowed lines.
- **Left out:**
  - A contract rule that restored cleanup must end before any terminal
    call: it adds a protocol requirement. The adapter could also still
    return a size that it did not observe.
  - Reading the transcript before the state: it fails the goal. A terminal
    that writes and exits between the two calls reads as `Exited` with a
    stale size.
  - An optional `total_size` in the shared output type: it fixes only the
    size, keeps the false `Ready`, and changes the interface of both
    adapters.
- **Wider fix:** C, with a confirmed kill. When restored cleanup removes
  files only after each killed terminal has left the process list, a second
  look after a missing transcript gives a true result for every removal
  order. Today cleanup does not wait for that, so C alone is not proven. D
  gets the same result with a lock, at a Large cost.
- **Previous examples:** The E2B rule dates from commit `c96c308` of
  2026-09-22. The Boat read copied it in commit `ef4f952` of 2026-11-28
  (`crates/sandbox-boat/src/backend/terminal_output.rs:91-108`), but the
  Boat read counts only `NotFound(File)` as a missing transcript.
- **Related:**
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same problem in the Boat read. The fixes are separate, because E2B
    has no storage lock. Neither item waits for the other.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    class, a 404 that names no resource and becomes a typed absence. That
    item covers the Boat control mapping. The E2B process mapping has its own
    `Terminal` default. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-read-waits-on-missing-transcript.md`:
    the same class on InstaBox. While a read waits, the shared read form
    there counts a missing transcript as zero bytes, as no output yet. E2B
    has its own helpers and no read form, so the fixes are separate. Neither
    item waits for the other.
- **Recommendation:** C, with a confirmed kill in restored cleanup. It
  answers from a second look at the terminal, covers both unlink orders, and
  keeps the new-terminal case.
- **Action:** fix after merge, apply C, because the problem is in E2B code
  outside the Boat work, and it needs a rare interleaving.
