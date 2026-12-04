# Terminal reads wait out a missing transcript

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-terminals-4o56`,
  review round 2: finding 7 and its finding check, with a new problem that
  the check found in the same helper. The check lowered the severity from
  Medium to Low and added options D and E.
- **Location:**
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:171-177`
  (`terminal_transcript_size`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:180-204`
  (`terminal_identity`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:122-202`
  (`terminal_serve` and `terminal_supervise`, for option D),
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_wait_tests.rs`
  (`terminal_read_refuses_missing_and_nonregular_logs_with_a_present_record`),
  and the section Terminals of
  `docs/instabox-terminals-images-and-screens.md`.
- **Reason:** Only an outside removal of the transcript while the supervisor
  stays ready causes the delay, and the read still ends with the correct
  error.

- **Terms:**
  - **Transcript:** the root-owned file `<terminal ID>.log` that holds the
    output of one terminal. On InstaBox it is in
    `/data/.sandbox-instabox/terminals`.
  - **Supervisor:** the detached root Python process that owns the PTY and
    the transcript of one terminal (`terminal_supervise` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py`).
  - **Read form:** the shared trusted action `terminal-identity` with the
    argument `<offset>:<max_bytes>:<budget_ms>`. It also exports a
    transcript range, and the InstaBox output read uses it.
  - **Storage lock:** the `flock` on the parent directory of the terminal
    storage (`terminal_storage` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:59-89`).
  - **Restored cleanup:** the trusted action `terminal-restore-cleanup`,
    which removes all terminal state after a restore
    (`terminal_restore_cleanup` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:77-105`).
  - **Tag prefix:** the configured prefix of the process tag of each
    supervisor. The tag is the prefix followed by the terminal ID
    (`terminal_tag` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/terminal_record.rs:128-130`).
    InstaBox takes the prefix from `InstaboxRuntimeConventions`, with the
    default `sandbox-terminal-`
    (`crates/sandbox-instabox/src/runtime_conventions.rs:37`).
  - **Bundle flag:** an optional field of the bundle, the digest-checked
    JSON request of one attempt (`Bundle` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:127-172`).
    A bundle flag turns on one adapter rule in the shared helpers. The only
    one today is `terminal_controller_ancestor`, which
    `Bundle::with_terminal_controller_ancestor` sets and `terminal_storage`
    reads (`terminal_storage.py:64`).
  - **Real-UID test:** a test under
    `crates/sandbox-runtime-assets/tests/trusted_runtime/` that runs the
    trusted helpers as root and as real accounts through passwordless `sudo`
    (`root_python` in `fixture.rs:196-209`).
- **Background:**
  - The supervisor creates the transcript with `O_CREAT` and `O_EXCL` under
    the exclusive storage lock, before it publishes the identity record
    (`terminal.py:159-176`). Then it writes only to that open descriptor
    (`terminal_record_transcript`, `terminal.py:77-95`). It never opens the
    path again, so a removed transcript never comes back.
  - The loader turns the budget of the read form into a local cutoff
    (`terminal_arguments` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:34-46`).
    The budget is 0 to 30,000 milliseconds, and 0 gives one check. The
    InstaBox read sends the time left until the end of the requested wait
    (`Attempt::prepare_terminal_read` in
    `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`).
  - Each poll of `terminal_identity` takes the shared storage lock, reads
    the record, and resolves the state. Then it measures the transcript with
    `terminal_transcript_size`, which returns 0 when the file is missing.
  - While the state is `ready`, time remains, and the size is at most the
    offset, the helper releases the lock. Then it sleeps for 0.25 seconds,
    or for the time left when that is shorter.
  - Otherwise the helper opens the transcript under the lock, prints the
    record, and exports the range from the open descriptor. When that final
    open finds no file, `terminal_dispatch` exits 44
    (`terminal_control.py:237-238`).
  - The InstaBox read maps exit 44 with empty stdout to `NotFound` for the
    terminal (`read_range` in
    `crates/sandbox-instabox/src/terminal/transcript.rs`).
  - The section Terminals of `docs/instabox-terminals-images-and-screens.md`
    says: "A read whose transcript is gone fails with `NotFound` for the
    terminal, in every terminal state." It also says that a read exec holds
    one slot of the shared request pool for up to the wait, at most 30
    seconds.
  - Only events outside the product leave a record without its transcript
    while the supervisor stays ready:
    - A root process outside the adapter removes the transcript.
    - Restored cleanup stops partway while a supervisor of another tag
      prefix runs. Restored cleanup stops only the supervisors of its own
      tag prefix (`terminal_cleanup.py:78-99`). It removes the storage
      entries in `os.listdir` order (`terminal_remove_entry` in
      `terminal_storage.py:151-174`). So an error can leave a record without
      its transcript.
  - Inspection reads only the record and the supervisor, so it reports
    `Ready` for such a terminal. Input sends its bytes through the control
    socket of the supervisor, not through the transcript, so it still
    reaches the shell (`terminal_input` in `terminal_control.py:140-163`).
- **Problem:**
  - While the terminal is ready, the read form counts a missing transcript
    as zero bytes. So it waits until its budget ends, and only then does the
    final open report `NotFound` for the terminal.
  - A probe of 4 December 2026 ran the helper in memory with a virtual clock
    and a 30-second budget. It recorded 120 sleeps over 30 seconds of
    virtual time before the missing-file error.
  - In the same state, inspection reports `Ready` and input reaches the
    shell, but every read fails with `NotFound` for the terminal. No doc
    states this split.
- **Impact if no action:**
  - The caller waits up to the full requested wait, at most 30 seconds, for
    a failure that the helper can report at once. The read exec holds one
    slot of the shared request pool for that time. The harm is small: the
    read still ends with the correct error, and a read of an idle terminal
    holds its slot just as long.
  - A consumer that drops the terminal after that error leaves its shell
    running, because the terminal still looks ready to the other calls.
- **Root question:** How can a waiting read end once its result is settled,
  so that the wait and the final open judge the transcript by one rule?
- **Options:**
  - **A.** Return the missing-file error at the size lookup. Effort: Small.
    - `terminal_transcript_size` raises `FileNotFoundError` when the file is
      missing, so the read exits 44 at once.
    - Cost: the wait still measures the file by name, and the final open
      opens it by name. So the two looks can drift apart again.
  - **B.** Open the checked transcript on each poll, measure the open file
    with `fstat`, and export from that file when the read can finish.
    Effort: Small.
    - Open the file under the storage lock in each poll, with the flags of
      the final open of today. A missing file then exits 44 at once through
      `terminal_dispatch`.
    - Check that the open file is regular, and exit 46 when it is not, as
      `terminal_transcript_size` does today.
    - Close the descriptor before each sleep. Keep the descriptor of the
      last poll for the export.
    - Cost: one more open in each poll of the wait.
    - B leaves the split between reads and the other calls. A fix that
      applies B alone records that split in its own follow-up item before it
      deletes this item.
  - **C.** Keep one file open through the wait. Under the lock, check its
    name and identity again before the export. Effort: Medium.
    - Cost: the helper keeps the file open longer, and C needs more removal
      tests.
  - **D.** Behind a bundle flag that only InstaBox sets, the supervisor
    checks that its transcript name still names its open file. When it does
    not, the supervisor ends the terminal without marking its capture
    complete, so the terminal reports `Failed`. Effort: Medium.
    - InstaBox already sets one such flag, `terminal_controller_ancestor`,
      through `Bundle::with_terminal_controller_ancestor` in
      `Attempt::prepare` (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs`).
      So Boat keeps its behaviour.
    - A supervisor that ends without a complete capture on the same boot
      reports `failed` (`terminal_report_state` in
      `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_identity.py:69-73`).
    - The other options keep a rule that no doc requires: a terminal stays
      ready for inspection and input after its transcript is gone. D drops
      that rule. So D also closes the split: inspection reports `Failed`,
      input refuses, and a read ends.
    - Cost: a new check in the shared supervisor loop, and new real-UID
      tests. A read still waits until the supervisor sees the loss. So D
      needs the rule of A or B too, for the missing-file test case below, as
      E does.
  - **E.** Wake the wait with inotify on the transcript and with the pidfd
    of the supervisor, instead of a 0.25-second timer. Effort: Medium.
    - Cost: E changes when the wait wakes, not how it judges a missing file.
      So E needs the rule of A or B too.
    - The Python standard library has no inotify API, so the helper needs
      `ctypes` calls. The supervisor already uses `ctypes` for `prctl`.
  - Each option needs these tests in
    `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_wait_tests.rs`:
    - The missing-file case of
      `terminal_read_refuses_missing_and_nonregular_logs_with_a_present_record`
      runs today with the argument `0:4:0`, a zero budget. Give it a
      positive budget, for example `0:4:30000`, with the `NO_SLEEP` hook.
    - `NO_SLEEP` makes `time.sleep` exit 89. So the case fails while the
      helper waits, and it passes when the helper exits 44 at once.
    - A, B, and C pass this case alone. D and E do not end the wait by
      themselves, so each of them passes it only together with the rule of A
      or B.
    - Keep `terminal_read_returns_bytes_appended_during_the_wait` passing.
      It appends bytes to the same transcript during the wait.
    - Keep `terminal_read_retains_the_log_opened_before_unlock` passing. It
      replaces the transcript after the lock ends, and the read must still
      export the file that it opened under the lock.
    - Under D, add a real-UID case in which the supervisor sees a removed
      transcript and the terminal then reports `Failed`.
- **Left out:** Polling on while the file is missing. The supervisor never
  opens the path again, so the file cannot come back, and the wait only
  delays the error.
- **Wider fix:** B. The wait can go on only after the helper opens an
  existing regular file, so the wait and the final open use one rule.
- **Previous examples:**
  - Before commit `384f9bc` of branch `calummoore/instabox-terminals-4o56`,
    the InstaBox read treated a missing transcript as no output yet. That
    commit made the final open report `NotFound` for the terminal, but the
    wait kept the old rule.
  - `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md`: the
    E2B read reports an empty `Ready` result for a missing transcript.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the Boat read copied that E2B rule.
- **Related:**
  - `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md`: the
    same class in E2B, a missing transcript read as no output yet. E2B has
    its own helpers and no read form, so the fixes are separate. Neither
    item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same helper. Its option C moves the Boat read to the read form with
    a zero budget, which never waits. B here changes how each poll measures
    the transcript, and a zero budget still gives one check. Neither item
    waits for the other.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    same helper action and the same storage lock. That item gives a lock
    timeout its own exit code on both adapters. The changes do not conflict.
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: a
    weaker link, the same read exec and the same wait. The InstaBox read
    sends the time left until the wait end as the budget of the read form
    (`Attempt::prepare_terminal_read`), and the loader turns it into the
    cutoff of the wait (`terminal_arguments`). Option E there ends that wait
    earlier, for example with a smaller budget. B here changes how each poll
    of the same wait loop judges the transcript. The changes do not
    conflict. Neither item waits for the other.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: a weaker
    link, the same capture rule. Option D here relies on
    `terminal_report_state` and `terminal_capture_complete`
    (`terminal_identity.py:54-73`): a supervisor that ends without a complete
    capture on the same boot reports `failed`. That item changes how the
    supervisor marks a capture complete and how
    `terminal_capture_complete` reads the mark. Whichever change lands second
    keeps that rule. Neither item waits for the other.
  - `plans/follow-ups/instabox-large-terminal-read-misses-cutoff.md`: a
    weaker link, the same helper function, `terminal_identity`. Its option B
    lets the adapter ask that function for a shorter range, so that the
    export and its downloads fit the window. This item changes how the wait
    of the same function judges a missing transcript. The changes do not
    conflict. Neither item waits for the other.
- **Recommendation:** B. One open file decides the wait and gives the bytes,
  at Small cost. D best protects consumers, because it also closes the
  split, but it changes the shared supervisor.
- **Action:** fix after merge, apply B, because the delay is Low and Rare,
  and only an outside removal of the transcript causes it.
