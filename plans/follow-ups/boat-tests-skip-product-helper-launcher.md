# Tests never run the product helper launcher

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #18, two problems outside the
  scope that the finding check of review finding 6 of round 1 found on
  2026-11-28. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/attempt.rs:187`,
  `crates/sandbox-boat/tests/trusted_runtime/race_tests.rs:104`,
  `crates/sandbox-boat/tests/trusted_runtime/fixture.rs:177`,
  `crates/sandbox-boat/tests/trusted_runtime/terminal_fixture.rs:174`,
  `crates/sandbox-boat/src/backend/image_scrub.rs:91`.
- **Reason:** The review that found these problems covered the terminal
  helpers, and both problems are in older launcher and test code.

- **Terms:**
  - **Product launcher:** the function `python` in `attempt.rs:187-197`. It
    builds the shell command that Boat runs for every trusted attempt:
    `/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c` with the
    base64-encoded source and the arguments.
  - **Real-UID tests:** the tests under `crates/sandbox-boat/tests/trusted_runtime/`
    that run the trusted helpers as root and as real accounts through
    passwordless `sudo`.
- **Background:**
  - `docs/boat-runtime.md:157-158` requires that the terminal supervisor
    "starts as root with an empty inherited environment and isolated
    interpreter startup". `crates/sandbox-boat/README.md:198-199` says: "Every
    helper uses isolated Python with site startup disabled." `env -i` clears
    the environment, `-I` ignores `PYTHON*` variables and the script
    directory, and `-S` skips site startup.
  - The real-UID tests do not run the product launcher. They build their own
    copies: `root_python` (`fixture.rs:177-190`) and `namespace_python`
    (`terminal_fixture.rs:174-193`).
  - The fake Boat server reads only the last fields of each command
    (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:31-34`).
  - Since commit `ef4f952` of 2026-11-28, one fake-server test checks the
    text prefix of the terminal launch command
    (`crates/sandbox-boat/tests/boat_control/terminal_lifecycle_tests.rs:72`).
    `python` builds that command, so a change that drops `env -i`, `-I`, or
    `-S` now fails that test. The finding check ran before that commit.
  - The image scrub has its own copy of the same launcher text
    (`root_command`, `image_scrub.rs:91-103`). Its tests check only the text
    prefix (`crates/sandbox-boat/tests/boat_control/image_scrub_tests.rs:81`,
    `crates/sandbox-boat/src/backend/_tests_/image_scrub_tests.rs:174`).
  - The test `changed_bundle_and_hostile_python_startup_cannot_execute_untrusted_source`
    (`race_tests.rs:91-128`) sets `PYTHONPATH` and `PYTHONSTARTUP` on the
    outer `sudo` command (`race_tests.rs:104-105`). The test's own `env -i`
    clears them before the loader starts. Its hostile `json.py` in the
    working directory still checks `-I` of the test copy.
- **Problem:** No default test runs the command string that the product
  sends to Boat. A text check pins only its prefix. The two environment
  probes of the race test test nothing, because the test's own `env -i`
  clears them first.
- **Impact if no action:** A broken base64 wrapper, argument list, or shell
  quoting in the product launcher passes every default test. Only a live
  Boat sandbox shows it, and the race test proves less than its name says.
- **Root question:** How do the default tests prove that the product's
  command to Boat starts the loader with an empty environment and isolated
  startup?
- **Options:**
  - **A.** Delete the two inert probe lines of the race test. Keep the
    prefix text check as the only test of the product launcher. Effort:
    Small.
    - Cost: the product command string still never runs in a default test.
  - **B.** Add one real-UID test that runs the exact product command string.
    Effort: Medium.
    - Expose the launcher builder through one `#[doc(hidden)]` public
      function that takes the source and the arguments, as
      `BoatSandboxBackend::IMAGE_HELPER_SOURCE` exposes the image source.
    - Run its output through `/bin/sh -c` as the controller account. Set
      `PYTHONPATH`, `PYTHONSTARTUP`, and a hostile `json.py` in the working
      directory of that shell.
    - The probe source prints its environment, `sys.flags.isolated`,
      `sys.flags.no_site`, and `sys.path`. Assert an empty environment,
      isolated mode, no site startup, and no import of the hostile module.
    - Move the two race-test probes into this test, or delete them.
    - Cost: one new hidden public function, and one more real-UID test that
      needs passwordless `sudo`. The image launcher copy stays untested.
  - **C.** Build every real-UID fixture command from the product builder,
    so that every real-UID test runs the product launcher. Effort: Large.
    - The product launcher uses the fixed paths `/home/user` and
      `/var/lib/sandbox-boat` (`attempt.rs:23-24`), and the fixtures use
      temporary paths. So the builder must take the paths as inputs.
    - `namespace_python` adds `unshare` and `timeout` wrappers, which the
      builder must allow.
  - **D.** Use one product launcher builder for `attempt.rs` and
    `image_scrub.rs`, and test it once with the test of B. Effort: Medium.
    - The two launchers differ today. `python` adds each argument as it is
      (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:192-195`).
      `root_command` sends the helper source as an argument and
      base64-encodes each argument
      (`crates/sandbox-boat/src/backend/image_scrub.rs:92-100`). One builder
      must keep both forms, or the image loader must change.
    - Cost: the image scrub command changes shape, so its text checks at
      `image_scrub_tests.rs:81` and `_tests_/image_scrub_tests.rs:174` must
      move to the shared builder.
- **Left out:**
  - A harness-wide change to the test copies alone: it only tests the
    test's own copy of the launcher.
  - A live Boat test as the only proof: live tests need credentials and the
    `live-boat` feature, so the default gate never runs them.
- **Wider fix:** D. One builder for both product launchers removes the
  second copy, and the test of B then covers every trusted helper launch.
- **Previous examples:** The real-UID tests also copy the helper source map,
  in `crates/sandbox-boat/tests/trusted_runtime/helper_sources.rs:9`. They
  copy a product launch piece instead of using it.
- **Related:**
  - `plans/follow-ups/boat-tests-copy-helper-source-map.md`: the same
    class. Tests copy a product launch piece instead of using it. Its option
    A exposes the source map through a hidden function, as option B here
    exposes the launcher builder. Do both in one branch.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    launcher in `attempt.rs`. Its option B adds a budget argument to the
    `release` command, so the launcher test of B here must cover it.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: its option B
    adds a module to `IMAGE_HELPER_SOURCE`
    (`crates/sandbox-boat/src/backend/image_scrub.rs:21-30`), which
    `root_command` sends. If both land, the builder of option D here must
    send that module.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: its options C and
    D add work to the bootstrap and abandon helpers. Both helpers start
    through `python` (`attempt.rs:74-77`, `attempt.rs:178`), the builder that
    option D here replaces. The changes do not conflict.
  - `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`: the same
    class in the Agent37 tests. Its fake server answers commands by helper
    name, and its real-account tests build their own inputs. An offline
    executor for one adapter could serve both. Neither item waits for the
    other.
- **Recommendation:** D. It removes the duplicate launcher and proves the
  product command once, for every trusted helper.
- **Action:** fix after merge, apply D, because the problem is in launcher
  and test code that the branch that found it did not change.
