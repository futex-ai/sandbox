# Tests never run the product helper launcher

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #18, two problems outside the
  scope that the finding check of review finding 6 of round 1 found on
  2026-11-28. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:118`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/race_tests.rs:88`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:196`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs:202`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:61`.
- **Reason:** The review that found these problems covered the terminal
  helpers, and both problems are in older launcher and test code.

- **Terms:**
  - **Product launcher:** the function `python` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:118-127`. It
    builds the shell command that Boat runs for every trusted attempt:
    `/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c` with the
    base64-encoded source and the arguments. The public builders of
    `command.rs` call it. `crates/sandbox-boat/src/trusted_runtime/attempt.rs`
    calls those builders with Boat's layout.
  - **Real-UID tests:** the tests under
    `crates/sandbox-runtime-assets/tests/trusted_runtime/` that run the
    trusted helpers as root and as real accounts through passwordless `sudo`.
    Boat's real-account target `crates/sandbox-boat/tests/trusted_runtime/`
    keeps only its image token tests, and it reuses the shared fixtures
    through `#[path]`.
- **Background:**
  - `docs/boat-runtime.md:157-158` requires that the terminal supervisor
    "starts as root with an empty inherited environment and isolated
    interpreter startup". `crates/sandbox-boat/README.md:212-213` says: "Every
    helper uses isolated Python with site startup disabled." `env -i` clears
    the environment, `-I` ignores `PYTHON*` variables and the script
    directory, and `-S` skips site startup.
  - The real-UID tests do not run the product launcher. They build their own
    copies: `root_python` (`fixture.rs:196-209`) and `namespace_python`
    (`terminal_fixture.rs:202-221`).
  - The real-UID tests use the production bundle builder. Since
    1 December 2026, the real-account fixture builds each test bundle with
    `Bundle::new` from a test layout with neutral values
    (`test-terminal-identity-v1`, `test-terminal`, `.test-write-`), and then
    puts the test's JSON manifest into the `manifest` field
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:72-84`,
    `:106-113`). So the tests load the production source map, and
    `crates/sandbox-runtime-assets/tests/trusted_runtime/helper_sources.rs`
    holds only the loader.
  - The tests still copy the argument order of the product launch commands:
    - The fixture runs bootstrap with its own argument list
      (`fixture.rs:88-97`), and `loader_args` repeats the argument order of
      the loader (`fixture.rs:161-170`).
    - The bootstrap tests repeat the argument list of bootstrap
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/bootstrap_tests.rs:115-126`,
      `:202-208`) and of abandonment (`bootstrap_tests.rs:184-186`).
    - Three tests repeat the terminal launch form, the action and the tag:
      `terminal_fixture.rs:171-172`,
      `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_supervisor_tests.rs:150-151`,
      and
      `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore_tests.rs:38-39`.
    - `run_input` adds the input budget argument itself
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs:193-198`).
    - `clean_staging` repeats the argument form of the image launcher: the
      base64 source, the plain entry, and base64 arguments
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_fixture.rs:43-50`).
    - So a changed argument order in `command.rs` or `image.rs` still passes
      the tests.
  - The product builders are public: `command::bootstrap`,
    `command::loader`, `command::terminal_launch`, and `command::abandon`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:21`,
    `:49`, `:85`, `:108`), and `image::root_command`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:61`). The
    tests can call them with the layout of the fixture (`fixture.rs:72-84`).
    This lowers the cost of options B and C.
  - The fake Boat server reads only the last fields of each command
    (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:31-34`).
  - Since commit `ef4f952` of 2026-11-28, one fake-server test checks the
    text prefix of the terminal launch command
    (`crates/sandbox-boat/tests/boat_control/terminal_lifecycle_tests.rs:72`).
    The same test also checks the suffix of the command: the
    `terminal-supervise` action and the tag (`:73-76`). `python` builds that
    command, so a change that drops `env -i`, `-I`, or `-S` now fails that
    test. The finding check ran before that commit.
  - The image scrub has its own copy of the same launcher text:
    `root_command` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:61-79`.
    Boat's `root_command` calls it
    (`crates/sandbox-boat/src/backend/image_scrub.rs:80-86`). Its tests check
    the text prefix
    (`crates/sandbox-boat/tests/boat_control/image_scrub_tests.rs:81`,
    `crates/sandbox-boat/src/backend/_tests_/image_scrub_tests.rs:184`).
    Both tests also decode the base64 arguments
    (`image_scrub_tests.rs:84-88`, `_tests_/image_scrub_tests.rs:185-190`).
  - The test `changed_bundle_and_hostile_python_startup_cannot_execute_untrusted_source`
    (`race_tests.rs:75-108`) sets `PYTHONPATH` and `PYTHONSTARTUP` on the
    outer `sudo` command (`race_tests.rs:88-89`). The test's own `env -i`
    clears them before the loader starts. Its hostile `json.py` in the
    working directory still checks `-I` of the test copy.
- **Problem:** No default test runs the command string that the product
  sends to Boat. Text checks pin only the prefix and the suffix of the
  launch command. The two environment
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
    - Build the command with the public product builders, for example
      `command::loader` with the layout of the fixture. No new public
      function is needed.
    - Run its output through `/bin/sh -c` as the controller account. Set
      `PYTHONPATH`, `PYTHONSTARTUP`, and a hostile `json.py` in the working
      directory of that shell.
    - The probe source prints its environment, `sys.flags.isolated`,
      `sys.flags.no_site`, and `sys.path`. Assert an empty environment,
      isolated mode, no site startup, and no import of the hostile module.
    - Move the two race-test probes into this test, or delete them.
    - Cost: one more real-UID test that needs passwordless `sudo`. The same
      test can also run `image::root_command`. Without that, the image
      launcher copy stays untested.
  - **C.** Build every real-UID fixture command from the product builder,
    so that every real-UID test runs the product launcher. Effort: Large.
    - The product builders already take the paths as inputs. Each builder
      takes a validated `RuntimeLayout` (`command.rs:21`, `:49-55`,
      `:85-90`, `:108`). Boat passes its fixed `LAYOUT`, with the paths
      `/home/user` and `/var/lib/sandbox-boat`
      (`crates/sandbox-boat/src/trusted_runtime/layout.rs:6-18`). The
      fixtures use temporary paths. The real-account fixture already builds
      a `RuntimeLayout` with those paths for its bundles (`fixture.rs:72-84`),
      so the builders can take that layout.
    - The builders are public, so the fixtures can call them directly. C
      then replaces the copied argument lists of `fixture.rs:88-97`,
      `:161-170`, `terminal_fixture.rs:193-198`, `image_fixture.rs:43-50`,
      and `bootstrap_tests.rs:115-126`, `:184-186`, and `:202-208`. It also
      replaces the copies of the terminal launch form at
      `terminal_fixture.rs:171-172`, `terminal_supervisor_tests.rs:150-151`,
      and `terminal_restore_tests.rs:38-39`. C needs no new public function.
    - `namespace_python` adds `unshare` and `timeout` wrappers, which the
      builder must allow.
  - **D.** Use one product launcher builder for `command.rs` and
    `image.rs`, and test it once with the test of B. Effort: Medium.
    - The two launchers differ today. `python` adds each argument through
      `push_argument`. It adds an argument as it is when the argument is not
      empty and has only ASCII letters, digits, `.`, `_`, `-`, and `/`. It
      puts any other argument in single quotes
      (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:118-142`).
      `root_command` sends the base64 helper source as an argument. It adds
      the entry through `push_argument`, without base64, and it
      base64-encodes only the other arguments
      (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:68-77`).
      One builder must keep both forms, or the image loader must change.
    - Cost: the image scrub command changes shape, so its text checks at
      `image_scrub_tests.rs:81` and `_tests_/image_scrub_tests.rs:184` must
      move to the shared builder.
  - The options keep the letters of their source item, so they are not in
    effort order.
- **Left out:**
  - A harness-wide change to the test copies alone: it only tests the
    test's own copy of the launcher.
  - A live Boat test as the only proof: live tests need credentials and the
    `live-boat` feature, so the default gate never runs them.
- **Wider fix:** D. One builder for both product launchers removes the
  second copy, and the test of B then covers every trusted helper launch.
- **Previous examples:** The real-UID tests also copied the helper source
  map and three bundle layout fields, in
  `crates/sandbox-runtime-assets/tests/trusted_runtime/helper_sources.rs` and
  `fixture.rs`. They copied a product launch piece instead of using it. A
  review fix of 1 December 2026 removed those copies: the fixture now builds
  each test bundle with `Bundle::new` (`fixture.rs:106-113`).
- **Related:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    launcher. `attempt.rs` builds the `release` command through
    `command::loader`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:49-72`).
    Its option B adds a budget argument to the `release` command, so the
    launcher test of B here must cover it.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: its option B
    adds a module to the image helper source, which `root_command` sends.
    `BoatSandboxBackend::image_helper_source()` builds that source from the
    shared modules of `image::helper_source` and Boat's token module
    (`crates/sandbox-boat/src/backend/image_scrub.rs:27-30`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:11-26`). If
    both land, the builder of option D here must send that module.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: its options C and
    D add work to the bootstrap and abandon helpers. Both helpers start
    through `python`: `attempt.rs:78` and `attempt.rs:160` call
    `command::bootstrap` and `command::abandon` (`command.rs:21-35`,
    `:87-90`), which use `python`. Option D here replaces that builder. The
    changes do not conflict.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    the same launch path. Its option A adds a Python version check to
    bootstrap, which starts through the product launcher. A test of option B
    or C here that runs the product bootstrap command also runs that check.
    Neither item waits for the other.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: a weaker link.
    Its option A adds a budget argument to the `terminal-close` command. The
    launcher test of option B here must cover that argument too, as it must
    cover the `release` budget. Neither item waits for the other.
  - `plans/follow-ups/bundle-digest-not-bound-to-sent-bytes.md`: the same
    file, `command.rs`. Its option D changes the signatures of the loader
    builders, and option D here replaces the launcher builder `python`.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/boat-fake-accepts-wrong-bundle-digest.md`: a weaker
    link, the same fake lines
    (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:31-34`)
    and the same cause: the fake reads only the last fields of each command.
    That item records that the same parse ignores the bundle digest. The
    changes do not conflict.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: a weaker
    link, the same function, `root_command` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs`. That item
    cites it only as evidence that the isolated Python of each image scrub
    step starts after the InstaBox login startup. The changes do not
    conflict, and neither item waits for the other.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: a
    weaker link, the same class in the InstaBox ingress tests: a test copy of
    product code that misses product changes, there the rules of the
    port-token helper. The items share no code. Neither item waits for the
    other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same Boat scrub tests. Option D here moves their command text
    checks to the shared builder, and option C there changes the same tests
    for the shared runner. Neither item waits for the other.
  - `plans/follow-ups/image-cache-refusal-test-accepts-late-failure.md`: a
    weaker link, the same image loader. Its option B adds an entry rule to
    `image_loader.py`, and option D here may change the loader for one shared
    launcher builder. Whichever change lands second keeps the rule of the
    other. Neither item waits for the other.
- **Recommendation:** D. It removes the duplicate launcher and proves the
  product command once, for every trusted helper.
- **Action:** fix after merge, apply D, because the problem is in launcher
  and test code that the branch that found it did not change.
