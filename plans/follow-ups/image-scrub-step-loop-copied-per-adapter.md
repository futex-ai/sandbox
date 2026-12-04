# Image scrub step loop is copied per adapter

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, finding 10.
  This item holds the wider fix of its finding check, one shared step
  runner, which the final call split off. The Boat facts come from the
  finding checks of findings 9 and 10. Corrected the same day after a fresh
  check of the item.
- **Location:** `crates/sandbox-instabox/src/backend/image_scrub.rs:60-122`
  (`scrub_and_measure`) and `:124-175` (`run_helper`),
  `crates/sandbox-boat/src/backend/image_scrub.rs:34-78` (`scrub_and_measure`)
  and `:88-109` (`run_helper`),
  `crates/sandbox-boat/src/backend/image_phase.rs:84` (`idle_timeout`),
  `crates/sandbox-boat/src/backend/_tests_/image_scrub_tests.rs:35` and
  `:121`, `crates/sandbox-boat/tests/boat_control/image_scrub_tests.rs:69-74`,
  `crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:39-57`
  and `:77-110`,
  `crates/sandbox-boat/tests/boat_control/support/runtime_frames.rs:150`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:32-37`
  (`Step`), and `crates/sandbox-runtime-assets/Cargo.toml:9-16`
  (`[dependencies]`).
- **Reason:** The shared runner changes Boat and the shared assets crate
  beyond the image-preparation branch, and the tests of that branch already
  cover the scrub budget and the phase request timeouts of the InstaBox copy.

- **Terms:**
  - **Image phase:** the setup script or one verification command of an
    image preparation, which runs as a streamed workload process before the
    scrub.
  - **Step runner:** the loop in `scrub_and_measure` that runs each image
    scrub step under one deadline, checks the acknowledgment of each step,
    and then runs the measurement.
  - **Scrub budget:** one 300-second deadline, `SCRUB_TIMEOUT`, for every
    scrub step and the measurement of one preparation.
  - **Image idle timeout:** the `idle_timeout` of an image phase request,
    the time of silence after which the phase fails.
  - **Body stall limit:** `BODY_STALL`, the 35 seconds that the InstaBox
    runtime client waits for each body chunk of a stream before it ends the
    stream.
- **Background:**
  - Both adapters run the same loop:
    - InstaBox `scrub_and_measure` (`image_scrub.rs:60-122`) sets one
      deadline of 300 seconds and runs each step with `run_helper`
      (`:124-175`). `run_helper` opens the runtime, sends one exec with the
      remaining budget, and accepts the result only when the exit code is 0
      before the deadline (`:172`). The loop then requires `normal_stdout`
      to equal the acknowledgment of the step (`:105`), and to give a size
      after the measurement (`:119`). `normal_stdout`
      (`crates/sandbox-instabox/src/runtime/exec.rs:35-43`) gives the stdout
      only when the exec has no timeout, truncation, signal, invalid UTF-8,
      out-of-memory kill, or stderr.
    - Boat `scrub_and_measure`
      (`crates/sandbox-boat/src/backend/image_scrub.rs:34-78`) does the same
      with its own `run_helper` (`:88-109`). That function sends a trusted
      helper with the remaining budget through Boat's access gate. It
      returns the stdout only when the output is `normal` and the exit code
      is `Some(0)` before the deadline (`:102`).
    - The step lists differ. InstaBox adds the port-token removal, the
      port-agent check, and the swapfile step. Boat adds its token step.
    - The controller argument differs too. InstaBox takes the controller
      name from each runtime access, and Boat takes it from its fixed layout.
  - `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs` holds the
    shared parts: the `Step` type (`:32-37`), the shared steps,
    `root_command`, and `parse_size`. The loop itself is copied.
  - Boat's tests cannot fail on two budget regressions, as the finding checks
    of 4 December 2026 found:
    - The Boat image phase sets `idle_timeout: IMAGE_COMMAND_TIMEOUT`
      (`crates/sandbox-boat/src/backend/image_phase.rs:84`). An
      `idle_timeout` of 60 seconds passes every Boat test.
    - The unit test
      `scrub_runs_in_order_with_configured_names_and_returns_measured_size`
      (`crates/sandbox-boat/src/backend/_tests_/image_scrub_tests.rs:35`)
      completes every call at once. The budget test
      `helpers_use_the_remaining_budget_and_refuse_dispatch_after_expiry`
      (`:121`) passes its own deadline to `run_helper`. The TLS test
      `image_preparation_measures_after_verification_and_gates_every_helper`
      (`crates/sandbox-boat/tests/boat_control/image_scrub_tests.rs:22`)
      accepts any helper timeout up to 300 seconds (`:69-74`). So a fresh
      deadline for each step passes every Boat test.
  - Review round 2 of the image-preparation branch found the same gaps in
    InstaBox and fixed them on 4 December 2026:
    - The TLS test
      `image_setup_accepts_a_silent_attach_until_just_before_its_deadline`
      (`crates/sandbox-instabox/tests/instabox_control/image_prepare_tests.rs:121`)
      holds the streamed reply of the setup phase before its headers, with
      `stream_headers_hold`
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_state.rs:64`).
      It releases the reply just before 300 seconds on a paused clock. So it
      proves only the deadline and the idle timeout of the phase request.
    - After the headers, the body stall limit ends a silent body after 35
      seconds, unless InstaBox sends the `: ping` comment that its OpenAPI
      document promises every 15 seconds. The fake server sends no such
      ping, so no test covers a phase that is silent after its headers.
      `plans/follow-ups/instabox-quiet-stream-needs-provider-keepalive.md`
      records that gap.
    - A unit test with a sleeping wrapper transport, `DelayedTransport`
      (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_budget_tests.rs:59`),
      proves that the scrub steps share one budget
      (`image_scrub_subtracts_exec_time_from_each_later_step_and_measurement`,
      `:32`).
  - The Boat test support for a silent phase on a paused clock:
    - `with_virtual_time`
      (`crates/sandbox-boat/tests/boat_control/support/resumable_fixture.rs:39-43`)
      puts only the control transport on the fixed clock. Its runtime is an
      empty mock.
    - `with_virtual_time_and_idle_timeout` (`:45-57`) puts the runtime
      transport on the fixed clock too. Its `FixedClockTransport`
      (`:77-110`) holds the clock only until a request returns or an attach
      returns its stream. So a quiet stream body also needs a keeper that
      lives as long as the stream.
    - `Fault::HoldAfterPid`
      (`crates/sandbox-boat/tests/boat_control/support/runtime_state.rs:22`)
      keeps an attach reply open after its output, with no exit frame
      (`runtime_frames.rs:81` and `:139`). `RuntimeState::finish`
      (`runtime_state.rs:55`) holds the exit frames until the test releases
      them.
    - Each Boat runtime request keeps the 30-second control read timer, also
      while it waits for the response head, as
      `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`
      records. The fake attach reply sends a heartbeat only in the
      `AfterFinal` fault case (`runtime_frames.rs:150`). So a Boat phase that
      is silent for more than 30 seconds passes a test only when the fake
      reply sends heartbeats.
  - `sandbox-runtime-assets` has no direct `tokio` dependency today
    (`crates/sandbox-runtime-assets/Cargo.toml:9-16`). A shared runner that
    owns the deadline needs one.
  - The fix gets harder later. Each new adapter with image preparation adds
    a copy of the loop and of its budget tests.
- **Problem:** Boat and InstaBox each copy the loop that owns the scrub
  budget, the step order, the acknowledgment check, and the measurement.
  Each copy needs its own budget tests, and Boat's tests cannot fail when
  its image idle timeout or its scrub budget breaks.
- **Impact if no action:** A Boat regression can end a silent image phase
  after 60 seconds, or give each scrub step a fresh 300 seconds, and every
  test still passes.
- **Root question:** How do the image scrub steps of every adapter share one
  budget, one order, and one acknowledgment check, with one set of tests
  that can fail?
- **Options:**
  - **A.** Make the deadline an input of each `scrub_and_measure`, and test
    each adapter with a shorter deadline. Effort: Small.
    - Cost: the loop stays copied, and no test then covers the Boat image
      idle timeout.
  - **B.** Add the missing Boat tests only. Effort: Medium.
    - In the Boat fake server, a quiet attach reply sends heartbeats at an
      interval under the 30-second read timer.
    - A test on `with_virtual_time_and_idle_timeout`, with a keeper that
      lives as long as the stream, keeps an image phase silent after its
      output until just before 300 seconds. The test then releases the exit
      frames through `RuntimeState::finish`, and the preparation succeeds. An
      `idle_timeout` of 60 seconds fails the test.
    - A unit test with a delayed runtime proves that the Boat scrub steps
      share one budget, as
      `image_scrub_subtracts_exec_time_from_each_later_step_and_measurement`
      does for InstaBox.
    - Cost: the loop stays copied, and each new adapter needs its own copy
      of these tests. The heartbeat interval of the fake is a choice, because
      no doc gives the Boat interval.
  - **C.** One shared step runner for Boat and InstaBox. Effort: Medium.
    - The runner owns the deadline, the step order, the acknowledgment
      check, and the measurement. It lives in `sandbox-runtime-assets` beside
      `image::Step`, with a direct `tokio` dependency.
    - Each adapter gives the runner its step list and one async function of
      one shared type. The function takes the entry, the step arguments, the
      deadline, and the failure error. It returns the stdout of a normal
      exit with code 0 before the deadline, or an error.
    - Each adapter keeps its own result check in that function. InstaBox
      decodes `ExecResult` and needs exit code 0 and `normal_stdout`. Boat
      needs `output.normal` and `exit_code == Some(0)`. The function also
      adds the controller argument where the adapter needs it.
    - The runner compares the returned stdout with the acknowledgment of
      each step, and it parses the size from the stdout of the measurement.
    - Each adapter keeps a test of its own step list and of its result
      check. One unit test with a sleeping function covers the shared budget
      for both adapters.
    - The image phases are not scrub steps, so C also adds the silent Boat
      phase test of B.
    - Cost: it changes both adapters, the shared crate, and the tests that
      pin the step order of each adapter. An adapter-only step before the
      shared steps must fit the runner, such as the seal check of option F of
      `plans/follow-ups/instabox-login-startup-files-unverified.md`.
  - **D.** C, and one shared builder of the image phase request for both
    adapters. The builder owns the capture wrapper, the 300-second deadline,
    and the idle timeout, so the idle timeout lives in one place too. Effort:
    Large.
    - Cost: it changes the image phases of both adapters. Option D of
      `plans/follow-ups/boat-image-command-nul-reaches-provider.md` puts one
      validator of image commands in the interface crate, so D here and that
      open decision must choose one place for the phase rules.
- **Left out:**
  - Another test of one helper with a supplied deadline, as the Boat budget
    test is. It fails the goal, because it does not cross a step boundary, so
    a fresh deadline for each step still passes.
  - Hold the Boat attach reply before its headers, as the InstaBox test does.
    It fails the goal on Boat, because the 30-second read timer also covers
    the wait for the response head. So the held reply fails after 30
    seconds, also with the correct idle timeout of 300 seconds.
- **Wider fix:** C. One runner removes the copied scrub loop, so no adapter
  can reset the scrub budget or skip an acknowledgment check. D would also
  remove the copied phase rules, but it waits for the open decision of
  `plans/follow-ups/boat-image-command-nul-reaches-provider.md`.
- **Previous examples:**
  - Review round 2 of the image-preparation branch, on 4 December 2026,
    found that the InstaBox tests could not fail on a fresh deadline for each
    step.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md` records a
    budget error of the same kind in E2B: its image steps can outlive the
    time of the operation.
- **Related:**
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    kind of cause, image scrub logic copied per provider. Its option B moves
    the scrub file rules into one shared asset in `sandbox-runtime-assets`,
    where the runner of option C here also lives. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: its option
    F adds an InstaBox-only seal step before the shared steps, which the
    runner of option C here must allow. Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: option D
    here and its option D must choose one place for the rules of image
    commands. D here waits for that answer, and C does not.
  - `plans/follow-ups/instabox-quiet-stream-needs-provider-keepalive.md`: the
    same silent InstaBox image phase and the same test,
    `image_setup_accepts_a_silent_attach_until_just_before_its_deadline`.
    That test holds the reply before its headers. A test of a phase that is
    silent after its headers needs the fake pings of option B there. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-swapfile-scrub-zeroes-swap-header.md` and
    `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: weaker
    links, the same InstaBox step list and the same unit test
    `image_scrub_uses_gate_controller_and_configured_arguments_in_order`.
    Whichever change lands second keeps the steps of the other. Neither item
    waits for the other.
  - `plans/follow-ups/boat-image-size-counts-bind-mounts-twice.md`: a weaker
    link, the same Boat function, `scrub_and_measure`. Option C there passes
    explicit roots in its measurement call
    (`crates/sandbox-boat/src/backend/image_scrub.rs:68`), which the runner of
    option C here takes over. Option D there, its recommendation, changes the
    shared helper `image_measure` and the E2B `SIZE_COMMAND`, not the Boat
    call. Whichever change lands second keeps the measurement arguments of the
    other. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same Boat scrub tests. Its option D changes the text checks of
    the scrub command, and option C here changes the same tests. Neither item
    waits for the other.
  - `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`: a
    weaker link, the same Boat attach path. A Boat phase that is silent for
    more than 30 seconds meets the read timer of that item, so the silent
    phase test of option B here needs fake heartbeats. Neither item waits for
    the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
    and `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    weaker links, the same staging step, `image::STAGING`, which runs in the
    step list and on the scrub budget of the runner of option C here. Option D
    of the export item makes the staging step wait for a live export, and the
    wait spends the scrub budget. Option D of the write item changes which
    attempts the staging step removes. The runner changes only how the step
    runs. Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: a weaker
    link. Its option D adds a scrub step that cancels unstarted attempts, on
    the same budget and in the same step list. Neither item waits for the
    other.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: a weaker
    link, the same rules of image commands. Its option C adds one validator
    of image commands in the interface crate, which the adapters call before
    provider access. The shared builder of option D here must call that
    validator and not copy its rules. Neither item waits for the other.
  - `plans/follow-ups/instabox-process-budget-start-untested.md`: a weaker
    link, the same kind of gap: a budget rule with no test that can fail, in
    the InstaBox process path. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    function, `run_helper` of the InstaBox scrub
    (`crates/sandbox-instabox/src/backend/image_scrub.rs:124-175`). Its
    option E changes the exec mapping of that function, and C here replaces
    the function with a shared step runner that takes the failure error.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
- **Recommendation:** C. It removes the copied loop and its weak tests in one
  change that waits for no other decision.
- **Action:** fix after merge, apply C, because it changes Boat and the shared
  assets crate beyond the image-preparation branch.
