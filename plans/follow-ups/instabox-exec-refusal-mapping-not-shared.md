# InstaBox call sites map a refused exec differently

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch `calummoore/instabox-terminals-4o56`,
  review round 2: the wider fix E of the finding check of finding 6, and the
  problem outside the scope that the same check found. The branch applied
  option B to the terminal output read. The options keep the letters of the
  finding and its check.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/budget.rs:42-52`
  (`Budget::classify`) and `:55-71` (`preparation_error`),
  `crates/sandbox-instabox/src/terminal/attempt.rs`
  (`TerminalAccess::prepare`, `TerminalAccess::run_helper`,
  `TerminalAccess::launch`, `step_error`, and `refused`),
  `crates/sandbox-instabox/src/terminal/input.rs:101-107` (`deliver`),
  `crates/sandbox-instabox/src/files/attempt.rs:32-43` (`prepare`),
  `crates/sandbox-instabox/src/files/read.rs:61-63` (`read_chunks`),
  `crates/sandbox-instabox/src/files/write.rs:63-66` and `:75-87`
  (`replace`),
  `crates/sandbox-instabox/src/process/execution.rs:85-97` (`prepare`),
  `crates/sandbox-instabox/src/backend/screens.rs:154-161` (`resize_result`),
  `crates/sandbox-instabox/src/backend/image_scrub.rs:124-175`
  (`run_helper`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:167-216`
  (`PortTokens::call`, with the exec mapping at `:198-202`),
  `crates/sandbox-instabox/tests/instabox_control/runtime_transport_tests.rs:63`,
  `crates/sandbox-instabox/tests/instabox_control/support/file_actions.rs:54`
  (`read`), and the section Processes And Files of
  `docs/instabox-runtime.md`.
- **Reason:** The fix changes the results of file and process calls, which
  the terminal work of the branch that found the problem does not change.

- **Terms:**
  - **Exec:** the InstaBox API call `POST /v1/machines/{id}/exec`, which
    runs one command in a machine.
  - **Confirmed refusal:** an exec reply that proves that the command never
    started. The transport returns it as `Error::ExecRefused` with its cause
    (`exec_error` in `crates/sandbox-instabox/src/transport/runtime_response.rs:19-27`).
  - **Attempt:** one trusted runtime call with a random ID. It runs a
    bootstrap exec, then helper execs and chunk transfers, under one
    deadline (`Attempt` in `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`).
  - **Step error:** the error of one attempt step, `StepError` in
    `crates/sandbox-instabox/src/trusted_runtime/budget.rs:10-25`. It is
    `Expired`, `Failed` with a transport error, or `Refused` with an exit
    code of the boundary helper.
  - **Boundary helper:** the InstaBox root Python check
    `crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py`. The
    bootstrap exec of each attempt runs it. It checks the access of the
    workload to the desktop, the profiles, and the credentials of the
    controller. It exits 60 to 70 when it refuses, and `Attempt::prepare`
    turns such an exit into `StepError::Refused`
    (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:96-103`).
- **Background:**
  - A confirmed refusal has a body that decodes as an InstaBox error. Its
    status is 400 to 404, `409 machine_not_running`, or `429 quota_exceeded`
    (`confirmed_mutation_rejection` in
    `crates/sandbox-instabox/src/control/acknowledgment.rs:24-34`). For 400
    to 404, every error code counts (`:29`). A 402 stays ambiguous
    (`exec_error`). The cause of a 404 is `Error::NotFound`, with no error
    code. The cause of a 400 is `Error::InvalidRequest`.
  - For the snapshot save, the adapter doc gives a `404` with an error
    envelope the meaning of a missing source sandbox, with no condition on
    the code (`docs/instabox-adapter.md:198-200`). The exec path
    `/v1/machines/{id}/exec` names only the machine, as the save path
    `/v1/machines/{id}/snapshots` does
    (`crates/sandbox-instabox/src/transport/runtime_route.rs:25`,
    `crates/sandbox-instabox/src/transport/request.rs:153-155`).
  - Every runtime call reads the machine first, and a 404 there gives
    `NotFound` for the sandbox (`check_runtime` in
    `crates/sandbox-instabox/src/backend/access_gate.rs:45-66`). So a call
    meets a refused exec with a 404 only after that read found the machine,
    for example when the machine goes away between the two requests.
  - `Budget::classify` checks each step result against the deadline of the
    attempt. At or after the deadline, it gives `StepError::Expired`. A
    confirmed refusal stays `StepError::Failed` also after the deadline, so
    it keeps its cause. Every mapping must keep this rule.
  - The terminal calls map a confirmed refusal by its cause, through
    `refused` in `crates/sandbox-instabox/src/terminal/attempt.rs`:
    - A 404 gives `NotFound` for the sandbox.
    - A 400 gives an internal error.
    - Every other cause gives `BackendUnavailable`.
  - These terminal steps use that mapping:
    - The bootstrap of each terminal call, in `TerminalAccess::prepare`.
    - Each helper exec, through `step_error`. Since a fix of 4 December 2026
      on branch `calummoore/instabox-terminals-4o56`, `TerminalAccess::helper`
      and the output read run their helper exec through one runner,
      `TerminalAccess::run_helper`.
    - The launch exec, in `TerminalAccess::launch`.
    - The input exec, in `deliver`
      (`crates/sandbox-instabox/src/terminal/input.rs:101-107`). Any other
      failure of that exec gives `DeliveryUnknown`, because the input may
      have reached the shell.
  - The file writer maps a refused writer exec in the same way. It first
    runs `reconcile-resolved` and `clean` (`replace` in
    `crates/sandbox-instabox/src/files/write.rs:75-87`). The test
    `provider_refusal_before_writer_start_keeps_its_error_even_when_cleanup_is_refused`
    (`crates/sandbox-instabox/tests/instabox_control/file_reconcile_tests.rs:149-194`)
    pins the results for 400, 401, 403, 404, 409, and 429.
  - File reads and writes prepare their attempt in `prepare`
    (`crates/sandbox-instabox/src/files/attempt.rs:17-44`). Process starts
    prepare it in `execution::prepare`
    (`crates/sandbox-instabox/src/process/execution.rs:51-99`). Both map a
    failed preparation with `preparation_error` (`budget.rs:55-71`):
    - `StepError::Refused`, `Failed` with `InvalidRequest`, and a confirmed
      refusal with the cause `InvalidRequest` give an internal error.
    - Every other step error gives `BackendUnavailable`. A refused bootstrap
      with a 404 is one of them.
  - The file read maps every failure of its `read` exec to
    `BackendUnavailable` (`read_chunks` in
    `crates/sandbox-instabox/src/files/read.rs:61-63`). A refusal with a 404
    or a 400 is one of them.
  - The file write maps every failure of its assemble step to
    `BackendUnavailable`, after its resolved cleanup (`replace` in
    `files/write.rs:63-66`).
  - After a process stream starts, a refused step ends the stream with
    `ProcessStreamOutcome::TransportFailure` (`LaunchLease::step_failure`
    in `crates/sandbox-instabox/src/process/launch.rs:42-52`). Collected and
    read-only runs turn that outcome into `BackendUnavailable`
    (`crates/sandbox-instabox/src/process/collected.rs:67-69` and
    `:127-130`). The shared outcome type has no value for a missing
    sandbox.
  - The screen resize also reads the private launch result of the stream.
    A step error before `release`, or a refusal of `release` that InstaBox
    confirms, goes through `preparation_error` too
    (`crates/sandbox-instabox/src/backend/screens.rs:154-161`).
  - No doc states the result of a refused exec with a 404. The section
    Processes And Files of `docs/instabox-runtime.md` says only that the
    `429 quota_exceeded` of a full request pool gives retryable
    unavailability.
  - The tests of today:
    - `full_quota_and_machine_not_running_after_the_gate_map_to_backend_unavailability`
      (`crates/sandbox-instabox/tests/instabox_control/runtime_transport_tests.rs:63-84`)
      refuses the bootstrap exec of a process start with
      `429 quota_exceeded` and with `409 machine_not_running`. It expects
      `BackendUnavailable` and one `abandon`.
    - That test replaces the next exec reply through `Fixture::reply_once`
      (`crates/sandbox-instabox/tests/instabox_control/support/fixture.rs:119-128`).
      The next exec of a call is its bootstrap.
    - `Fixture::reply_to_exec` (`support/fixture.rs:146-161`) replaces the
      reply of one named exec action.
      `crates/sandbox-instabox/tests/instabox_control/screen_resize_launch_tests.rs:29`
      and `:71` use it to refuse the `supervise` exec and the `release` exec
      of a screen resize, for example with `429 quota_exceeded`.
    - `provider_refusal_before_writer_start_keeps_its_error_even_when_cleanup_is_refused`
      sends each of its refusals, `404 not_found` included
      (`file_reconcile_tests.rs:154`), to the writer exec and to the cleanup
      execs `reconcile-resolved` and `clean`. It sets them through the fields
      `files.write_refusal` and `files.cleanup_refusal` of the fake server.
    - No test sends a 404 to the bootstrap exec, the `read` exec, or the
      assemble exec of a file call, or to any exec of a process call.
    - `terminal_provider_absence_during_identity_is_not_record_absence`
      (`crates/sandbox-instabox/tests/instabox_control/terminal_state_tests.rs`)
      pins the terminal results for inspection and for the output read.
  - Two more exec call sites keep their own mapping. They came from the
    image-preparation and port-ingress branches, which were open when this
    item was written. Merge commits `0033763` (#36) and `5434e11` (#35)
    merged those branches:
    - `run_helper` in
      `crates/sandbox-instabox/src/backend/image_scrub.rs:124-175` maps
      every exec error to the failure that its caller passes,
      `ImageScrubFailed` or `ImageSizeUnavailable`.
    - `PortTokens::call` in
      `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:167-216`
      maps every exec error except `InvalidRequest` to its unavailable error
      (`:198-202`), which port ingress returns as `BackendUnavailable`. A
      confirmed refusal is one of them.
- **Problem:** The adapter reads every exec reply of 404 with an InstaBox
  error envelope as a confirmed refusal with the cause `NotFound`, whatever
  its error code. The file writer exec and every terminal exec report it as
  `NotFound` for the sandbox. File reads, the bootstrap and assemble steps of
  file writes, process starts, the screen resize, and port ingress report
  the same reply as retryable `BackendUnavailable`. The image scrub reports
  its own failure. No doc states which result is correct.
- **Impact if no action:** The same provider reply gives two different
  errors, so a caller cannot rely on either. When the machine is gone, a
  file or process caller retries, and only the machine read of the retry
  reports the missing sandbox. Each call site keeps its own mapping, so a new
  call site can choose another result, as the terminal output read did in
  commit `384f9bc`.
- **Root question:** How does every InstaBox exec call site turn a confirmed
  refusal into the same interface error, from one place?
- **Options:**
  - **B.** Keep only the terminal fix of 4 December 2026. Effort: Small.
    - `TerminalAccess::helper` and the output read share one runner,
      `TerminalAccess::run_helper`, which maps a refused exec through
      `step_error`. The output read keeps its attempt for the later
      download.
    - The file and process call sites keep their own results.
    - Cost: the split of the Problem stays, and no doc states it. Each new
      exec call site still chooses its own mapping.
  - **D.** Make `read` in `crates/sandbox-instabox/src/terminal/record.rs`
    the one identity resolution for inspection and for the output read, with
    an optional read range. Effort: Medium.
    - It hands the attempt, its cleanup guard, and the export header to the
      output read. So the download keeps the attempt, and the read keeps
      one helper exec.
    - Cost: it changes only the two terminal identity readers. The file and
      process split stays.
  - **E.** Give every exec call site one mapping from a failed runtime step
    to the interface error, for example in
    `crates/sandbox-instabox/src/trusted_runtime/budget.rs`. Effort: Medium.
    - Merge `refused` and `step_error` of
      `crates/sandbox-instabox/src/terminal/attempt.rs` with
      `preparation_error` into one function.
    - The function gives `NotFound` for the sandbox for a confirmed refusal
      with a 404, whatever its error code. E does not require the code
      `not_found`. It keeps the rule of the terminal and writer mappings of
      today, and the rule of the snapshot save in
      `docs/instabox-adapter.md:198-200`, because the exec path names only
      the machine.
    - It gives an internal error for `StepError::Refused`, for `Failed` with
      `InvalidRequest`, and for a confirmed refusal with a 400.
    - It gives `BackendUnavailable` for every other step error.
    - Use it at each exec call site:
      - the terminal module
      - `prepare` of the file routes, and `read_chunks`
      - the assemble step and the writer exec of `replace`
      - `execution::prepare` of the process routes
      - the launch result of the screen resize (`resize_result`), which maps
        a step error before `release`, or a refusal of `release`, with
        `preparation_error` today
      - `run_helper` of the image scrub
      - `PortTokens::call` of port ingress
    - Keep the cleanup steps of each call site. The writer still runs
      `reconcile-resolved` and `clean` before it returns.
    - Where a step may have run, use the function only for a confirmed
      refusal. Input keeps `DeliveryUnknown` for any other failure after
      dispatch (`deliver`). The writer keeps its reconciliation for any other
      failure (`replace`).
    - Keep the rule of `Budget::classify` that a confirmed refusal keeps its
      cause after the deadline.
    - Keep `StepError::Expired` as `ProcessStreamOutcome::DeadlineExpired` in
      `execution::prepare` and `LaunchLease::step_failure`. Keep
      `TransportFailure` after a process stream starts, because the shared
      outcome type has no value for a missing sandbox.
    - Add the rule to the section Processes And Files of
      `docs/instabox-runtime.md`. A confirmed exec refusal with a 404 gives
      `NotFound` for the sandbox in every runtime call.
    - Tests:
      - Add `404 not_found` and `400 bad_request` to
        `full_quota_and_machine_not_running_after_the_gate_map_to_backend_unavailability`.
        The 404 expects `NotFound` for the sandbox, and the 400 expects an
        internal error.
      - Add the same bootstrap cases for a file read and a file write,
        through `Fixture::reply_once`.
      - Give the fake `read` action
        (`crates/sandbox-instabox/tests/instabox_control/support/file_actions.rs:54`)
        a refusal field, as `files.write_refusal` does at `:137-139`. Test a
        refused `read` exec with it.
      - Refuse the `supervise` exec and the `release` exec of a screen resize
        with `404 not_found` through `Fixture::reply_to_exec`, beside the
        cases of `screen_resize_reports_supervisor_failures_before_release`
        and `screen_resize_reports_confirmed_release_quota_refusal`. Each
        expects `NotFound` for the sandbox.
    - Cost:
      - File reads, file writes, and process starts give new results for a
        refused exec with a 404. The file read and the assemble step also
        give an internal error for a refused exec with a 400.
      - E gives an internal error for `StepError::Failed` with
        `InvalidRequest` at every exec call site. Today `step_error` of the
        terminal module, the `read` exec of a file read, and the assemble
        step of a file write give `BackendUnavailable` for it. Local causes
        exist: an invalid launch tag (`prepare_terminal_launch` in
        `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`),
        a command or stdin over the exec limits (`ExecCommand::new` in
        `crates/sandbox-instabox/src/transport/runtime.rs:45-53`), and an
        invalid controller layout (`checked_layout` in
        `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:270-275`).
      - A 404 that InstaBox sends for another reason than a missing machine
        then reports a missing sandbox in every runtime call. A caller that
        drops its record on that error can lose track of a live sandbox.
        `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`
        records the same risk on Boat.
      - A screen resize whose step before `release`, or whose `release`,
        InstaBox refuses with a confirmed 404 gives `NotFound` for the
        sandbox, not retryable `BackendUnavailable`.
      - The image scrub gives `NotFound` for the sandbox for a confirmed 404,
        not `ImageScrubFailed` or `ImageSizeUnavailable`. Port ingress gives
        it for a refused token-helper exec, not `BackendUnavailable`.
  - The options keep the letters of their source. The letters A and C named
    the first two approaches under **Left out**.
- **Left out:**
  - A copy of the terminal mapping at each call site. Each call site then
    keeps its own copy, so a new call site can miss it again, as the output
    read did in commit `384f9bc`.
  - A typed refusal result in the shared transport. The transport already
    gives each caller a confirmed refusal with its cause, as
    `Error::ExecRefused`. The split is in the callers.
  - A retryable result for a refused output-read exec while inspection gives
    `NotFound` for the sandbox. The section Terminal Identity And Delivery of
    `docs/sandbox-terminal-screen-contract.md` says: "Inspection and output
    reads must share the same record-aware identity resolution."
  - A `NotFound` result only for the error code `not_found`. No doc names
    the code of an exec 404, and the save rule of
    `docs/instabox-adapter.md:198-200` puts no condition on the code. The
    transport also drops the code today, so the rule needs a change in
    `exec_error`. If a provider doc later names the exec 404 codes, the one
    function of E is the one place to narrow the rule.
  - A test for the class. B, D, and E are structural, and a test pins only
    the call sites that it names.
- **Wider fix:** E. One function then decides the result of a confirmed
  refusal for every exec call site, also for a new one.
- **Previous examples:**
  - Commit `384f9bc` of branch `calummoore/instabox-terminals-4o56` put the
    identity check and the export of the terminal output read in one helper
    exec. It mapped every failure of that exec to `BackendUnavailable`, so a
    confirmed 404 gave a retryable result. Before that commit, both execs of
    the read went through `step_error`. The fix of 4 December 2026 restored
    the mapping through `TerminalAccess::run_helper`.
  - Boat maps the `NotFound` of its transport to `NotFound` for the sandbox
    in one function, `TerminalAccess::step_error`
    (`crates/sandbox-boat/src/runtime/configured/terminals.rs:228-235`). Its
    attempt preparation, its helper runs, its launch, and the `read` run of
    its transcript export use it. Three Boat terminal steps skip it:
    - A failed `terminal-input` run gives `DeliveryUnknown`
      (`terminals.rs:156-174`).
    - A failed input upload gives `BackendUnavailable` directly
      (`terminals.rs:152-155`).
    - A failed chunk download of the transcript export gives
      `BackendUnavailable` directly
      (`crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:67-70`).
- **Related:**
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: the
    same code. Both items change the shared runner
    `TerminalAccess::run_helper`. E here keeps `Budget::classify` as it is,
    and only adds its one mapping next to it. Option B there moves the
    deadline check of `Budget::classify` to a later reply limit. That change
    must keep the rule that a confirmed refusal keeps its cause after the
    deadline, because the mapping of E here depends on it. Neither item
    waits for the other.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    same terminal functions. E here changes how `deliver`, `record::read`,
    `read_range`, `close`, `TerminalAccess::initialize`, and `clean_restored`
    map a refused exec. Option A there changes how the same functions map a
    helper exit: it adds an exit code for a storage-lock timeout. The
    changes do not conflict. Neither item waits for the other.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    risk on Boat, a 404 read as a missing sandbox. E here reads every
    confirmed exec refusal with a 404 as a missing sandbox, in every
    InstaBox runtime call. Option B there keeps that reading on Boat only for
    routes whose path names only the sandbox, and the exec path names only
    the machine. The adapters have separate mappings, so the fixes are
    separate. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    a weaker link. A bullet of its option C repeats the previous example of
    commit `384f9bc` here as a warning for the Boat read. Its Boat mapping of
    a failed step stays separate from the InstaBox mapping of E here.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same code. Its option E replaces the separate `ExecRefused` check of the
    writer with a dispatch step that must keep the results by cause of the
    writer. If E here lands first, that step uses the one mapping. Neither
    item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a weaker
    link. Its options A and B copy the results by cause of the InstaBox
    writer to Boat. If E here lands first, copy the one mapping instead.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-result-exit-code-public.md`: the same
    call sites. Under its option C, each exec gets one typed outcome. A
    confirmed refusal can be one more variant of that outcome, which the
    mapping of E here then matches. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`:
    the same function, `PortTokens::call`
    (`crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:198-202`).
    E here changes the result of a confirmed refusal of the token-helper
    exec, and the answer there states the results of port ingress. If E
    lands first, that answer states the result of E. Neither item waits for
    the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: the same
    function, `run_helper` of the InstaBox scrub
    (`crates/sandbox-instabox/src/backend/image_scrub.rs:124-175`). E here
    changes its exec mapping, and option C there replaces the function with
    a shared step runner that takes the failure error. Whichever change
    lands second keeps the other. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: a weaker
    link, the same mapping. Its option A copies the InstaBox resize result to
    Boat, and that result maps a launch failure with `preparation_error`
    (`crates/sandbox-instabox/src/backend/screens.rs:154-161`), which E here
    merges into one mapping. If E lands first, Boat copies the one mapping.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-file-reads-wake-paused-machine.md`: the same
    function, `prepare` in `crates/sandbox-instabox/src/files/attempt.rs`.
    Option B there gives it an access policy parameter, and E here changes
    its error mapping (`:32-43`). The changes do not conflict. Neither item
    waits for the other.
- **Recommendation:** E. One function gives every exec call site the same
  result for a confirmed refusal, so a new call site cannot drift again.
- **Action:** fix after merge, apply E, because E changes file and process
  results outside the terminal work of the branch that found the problem.
