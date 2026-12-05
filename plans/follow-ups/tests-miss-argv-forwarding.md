# Tests miss collected and read-only argv forwarding

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 60. The
  final call fixed the InstaBox tests in the branch and split off option D of
  the check of finding 60. Option A applies the branch fix to Boat. Option E
  comes from the same check. The options keep these letters.
- **Location:** `crates/sandbox-instabox/src/process/collected.rs` (the two
  request conversions in `run` and `read_only`),
  `crates/sandbox-boat/src/process/collected.rs:24-34` and `:72-82`,
  `crates/sandbox-interface/src/process_stream.rs`
  (`BackendStreamProcessRequest`),
  `crates/sandbox-interface/src/process_run.rs` (`BackendRunProcessRequest`),
  `crates/sandbox-interface/src/read_only.rs` (`BackendReadOnlyExecRequest`),
  `crates/sandbox-interface/src/conformance_process.rs:12`,
  `crates/sandbox-boat/tests/boat_control/support/runtime_frames.rs:45-52`,
  `crates/sandbox-boat/tests/boat_control/runtime_tests.rs:115-121` and
  `:132-190`.
- **Reason:** The fix edits `sandbox-interface` and Boat, which are outside
  the scope of the branch that found the gap.

- **Terms:**
  - **Conversion:** the struct literal that turns a public collected or
    read-only request into a `BackendStreamProcessRequest`, which all three
    process modes share.
  - **Process manifest:** the private request fields that the trusted
    supervisor uses to start the exact command: the command, the arguments,
    the cwd, the environment, and the timeout.
  - **Fake server:** the local TLS server of the tests of each adapter. It
    answers provider and trusted-runtime requests, and it records each
    manifest that it receives.
  - **Process probes:** the shared collected and streaming checks in
    `crates/sandbox-interface/src/conformance_process.rs` and
    `conformance_process_stream.rs`.
- **Background:**
  - InstaBox copies the two Boat conversions line for line. `collected::run`
    builds the stream request from a `BackendRunProcessRequest`, and
    `collected::read_only` builds it from a `BackendReadOnlyExecRequest`.
  - The read-only conversion maps `executable` to `command`, keeps `args`,
    maps `cwd` to `Some(cwd)`, and sets an empty environment map. It uses
    `output_limit` for both channel limits, and it sets the idle timeout to
    the deadline.
  - The shared collected probe runs `/bin/sh -c` with the script
    `PROCESS_SCRIPT` (`conformance_process.rs:12`), the cwd `/workspace`, and
    `SANDBOX_PROBE=environment-map`. It checks the stdout
    `/workspace\nenvironment-map`. The streaming probe uses
    `STREAM_PROCESS_SCRIPT` (`conformance_process_stream.rs:12`). The probes
    have no read-only exec probe.
  - Both fakes build the probe output from the `SANDBOX_PROBE` entry of the
    manifest. The Boat fake writes `/workspace\n<value>`, and it never reads
    the command, the arguments, or the cwd (`runtime_frames.rs:45-52`). The
    InstaBox fake reads the cwd only for a manifest with a `SANDBOX_PROBE`
    entry.
  - The Boat fake records each manifest in `state.runtime.manifests`
    (`crates/sandbox-boat/tests/boat_control/support/runtime_state.rs:60`).
  - The Boat tests check little of it:
    - The streaming test checks only `args` and `envs["EXACT"]`
      (`runtime_tests.rs:115-121`).
    - The read-only part of
      `collected_accepts_output_above_sync_limits_and_stateless_keeps_combined_order`
      (`runtime_tests.rs:132`) sends `args: Vec::new()`, and it checks only
      the output that the test set before the call.
    - The screen test checks the command, the arguments, a `null` cwd, and
      an empty environment of each collected manifest
      (`crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:60-63`).
      The screen helpers run through `collected::run`
      (`crates/sandbox-boat/src/backend/screens.rs:114-126` and
      `crates/sandbox-boat/src/runtime/configured.rs:127-128`). So only the
      read-only conversion has no Boat check of `command`, and no Boat
      process test checks a non-null `cwd`.
  - The review check of this gap ran mutants in a scratch copy of commit
    `e4fe057`:
    - Mutants that cleared the Boat read-only arguments, or replaced its
      executable, passed all 208 Boat lib and fake-server tests.
    - The matching collected mutant failed `screen_stack_tests.rs:61`, which
      checks the arguments of the screen helper.
    - In InstaBox, mutants that cleared the collected or read-only
      arguments, replaced either executable, or replaced the read-only cwd
      passed all 188 lib and fake-server tests.
  - The fix of review round 1 asserts the whole recorded manifest in the
    InstaBox collected and read-only tests, with at least one read-only
    argument. Its helpers are `process_manifest` and `assert_manifests`
    (`crates/sandbox-instabox/tests/instabox_control/runtime_process_tests.rs`).
    The InstaBox streaming manifest test also covers the shared manifest
    step, which all three InstaBox modes use.
  - `BackendStreamProcessRequest` derives `PartialEq`, so a test can compare
    a whole converted request with a literal.
- **Problem:** The shared probes and the Boat fake do not prove that
  collected and read-only calls give the supervisor the exact command and
  arguments. A change that clears the arguments or replaces the executable
  in the Boat read-only conversion keeps every Boat test green. The two
  adapters also keep separate copies of the same two conversions.
- **Impact if no action:** A Boat read-only call can run the wrong command
  while the tests pass. A fix in one copy of a conversion can miss the other
  copy.
- **Root question:** How do the default tests prove that collected and
  read-only calls give the workload the exact command, arguments, cwd, and
  environment that the caller sent?
- **Options:**
  - **A.** Assert the whole recorded manifest in the Boat collected,
    read-only, and streaming fake-server tests, with at least one read-only
    argument and a non-null cwd. Copy the InstaBox helpers
    `process_manifest` and `assert_manifests`. Effort: Small.
    - Cost: only these tests check it, and each adapter keeps its own copy
      of the conversions.
  - **D.** Add one conversion for each request type beside the types in
    `crates/sandbox-interface`, and prove it end to end. Effort: Medium.
    - Add, for example, `BackendRunProcessRequest::into_stream_request` and
      `BackendReadOnlyExecRequest::into_stream_request`, and call them from
      the `collected.rs` of both adapters.
    - One unit test compares each whole converted
      `BackendStreamProcessRequest` with a literal expected request.
    - In the same change, apply A to the Boat tests, so that a call site that
      skips the shared conversion also fails a test.
    - Cost: it puts a public helper with the read-only mapping of the
      adapters into the contract crate: one combined limit on each channel,
      and an idle timeout equal to the deadline. It edits three crates.
  - **E.** Make each fake answer a process attempt only for a manifest that
    the test declared, and fail every other attempt. Effort: Medium.
    - At commit `f8f7956`, InstaBox has 33 fake-server process calls in
      seven files of `crates/sandbox-instabox/tests/instabox_control/`:
      `runtime_access_tests.rs` 3, `runtime_bundle_tests.rs` 4,
      `runtime_fault_tests.rs` 13, `runtime_process_tests.rs` 8,
      `runtime_read_only_tests.rs` 1, `runtime_timing_tests.rs` 3, and
      `runtime_transport_tests.rs` 1. The call in `runtime_read_only_tests.rs`
      refuses before any runtime request. Each call that reaches a process
      attempt must declare its manifest, as must the Boat process tests.
    - The conformance tests must copy `PROCESS_SCRIPT` and
      `STREAM_PROCESS_SCRIPT`, which are private to the shared probes.
    - Cost: E is a test for the class, so it needs the user's approval.
- **Left out:**
  - Option B of the finding: an expected manifest in the fake for the
    existing tests only. It has the coverage of A. A mismatch inside the fake
    also fails the test through an indirect adapter error.
  - Option C of the finding: run the captured commands in a disposable local
    trusted runtime. The real-account test
    `supervisor_preserves_exact_argv_binary_output_and_actual_workload_identity`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/process_tests.rs:14`)
    already proves the supervisor, so C repeats it at a Large cost.
  - A read-only probe in the shared conformance harness. It changes
    `docs/sandbox-conformance.md` without a user decision, and on a fake it
    still depends on whether the fake reads the manifest.
  - A fake that runs commands, such as a simulated `/bin/echo`. An exact
    manifest check gives the same proof with less harness code.
  - A live test. Live tests are ignored and feature-gated, so the default
    gate never runs them.
- **Wider fix:** D. It removes the copies of the conversions, so a wrong
  field in either conversion of either adapter fails one unit test. E is a
  detection fix, and it is blocked.
- **Previous examples:**
  - `plans/follow-ups/boat-conformance-fake-ignores-process-cwd.md` records
    the same blind fake for the Boat working directory.
  - The InstaBox fix of review round 1 asserts the whole manifest for the
    same two conversions.
- **Related:**
  - `plans/follow-ups/boat-conformance-fake-ignores-process-cwd.md`: the same
    cause, a fake that answers without a read of the manifest. Its option B
    makes the fake require the expected cwd. The Boat manifest assertions of
    D also cover the cwd. One branch can fix both. Neither item waits for the
    other.
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`: the same Boat
    file, `crates/sandbox-boat/src/process/collected.rs`, and the same kind
    of fix. Its option B moves the argv size check into one public function
    of `sandbox-interface`, which that file calls through `validate_common`
    (`collected.rs:35` and `:83`). Option D here replaces the conversions of
    that file (`:24-34` and `:72-82`) with shared ones beside it. Neither
    item waits for the other.
  - `plans/follow-ups/boat-fake-accepts-wrong-bundle-digest.md`: the same
    Boat fake, which also ignores the bundle digest of each loader command.
    Option E here and the fix of that item both change the fake
    (`runtime_routes.rs` and `runtime_frames.rs`). Options A and D change
    only the Boat tests, the two `collected.rs` files, and
    `sandbox-interface`. Neither item waits for the other.
  - `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`: a
    weaker link, the same function, `read_only` of
    `crates/sandbox-instabox/src/process/collected.rs`. Option D here
    replaces its request conversion, and option B of that item adds a flag
    to the same request. The changes do not conflict.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: a weaker
    link, the same file, `crates/sandbox-boat/src/process/collected.rs`,
    which it cites only as evidence. The changes do not conflict.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: a weaker
    link, the same file, `crates/sandbox-interface/src/process_run.rs`, which
    it cites for its argument check. D adds a conversion to that file. The
    changes do not conflict.
- **Recommendation:** D. It removes the duplicate conversions with one unit
  test, and its Boat manifest assertions keep an end-to-end check of each
  call site.
- **Action:** fix after merge, apply D, because D edits `sandbox-interface`
  and Boat outside the branch that found the gap.
