# Agent37 offline tests never run sent commands

- **Severity:** Medium. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Test.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of findings 105, 106, and 203. Those findings got direct test
  fixes, and the shared executor waits for this decision. On 2026-12-03,
  review round 2 of the same branch added finding 404 and the remaining
  cases of option E of its check.
- **Location:** `crates/sandbox-agent37/tests/agent37_control/support/runtime_routes.rs:41-274`,
  `crates/sandbox-agent37/tests/agent37_control/support/wire.rs:12-41`,
  `crates/sandbox-agent37/tests/agent37_control/runtime_bootstrap_tests.rs:99-157`,
  `crates/sandbox-agent37/tests/agent37_control/process_tests.rs:181`,
  `crates/sandbox-agent37/tests/trusted_runtime/`,
  `crates/sandbox-agent37/tests/trusted_runtime/runtime_fixture.py:245-303`,
  `crates/sandbox-agent37/src/runtime/bootstrap.rs:24-44`,
  `crates/sandbox-agent37/src/runtime/bootstrap.rs:112-145`,
  `crates/sandbox-agent37/src/runtime/port_guard.rs:14-22`,
  `crates/sandbox-agent37/src/runtime/helpers/bootstrap_checks.py:45`,
  `crates/sandbox-agent37/src/runtime/resize.rs:15-23`.
- **Reason:** The executor changes the fixture that every Agent37 capability
  test uses, and it is a test for the class, which needs the user's
  approval.

- **Terms:**
  - **HTTPS fixture:** the local TLS fake server of
    `crates/sandbox-agent37/tests/agent37_control/`. The production HTTPS
    clients send real requests to it, and it answers each exec with a
    scripted reply.
  - **Real-account tests:** the tests of
    `crates/sandbox-agent37/tests/trusted_runtime/`. They run the trusted
    helpers on Linux as root and as real local accounts through passwordless
    `sudo`, and they need `/usr/bin/python3` 3.10 or later, `/usr/bin/unshare`,
    and an existing restricted account.
  - **Test for the class:** a test that catches every case of a defect
    class. The `testing` skill of `futex-ai/skills` says that such a test
    needs the user's approval.
- **Background:**
  - The adapter sends each trusted step as one `sh -c` exec command that
    runs Python helpers from base64 source. The bootstrap command chains
    preflight, the shared setup, and the final checks with `&&`
    (`crates/sandbox-agent37/src/runtime/bootstrap.rs:112-145`, the chain at
    `:144`).
  - The HTTPS fixture decodes the source of the first helper of a command
    and names the step by a marker in that source (`parse`,
    `runtime_routes.rs:230-274`). It reads the arguments only up to the
    first `&&` (`shell_arguments`, `wire.rs:19-41`). It returns a scripted
    reply and never runs a helper.
  - The real-account tests run the helpers, but with commands, bundles, and
    poll replies that the tests build themselves. Since commit `244d4bb` of
    3 December 2026, the bootstrap and port guard cases run the joined
    helper sources that the adapter sends, through the hidden constants
    `Agent37SandboxBackend::BOOTSTRAP_PREFLIGHT_SOURCE`,
    `BOOTSTRAP_CHECKS_SOURCE` (`bootstrap.rs:24-42`), and
    `PORT_GUARD_SOURCE`
    (`crates/sandbox-agent37/src/runtime/port_guard.rs:14-22`). Their
    arguments still come from the tests.
  - So a change to the bytes that the adapter sends can pass both suites. A
    review check on 2 December 2026 showed three cases in scratch copies of
    the reviewed commit `4506d7a`:
    - Sending only `{preflight} && {bootstrap}` without the final checks
      passed all 157 tests of the `agent37_control` binary and all 113 tests
      of the `trusted_runtime` binary, which also compiles 10 unit tests of
      the copied helpers. So did a copy without the shared setup and without
      the one-shot deadline argument. The final checks hold the listener
      guard, the workspace owner step, and the one-shot watchdog. At the
      branch head `abdfc99`, the two binaries hold 176 and 116 tests.
    - The backpressure test scripted one poll reply of 65 or more frames,
      but the reader helper sends at most 16 complete frames in one reply
      (`READ_EVENT_MAX` in
      `crates/sandbox-agent37/src/runtime/helpers/reader.py:7`).
      A reader that waited for consumer capacity before each poll still
      passed it.
    - The fixture kept only the parameters of the resize bundle, and the
      Linux resize test built its own bundle. A copy that did not replace
      `sources.process` in the uploaded bundle passed both suites.
  - The direct fixes of commit `9b85280` cover these three cases only:
    - `assert_one_shot_bootstrap` checks that the one-shot bootstrap chains
      the three steps with the original deadline
      (`runtime_bootstrap_tests.rs:99-157`).
    - `backpressure_ends_without_waiting_for_consumer_or_killing_decoded_exit`
      uses gated polls of at most 16 frames and expects 49 delivered events
      (`process_tests.rs:181`).
    - The adapter and the Linux fixture share the hidden constant
      `Agent37SandboxBackend::RESIZE_PROCESS_SOURCE`
      (`crates/sandbox-agent37/src/runtime/resize.rs:15-23`).
  - Review round 2 on 3 December 2026 found a fourth case: no test ran the
    final bootstrap checks while a foreign listener existed. In scratch
    copies of the reviewed commit `5abb403`, a copy without the
    `guard_listeners` call of the final checks
    (`crates/sandbox-agent37/src/runtime/helpers/bootstrap_checks.py:45`)
    passed all 171 tests that the `agent37_control` binary held then and
    all 116 tests of the `trusted_runtime` binary. So did copies without the
    one-shot watchdog call, without the workload privacy check, and without
    `mounts.py` in the joined checks source of the adapter.
  - Commit `244d4bb` fixed these four cases directly. The Linux bootstrap
    case now runs the two joined sources of the adapter, and it expects the
    listener refusal (exit code 62) while a root TCP listener is open, the
    privacy refusal (exit code 63) while the workload can enter the trusted
    state, and a running one-shot watchdog after a check with a deadline
    (`crates/sandbox-agent37/tests/trusted_runtime/runtime_fixture.py:245-303`).
    The port guard cases run `PORT_GUARD_SOURCE`.
  - Three allowed-holder cases are still open. The guard allows three
    socket holders at bootstrap: a workload listener, the root SSH server
    on TCP port 22022, and a live adapter terminal socket
    (`crates/sandbox-agent37/src/runtime/helpers/listeners.py:94-106`,
    `:142-149`). No bootstrap case runs with any of them present. The SSH
    exception needs a root holder whose executable is `/usr/sbin/sshd` or
    `/usr/bin/sshd`. In the same review check, a scratch copy whose final
    checks passed no workload account, or the workspace in place of the
    trusted state, to the guard call still passed all 116 tests of the
    `trusted_runtime` binary. Commit `244d4bb` added no case with an
    allowed holder, so the gap stays. Such a change refuses all runtime
    work while a workload server or a terminal runs.
- **Problem:** The offline gate never runs the bytes that the adapter sends
  to a sandbox: the HTTPS fixture returns scripted replies
  (`runtime_routes.rs:230-274`), and the real-account tests build their own
  arguments. So a scratch copy without the listener guard call passed all
  171 control tests and all 116 real-account tests of that day. A new or
  changed helper command can drift from what the fixture expects, and only
  a check written for that one command catches it.
- **Impact if no action:** The gate can pass while a production command
  skips a safety step, such as the listener guard of the bootstrap. Only a
  paid live run would then find it.
- **Root question:** How does the offline gate prove that the commands that
  the adapter sends do what the helper tests expect?
- **Options:**
  - **A.** Keep direct checks: add a wire assertion, like the bootstrap
    chain check, for each command that carries a safety step. Effort: Small
    for each command. Nothing tells the author of a new command to add one.
    - Also add the three allowed-holder cases to the Linux bootstrap case:
      a workload listener, a root SSH server on TCP port 22022, and a live
      adapter terminal socket, each with an expected success. Reuse the
      terminal launch of
      `crates/sandbox-agent37/tests/trusted_runtime/port_guard_tests.rs:34-48`.
      The SSH case needs an executable at `/usr/sbin/sshd` or
      `/usr/bin/sshd` in the test namespace. Effort: Medium. Every option
      needs these three cases, because no option runs a bootstrap with these
      holders present.
  - **B.** Make the HTTPS fixture strict. Effort: Small. It catches the
    parse and poll-size cases, but not a wrong helper behaviour.
    - Parse every `&&` segment of a sent command, record each helper with
      its arguments, and fail on an unknown segment or on unparsed text.
    - Fail a scripted poll reply above 16 complete frames or 64 KiB, with
      both bounds read from `reader.py` through one test helper.
  - **C.** Add a shared offline executor. The HTTPS fixture sends selected
    production commands, such as the bootstrap, the poll, and the resize
    upload and launch, to an isolated real-account executor built from the
    harness of `tests/trusted_runtime/`: the account selection of
    `account.rs` and the root launcher and attempt fixture of `fixture.rs`.
    It returns what the real helpers produce. Effort: Large.
    - The commands carry the fixed state root `/var/lib/sandbox-runtime`
      (`crates/sandbox-agent37/src/runtime/bootstrap.rs:44`) and the
      controller home. The adapter reads that home from a controller probe
      in the sandbox (`bootstrap.rs:56-63`), and the HTTPS fixture answers
      it with `/home/node`
      (`tests/agent37_control/support/runtime_routes.rs:132-134`). So the
      executor needs private mounts, or a probe answer with the home of the
      local test account.
    - The control tests that use it then need Linux with passwordless
      `sudo`, as the real-account tests already do.
- **Left out:**
  - A live Agent37 run in the gate: the gate and CI never contact Agent37.
  - More scripted replies: they still pass when the adapter omits a step.
- **Wider fix:** C. The gate then runs the production bytes through the
  production helpers, so no command can drift from its helper test.
- **Previous examples:**
  `plans/follow-ups/boat-tests-skip-product-helper-launcher.md` records the
  same class in Boat: the Boat fake server reads only the last fields of
  each command, and the real-UID tests build their own launcher.
- **Related:**
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    class in the Boat tests. An executor of C could serve both adapters.
    Neither item waits for the other.
  - `plans/follow-ups/agent37-poll-bound-untied-from-staging.md`: option B
    here reads the poll bounds from `reader.py`. If that item moves the
    bound into a Rust constant, read the constant instead. Neither item
    waits for the other.
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: its option B
    deletes the copied tests under `tests/trusted_runtime/`, which option C
    here builds on, and it moves the include that builds
    `RESIZE_PROCESS_SOURCE` (`src/runtime/resize.rs:19`). Build C on the
    harness files that the swap keeps. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-copy-helper-source-map.md`: the same cause
    in Boat. The Boat real-UID tests build their own helper source map
    instead of the product bundle. Neither item waits for the other.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: its
    option B moves cleanup off the result path, so the tests that read the
    recorded actions of the HTTPS fixture must wait for cleanup. Options B
    and C here change that fixture. Neither item waits for the other.
  - `plans/follow-ups/agent37-listener-guard-fails-on-new-sockets.md`: the
    same listener guard. Its option B adds cases that open, change, and
    close a socket during the check, beside the allowed-holder cases here.
    Neither item waits for the other.
- **Recommendation:** C. It is the only option that runs the sent bytes, so
  it also covers commands that do not exist yet. Add the three
  allowed-holder cases under any option.
- **Action:** ask the user, because B and C are tests for the class, which
  the `testing` skill reserves for the user.
