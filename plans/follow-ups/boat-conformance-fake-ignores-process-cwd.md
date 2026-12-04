# Boat conformance fake ignores the process cwd

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 1
  finding 203. Its finding check moved it outside the scope.
- **Location:**
  `crates/sandbox-boat/tests/boat_control/support/runtime_frames.rs:45-52`,
  `crates/sandbox-boat/tests/boat_control/complete_conformance_tests.rs:26`,
  `crates/sandbox-boat/tests/boat_control/runtime_tests.rs:32`,
  `crates/sandbox-boat/src/process/execution.rs:62-68`.
- **Reason:** `origin/main` already has the same fake and the same gap, so
  the branch that found it did not cause it.

- **Terms:**
  - **Boat fake server:** the local TLS server under
    `crates/sandbox-boat/tests/boat_control/support/`. It answers Boat API
    and trusted-runtime requests in tests.
  - **Process manifest:** the JSON that the adapter stages for the trusted
    runner. `Manifest::Process` (`execution.rs:62-68`) carries the command,
    the arguments, `cwd`, the environment, and the timeout.
  - **Process probes:** the shared collected and streaming process checks of
    the conformance harness, in
    `crates/sandbox-interface/src/conformance_process.rs` and
    `crates/sandbox-interface/src/conformance_process_stream.rs`.
- **Background:**
  - `docs/sandbox-conformance.md:37-47` says that the process probe runs one
    `/bin/sh` command with `/workspace` as its working directory and one
    `SANDBOX_PROBE` entry, and that it checks the exact `pwd` bytes. The
    streaming probe selects cwd `/workspace` and
    `SANDBOX_PROBE=stream-environment-map`, and it requires stdout
    `/workspace\nstream-environment-map`.
  - The probes set `cwd` to `/workspace` (`conformance_process.rs:10`,
    `conformance_process_stream.rs:24`).
  - The Boat fake builds the process output in `attach`
    (`runtime_frames.rs:45-52`). When the manifest has a `SANDBOX_PROBE`
    environment entry, the fake writes `/workspace\n<value>` to stdout. It
    never reads the manifest `cwd`.
  - Two tests run the probes through that fake.
    `boat_adapter_satisfies_the_shared_conformance_harness` calls
    `exercise_backend` (`complete_conformance_tests.rs:26`).
    `process_and_file_conformance_run_through_verified_runtime_https` calls
    `exercise_processes` (`runtime_tests.rs:32`). `origin/main` already has
    both tests.
  - No fake-server test checks that the adapter puts the request `cwd` in
    the process manifest (`execution.rs:65`). The trusted-runtime tests pass
    a `cwd` to the real runner, but they do not run the adapter.
  - `origin/main`, at commit `2a2ac83`, has the same code. Its fake block is
    at `runtime_frames.rs:45-52`, and its manifest `cwd` line is at
    `execution.rs:64`. It has both test callers at the same lines.
- **Problem:** A change that drops `cwd` from the Boat process manifest keeps
  both conformance tests green, because the fake writes `/workspace` without
  reading the manifest `cwd`.
- **Impact if no action:** A change that loses the caller's working directory
  on Boat can reach `main` unseen, although the conformance doc promises that
  the probe checks the exact working directory.
- **Root question:** How do the Boat fake-server tests prove that the adapter
  forwards the working directory of each process probe?
- **Options:**
  - **A.** Assert `cwd` in both captured manifests of the two conformance
    tests. Effort: Small. Only these two tests then check it.
  - **B.** Make the shared fake require the expected `cwd` before it supplies
    the probe output. For example, the fake writes the manifest `cwd` as the
    `pwd` line, or it fails the process when the manifest `cwd` is not
    `/workspace`. Effort: Small. Each test that uses the probe output then
    checks it.
  - **C.** Run the captured probe commands in the local trusted runtime, so
    that the real `pwd` runs. Effort: Medium.
- **Left out:** None.
- **Wider fix:** B. The fake then checks `cwd` for each test that uses the
  probe output, so a new test cannot skip the check.
- **Previous examples:** Commit `f38453e` replaced a similar trust in a fake.
  The resize fake-server test supplied exit status 124 directly, so a change
  that left a helper's child running passed. A real-UID test of the shipped
  resize supervisor now checks that the helper and its child end.
- **Related:** `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`:
  the same file, `crates/sandbox-boat/src/process/execution.rs`. That item
  changes the reservation at `execution.rs:40-47`, and this item reads the
  manifest `cwd` at `execution.rs:65`. The fixes do not conflict.
  `plans/follow-ups/tests-miss-argv-forwarding.md` has the same
  cause, a fake that answers without a read of the manifest. Its option D
  asserts the whole Boat manifests, which also covers the cwd, so one branch
  can fix both. `plans/follow-ups/boat-fake-accepts-wrong-bundle-digest.md`
  records that the same fake ignores the bundle digest of each loader
  command. Neither item waits for this one.
- **Recommendation:** B. It closes the gap for each caller of the fake with a
  small change in one file.
- **Action:** fix after merge, apply B, because the same gap is on
  `origin/main`, outside the diff of the branch that found it.
