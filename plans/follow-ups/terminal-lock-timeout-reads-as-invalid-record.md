# Terminal lock timeouts read as invalid records

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-terminals-4o56`,
  review round 2: a new problem that the finding check of finding 7 found.
  Updated on the same day, from the same branch. The file got a neutral name
  in place of `instabox-terminal-lock-timeout-reads-as-invalid-record.md`,
  and it took in the Boat lock-timeout part of
  `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`. An
  orchestrator call of 4 December 2026 chose one owner for both adapters,
  because the helper exit code and the mapping of both adapters must land in
  one change. Updated 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 1, finding 3:
  the InstaBox lines that the branch moved, and the fake reply fields
  without `init_reply`, which the branch removed with the `terminal-init`
  helper call of create and recovery.
- **Location:**
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:46-56`
  (`terminal_storage_lock`) and `:59-89` (`terminal_storage`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:140-163`
  (`terminal_input`) and `:229-240` (`terminal_dispatch`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:77-105`
  (`terminal_restore_cleanup`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/exit_codes.rs`,
  `crates/sandbox-instabox/src/terminal/record.rs:54-62` (`read`),
  `crates/sandbox-instabox/src/terminal/transcript.rs` (`read_range`),
  `crates/sandbox-instabox/src/terminal/input.rs:108-120` (`deliver`),
  `crates/sandbox-instabox/src/terminal/operations.rs:58-68` (`close`) and
  `:72-95` (`clean_restored`),
  `crates/sandbox-boat/src/backend/terminal_record.rs:58-78` (`read`),
  `crates/sandbox-boat/src/runtime/configured/terminals.rs:158-174`
  (`TerminalAccess::input`),
  `crates/sandbox-boat/src/backend/terminal_operations.rs:81-92` (`close`)
  and `:95-118` (`clean_restored`), and
  `crates/sandbox-boat/src/backend/terminals.rs:172-182` (`initialize`).
- **Reason:** The fix changes the shared helpers and the terminal calls of
  both adapters in one change, and the Boat calls are outside the InstaBox
  terminal work of the branch that found the problem.

- **Terms:**
  - **Storage lock:** the `flock` that `terminal_storage` takes on the state
    root, which is the parent directory of the terminal storage directory
    `terminals`: `/data/.sandbox-instabox` on InstaBox and
    `/var/lib/sandbox-boat` on Boat (`terminal_storage.py:65-71`). The lock is
    not on `terminals` itself. The supervisor start and restored cleanup take
    it exclusive. The other terminal actions take it shared.
  - **Supervisor:** the detached root Python process that owns the PTY, the
    transcript, and the control socket of one terminal (`terminal_supervise`
    in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:143-202`).
    Both adapters start the same supervisor.
  - **Tag prefix:** the configured prefix of the process tag of each
    supervisor. The tag is the prefix followed by the terminal ID
    (`terminal_tag` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/terminal_record.rs:128-130`).
    The default is `sandbox-terminal-` on both adapters
    (`crates/sandbox-instabox/src/runtime_conventions.rs:37`,
    `crates/sandbox-boat/src/runtime_conventions.rs:33`).
  - **Restored cleanup:** the trusted action `terminal-restore-cleanup`,
    which removes all terminal state after a restore
    (`terminal_restore_cleanup` in `terminal_cleanup.py:77-105`).
  - **Read form:** the shared action `terminal-identity` with the argument
    `<offset>:<max_bytes>:<budget_ms>`, which also exports a transcript
    range. The InstaBox output read uses it. Boat does not use it today.
  - **Boundary helper:** the InstaBox root Python check
    `crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py`. The
    bootstrap exec of each InstaBox attempt runs it. It checks the access of
    the workload to the desktop, the profiles, and the credentials of the
    controller, and it exits 60 to 70 when it refuses (`boundary.py:14-24`).
  - **Real-UID test:** a test under
    `crates/sandbox-runtime-assets/tests/trusted_runtime/` that runs the
    trusted helpers as root and as real accounts through passwordless `sudo`
    (`root_python` in `fixture.rs:196-209`).
- **Background:**
  - `terminal_storage_lock` tries the lock every 10 milliseconds. After 2
    seconds, it raises a plain `TimeoutError` (`terminal_storage.py:46-56`).
  - `terminal_dispatch` maps `FileNotFoundError` to exit 44. It maps every
    other `OSError` except `ELOOP` and `ENOTDIR` to exit 49
    (`terminal_control.py:229-240`). `TimeoutError` is an `OSError` with no
    `errno`, so a lock timeout exits 49.
  - The loader also maps every other exception to exit 49, for example the
    `ValueError` of an invalid or conflicting record
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:139-145`).
    So exit 49 stands for a record fault and for a lock timeout alike.
  - `terminal_input` handles a `TimeoutError` first. It exits 50 when bytes
    may have reached the shell, and 53 when its input cutoff has passed.
    Otherwise it raises the error again, so a lock timeout before the cutoff
    exits 49 (`terminal_control.py:140-163`).
  - Other waits raise a plain `TimeoutError` too:
    - the input cutoff, in `terminal_remaining` (`terminal_control.py:15-19`)
    - the supervisor wait of close and of restored cleanup, at most 2.75
      seconds, in `terminal_stop_supervisors` (`terminal_control.py:207-216`).
      It exits 49.
    - the drive-helper stop of restored cleanup, in
      `terminal_stop_drive_helpers` (`terminal_cleanup.py:50-58`, the raise at
      `:58`). It exits 49.
  - Restored cleanup holds the exclusive lock through all its steps. It
    stops the supervisors of its tag prefix and removes the storage. Then it
    unmounts `/drives/me`, stops the `sandbox-drive-*` helpers, and removes
    `/tmp/sandbox-drive` (`terminal_cleanup.py:77-105`). The supervisor wait
    can take 2.75 seconds, and the drive-helper stop alone can poll for about
    4 seconds. So a terminal call during restored cleanup can wait more than
    2 seconds for the lock.
  - A shared holder can also make an exclusive taker wait. Close waits for
    the supervisor under the shared lock, for at most 2.75 seconds
    (`terminal_close`, `terminal_control.py:219-226`). Input delivers its
    bytes under the shared lock, and its delivery window grows by 1 second
    for each MiB (`terminal_payload_deadline`, `terminal_control.py:22-24`).
    So restored cleanup itself can time out, and so can the supervisor start
    of a create.
  - The supervisor start runs detached, so no adapter reads its exit. When
    it times out, it publishes no record, and create reports
    `BackendUnavailable` when its record poll ends (`create` in
    `crates/sandbox-instabox/src/terminal/create.rs:51-64` and in
    `crates/sandbox-boat/src/backend/terminals.rs:122-135`).
  - The terminal calls of both adapters give internal errors for exit 49:
    - The record read gives "InstaBox terminal identity record is invalid or
      conflicts", or the same Boat text, for exits 46 and 49 (`read` in
      `crates/sandbox-instabox/src/terminal/record.rs:54-62` and in
      `crates/sandbox-boat/src/backend/terminal_record.rs:58-78`).
      Inspection, input, create, and recovery read the record through it.
      The Boat output read also reads it in each poll
      (`crates/sandbox-boat/src/backend/terminal_output.rs:60`).
    - The InstaBox output read gives the same error for exits 46 and 49
      (`read_range` in `crates/sandbox-instabox/src/terminal/transcript.rs`).
    - Input delivery gives "InstaBox terminal input was refused", or the same
      Boat text, for exits 46 and 49 with empty stdout (`deliver` in
      `crates/sandbox-instabox/src/terminal/input.rs:108-120`,
      `TerminalAccess::input` in
      `crates/sandbox-boat/src/runtime/configured/terminals.rs:158-174`).
    - Close gives "InstaBox terminal close could not confirm the selector",
      or the same Boat text, for every result except a clean exit 0 and a
      normal exit 44 with empty stdout (`close` in
      `crates/sandbox-instabox/src/terminal/operations.rs:58-68` and in
      `crates/sandbox-boat/src/backend/terminal_operations.rs:81-92`).
    - The Boat storage setup of create and recovery gives an internal error
      for every result except a clean exit 0 (`initialize` in
      `crates/sandbox-boat/src/backend/terminals.rs:172-182`). InstaBox has
      no separate storage setup since 5 December 2026: its creation
      identity read creates terminal storage.
    - Restored cleanup gives an internal error for every result except a
      clean exit 0 (`clean_restored` in
      `crates/sandbox-instabox/src/terminal/operations.rs:72-95` and in
      `crates/sandbox-boat/src/backend/terminal_operations.rs:95-118`).
  - An exit that a call does not know gives other results. The record read
    and the InstaBox output read give `BackendUnavailable`. Input delivery
    gives `DeliveryUnknown` on both adapters. Close, the storage setup, and
    restored cleanup give their internal errors.
  - `exit_codes.rs` lists the shared exit codes 44 to 53. InstaBox also
    reads exits 60 to 70 of its boundary helper as a refusal
    (`Attempt::prepare` in
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:98-105`).
- **Problem:** A terminal helper that waits more than 2 seconds for the
  storage lock exits 49, the exit of a record fault. So on both adapters,
  the terminal read, inspection, input, close, create, recovery, and
  restored cleanup give internal errors for a busy sandbox, not
  `BackendUnavailable`.
- **Impact if no action:**
  - A lock timeout looks like a corrupt record or a refused operation, so a
    caller can treat a busy sandbox as broken.
  - For example, a create or a recovery during restored cleanup fails with
    an internal error. A retry after the cleanup succeeds: create starts the
    terminal, and recovery reports that no record exists. A read, an
    inspection, an input, or a close during restored cleanup also fails with
    an internal error. Restored cleanup removes the whole terminal storage
    (`terminal_cleanup.py:100-102`), so only a retry gets the true result,
    `NotFound` for the terminal.
- **Root question:** How does each terminal call of both adapters report a
  storage-lock timeout as an unavailable backend, while a real record fault
  stays an internal error?
- **Options:**
  - **A.** Give the storage-lock timeout its own exit code in the shared
    helpers. Map that code to `BackendUnavailable` in every terminal call of
    both adapters. Effort: Medium.
    - Raise a dedicated exception in `terminal_storage_lock`. In
      `terminal_dispatch`, map only that exception to the new exit code,
      before the `OSError` branch.
    - Catch only the lock timeout. The supervisor wait and the drive-helper
      stop keep exit 49.
    - In `terminal_input`, a lock timeout before the input cutoff gets the
      new code. After the cutoff, `terminal_input` keeps exit 53.
    - Add the code to
      `crates/sandbox-runtime-assets/src/trusted_runtime/exit_codes.rs`, with
      a value that no helper uses. Keep it outside 60 to 70, which InstaBox
      reads as a refusal of its boundary helper.
    - Map the code to `BackendUnavailable` at each of these call sites. Keep
      exits 46 and 49 for real record faults.
      - The record read: `read` in
        `crates/sandbox-instabox/src/terminal/record.rs:54-62` and `read` in
        `crates/sandbox-boat/src/backend/terminal_record.rs:58-78`. Inspection,
        input, create, recovery, and the Boat output read use it.
      - The InstaBox output read: `read_range` in
        `crates/sandbox-instabox/src/terminal/transcript.rs`. If option C of
        `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`
        lands first, the Boat output read also runs the read form. Then map
        the code in that Boat read path too.
      - Input delivery: `deliver` in
        `crates/sandbox-instabox/src/terminal/input.rs:108-120` and
        `TerminalAccess::input` in
        `crates/sandbox-boat/src/runtime/configured/terminals.rs:158-174`.
      - Close: `close` in
        `crates/sandbox-instabox/src/terminal/operations.rs:58-68` and `close`
        in `crates/sandbox-boat/src/backend/terminal_operations.rs:81-92`.
      - The Boat storage setup: `initialize` in
        `crates/sandbox-boat/src/backend/terminals.rs:172-182`.
      - Restored cleanup: `clean_restored` in
        `crates/sandbox-instabox/src/terminal/operations.rs:72-95` and
        `clean_restored` in
        `crates/sandbox-boat/src/backend/terminal_operations.rs:95-118`.
    - The detached supervisor start needs no new mapping, because no adapter
      reads its exit.
    - One shared exit code serves both adapters. Change the helpers and the
      mapping of both adapters in one change. Otherwise, the input call of an
      adapter without the mapping gives `DeliveryUnknown` for a lock timeout.
    - Tests:
      - A real-UID case holds the exclusive storage lock for more than 2
        seconds. It expects the new code from a read, an inspection, an
        input, and a close. A second case holds the shared lock for more than
        2 seconds and expects the new code from restored cleanup. The
        `SYNC_SLEEP` hook of
        `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_wait_tests.rs`
        shows how a test takes that lock: it opens the state root and calls
        `flock` on it.
      - An unconfirmed drive-helper stop still exits 49. The case that
        option A of
        `plans/follow-ups/boat-restored-cleanup-drive-exit-untested.md` adds
        checks it.
      - Fake-server cases answer each terminal action with the new code and
        expect `BackendUnavailable`, on both adapters. The InstaBox fake
        terminal routes have a reply field for each action:
        `identity_reply`, `input_reply`, `close_reply`, and `cleanup_reply`
        (`crates/sandbox-instabox/tests/instabox_control/support/terminal_routes.rs:28-49`).
        The Boat fake server has the same fields, and also `init_reply` for
        its storage setup, but no close reply (`Terminals` in
        `crates/sandbox-boat/tests/boat_control/support/terminal_routes.rs:19-32`).
        So its close case needs a new field.
    - Cost: the shared helpers and both adapters change together.
  - **B.** Keep exit 49 for a lock timeout, and map exit 49 to
    `BackendUnavailable` in the terminal calls of both adapters. Effort:
    Small.
    - Cost: a real record fault, an identity conflict, or a refused argument
      then looks retryable too. A caller retries a fault that never clears.
- **Left out:**
  - A longer lock wait, for example until the cutoff of the call. Only input
    and the read form get a budget argument today, so the other actions need
    new arguments. A wait that ends at the cutoff still needs its own exit to
    report the timeout.
  - Shorter lock holds. Option C of
    `plans/follow-ups/boat-drive-helper-stop-not-shared.md` moves the drive
    steps of restored cleanup out of the lock. Option A of
    `plans/follow-ups/boat-close-wait-misses-final-sync.md` releases the lock
    before the close wait. Each one shortens one holder, but the other
    holders stay. So a lock timeout stays possible, and it still needs its
    own result.
  - A retry in the adapter after exit 49. The retry cannot tell a lock
    timeout from a record fault, and it sends more provider requests.
  - Terminal actions without the storage lock. The lock orders a read
    against restored cleanup. So the state, the size, and the bytes of one
    read come from one check, as the section Terminals of
    `docs/instabox-terminals-images-and-screens.md` requires.
- **Wider fix:** A. One exit code for a lock timeout in both adapters, so
  that no caller can take a lock timeout for a record fault.
- **Previous examples:** `terminal_input` already gives the timeout of its
  input cutoff its own exit, 53. InstaBox maps it to `BackendUnavailable`
  (`deliver` in `crates/sandbox-instabox/src/terminal/input.rs:116-118`), and
  Boat does the same
  (`crates/sandbox-boat/src/runtime/configured/terminals.rs:167-170`).
- **Related:**
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same Boat read path. That item held the Boat part of this problem
    until 4 December 2026. Its option C moves the Boat output read to the
    read form, which also exits 49 on a lock timeout. Whichever change lands
    second maps the new code in the Boat read-form path. Neither item waits
    for the other.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: a lock
    timeout becomes one more cause of `BackendUnavailable`, on both adapters.
    Option A there names that cause in the doc comment. Neither item waits
    for the other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same close
    path and the same exception. The supervisor wait of close also raises a
    plain `TimeoutError`, and both adapters run the same close helper. The
    new code must catch only the lock timeout, so that the close wait keeps
    its result. Option A there also releases the lock before the close
    waits, so a close then holds the shared lock for a shorter time. Neither
    item waits for the other.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same cause.
    Restored cleanup stops the drive helpers while it holds the exclusive
    lock, and that stop alone can poll for about 4 seconds. Option C there
    moves the drive steps out of the lock, which shortens the longest hold.
    Neither item waits for the other.
  - `plans/follow-ups/boat-restored-cleanup-drive-exit-untested.md`: the same
    exception. The drive-helper stop raises a plain `TimeoutError`
    (`terminal_cleanup.py:58`), which must keep exit 49. The case of option A
    there checks for exit 49, so the new code here must not catch that
    exception. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-result-exit-code-public.md`: the same
    `exit_code` checks. Option A here adds an exit case to the raw checks of
    `read` (`record.rs:57`), `read_range` (`transcript.rs:62`), `deliver`
    (`input.rs:108`), and `close` (`operations.rs:61`). Option E there moves
    these reads to `confirmed_exit_code` or to a quiet-status accessor.
    Whichever change lands second writes the new case in the form of the
    other. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: a weaker
    link, the same terminal functions. Option E there changes how `deliver`,
    `read`, `read_range`, `close`, and `clean_restored` map a refused
    exec. Option A here changes how they map
    a helper exit. The changes do not conflict.
  - `plans/follow-ups/instabox-terminal-read-waits-on-missing-transcript.md`:
    the same helper action and the same storage lock. That item changes how
    each poll of the read form measures the transcript. The changes do not
    conflict.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: a weaker
    link, the same `terminal_storage`. That item removes the Boat
    `terminal-init` step, as the InstaBox change here did. Neither item waits
    for the other.
- **Recommendation:** A. It keeps exit 49 for real record faults, and it
  gives a busy sandbox a retryable result on both adapters.
- **Action:** fix after merge, apply A, because the fix changes the shared
  helpers and the terminal calls of both adapters in one change, outside the
  InstaBox terminal work of the branch that found the problem.
