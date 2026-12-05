# Tests skip part of the product helper launcher

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #18, two problems outside the
  scope that the finding check of review finding 6 of round 1 found on
  2026-11-28. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`. Updated 2026-12-04, from
  branch `calummoore/instabox-terminals-4o56`, review round 1, finding 5 and
  its finding check: option C, the wider fix of that finding, also covers
  the detached terminal launch builder, and the Problem and Impact name the
  real-UID tests that already run product builder output.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:132`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:109`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/race_tests.rs:88`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:196`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs:207`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_detached_tests.rs:51`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:61`,
  `crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:26-53`,
  `crates/sandbox-instabox/tests/runtime_boundary.rs:8-33`,
  `crates/sandbox-instabox/tests/runtime_boundary/fixture.py:128-131`.
- **Reason:** The review that found these problems covered the terminal
  helpers, and both problems are in older launcher and test code.

- **Terms:**
  - **Product launcher:** the function `python` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:132-141`. It
    builds the shell command that Boat and InstaBox run for every trusted
    attempt: `/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S -c`
    with the base64-encoded source and the arguments. The public builders of
    `command.rs` call it.
    - `crates/sandbox-boat/src/trusted_runtime/attempt.rs` calls those
      builders with Boat's layout.
    - `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:126-239` and
      `crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:26-27` call
      them with the InstaBox layout on every attempt.
    - Only InstaBox calls `command::terminal_launch_detached`
      (`Attempt::prepare_terminal_launch` in
      `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`).
  - **Real-UID tests:** the tests under
    `crates/sandbox-runtime-assets/tests/trusted_runtime/` that run the
    trusted helpers as root and as real accounts through passwordless `sudo`.
    Boat's real-account target `crates/sandbox-boat/tests/trusted_runtime/`
    keeps only its image token tests, and it reuses the shared fixtures
    through `#[path]`. InstaBox has one real-account target for its boundary
    helper, `crates/sandbox-instabox/tests/runtime_boundary.rs`.
- **Background:**
  - `docs/boat-runtime.md:157-158` requires that the terminal supervisor
    "starts as root with an empty inherited environment and isolated
    interpreter startup". `crates/sandbox-boat/README.md:212-213` says: "Every
    helper uses isolated Python with site startup disabled." `env -i` clears
    the environment, `-I` ignores `PYTHON*` variables and the script
    directory, and `-S` skips site startup.
  - Most real-UID tests do not run the product launcher. They build their own
    copies: `root_python` (`fixture.rs:196-209`) and `namespace_python`
    (`terminal_fixture.rs:207-226`).
  - Some real-UID tests run the output of product builders through a shell.
    So they run the product launcher `python`, with its base64 wrapper, its
    argument lists, and the quoting of `push_argument`:
    - `crates/sandbox-runtime-assets/tests/trusted_runtime/bootstrap_tests.rs:148-160`
      runs `command::bootstrap` and `command::bootstrap_with_controller_ancestor`
      through `/usr/bin/bash -c`.
    - `crates/sandbox-runtime-assets/tests/trusted_runtime/detached_process_tests.rs:47-72`
      runs the detached process launcher `command::detached_supervise` and
      `attach::command` through `/usr/bin/bash -c`. Both call
      `command::loader`. The `attach` argument `<offset>:<budget_ms>` holds a
      `:`, so `push_argument` puts it in single quotes.
    - `crates/sandbox-runtime-assets/tests/trusted_runtime/inline_file_tests.rs:13-29`
      runs the inline assembly command `command::assemble_inline` through
      `/usr/bin/bash -c`.
    - `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_controller_storage_tests.rs:50-55`
      runs `command::bootstrap_with_controller_ancestor` through
      `/bin/bash -c`.
    - `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_detached_tests.rs`
      runs the detached terminal launch command of
      `command::terminal_launch_detached` through `/usr/bin/bash -c`, inside
      the root namespace of `namespace_python`. It is the first test that
      runs a generated terminal launch command. It checks that the launcher
      exits 0 with empty output, that the supervisor has `/dev/null` as its
      standard streams and publishes its record and transcript, and that the
      argv of the supervisor ends with `terminal-supervise` and the tag.
    - No default test runs the output of `command::abandon` or of
      `image::root_command`.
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
      `terminal_fixture.rs:159-160`,
      `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_supervisor_tests.rs:150-151`,
      and
      `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore_tests.rs:38-39`.
    - `run_input` adds the input budget argument itself
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs:198-203`).
    - `clean_staging` repeats the argument form of the image launcher: the
      base64 source, the plain entry, and base64 arguments
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_fixture.rs:43-50`).
    - So a changed argument order of `command::abandon` or in `image.rs`
      still passes the real-UID tests. The real-UID tests of the bullet above
      catch a changed argument order of `command::bootstrap` or
      `command::loader`.
  - The product builders are public: `command::bootstrap`,
    `command::loader`, `command::terminal_launch`, and `command::abandon`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:22`,
    `:50`, `:86`, `:122`), `command::terminal_launch_detached` (`:109`), and
    `image::root_command`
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
  - The InstaBox fake-server tests check the same text prefix on every exec
    of a process call
    (`crates/sandbox-instabox/tests/instabox_control/runtime_process_tests.rs:172`)
    and on the detached terminal launch
    (`crates/sandbox-instabox/tests/instabox_control/terminal_lifecycle_tests.rs:67`,
    `crates/sandbox-instabox/tests/instabox_control/support/terminal_routes.rs:23-25`).
  - `image::root_command`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:61-79`) is
    a second copy of the same launcher text. It is not only the launcher of
    the image scrub:
    - Boat's image scrub calls it through its own `root_command`
      (`crates/sandbox-boat/src/backend/image_scrub.rs:80-86`). Its tests
      check the text prefix
      (`crates/sandbox-boat/tests/boat_control/image_scrub_tests.rs:81`,
      `crates/sandbox-boat/src/backend/_tests_/image_scrub_tests.rs:184`).
      Both tests also decode the base64 arguments
      (`image_scrub_tests.rs:84-88`, `_tests_/image_scrub_tests.rs:185-190`).
    - The InstaBox bootstrap uses it on every attempt to start the boundary
      helper, `boundary_entry` of `boundary.py`
      (`crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:29-53`). The
      InstaBox fake finds the bootstrap by the text ` boundary_entry `
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:80-83`),
      and `runtime_process_tests.rs:157-162` checks parts of that command.
  - A third launcher copy is in the InstaBox real-account test of the
    boundary helper:
    - `check` in `crates/sandbox-instabox/tests/runtime_boundary.rs:8-33`
      builds its own command: `/usr/bin/sudo -n /usr/bin/env -i
      /usr/bin/python3 -I -S -c` with a fixture script, the plain source of
      `boundary.py`, and plain arguments.
    - The fixture then runs the helper with `/usr/bin/python3 -I -S -c`, the
      plain source, and a plain argument list in the order of
      `bootstrap.rs:32-52`
      (`crates/sandbox-instabox/tests/runtime_boundary/fixture.py:128-131`).
    - The product starts the same helper through `image::root_command`, with
      the image loader, a base64 source, and base64 arguments.
  - The test `changed_bundle_and_hostile_python_startup_cannot_execute_untrusted_source`
    (`race_tests.rs:75-108`) sets `PYTHONPATH` and `PYTHONSTARTUP` on the
    outer `sudo` command (`race_tests.rs:88-89`). The test's own `env -i`
    clears them before the loader starts. Its hostile `json.py` in the
    working directory still checks `-I` of the test copy.
- **Problem:** No default test proves at run time that the product commands
  start the loader with an empty environment and isolated startup. Some
  real-UID tests run product builder output, but none of them checks the
  environment or the startup flags of the interpreter. Text checks pin only
  the prefix and the suffix of the launch commands. No default test runs the
  output of `command::abandon` or of `image::root_command`, and most
  real-UID tests still start their helpers through their own launcher
  copies and argument lists. The two environment probes of the race test
  test nothing, because the test's own `env -i` clears them first.
- **Impact if no action:**
  - A fault that the text checks do not see, in the command of the abandon
    helper, of the image scrub, or of the InstaBox boundary helper, shows
    only on a live Boat or InstaBox sandbox, because no default test runs
    those commands. InstaBox runs `image::root_command` in the bootstrap of
    every attempt, so such a fault there stops every InstaBox process, file,
    and terminal call.
  - A test that keeps its own launcher copy or argument list can drift from
    the product command without a failure. The race test proves less than
    its name says.
- **Root question:** How do the default tests prove that the commands that
  Boat and InstaBox send start each trusted helper with an empty environment
  and isolated startup?
- **Options:**
  - **A.** Delete the two inert probe lines of the race test. Keep the
    prefix text check as the only test of the product launcher. Effort:
    Small.
    - Cost: no default test proves the isolation at run time, and the output
      of `command::abandon` and `image::root_command` still never runs in a
      default test.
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
    - B does not cover the third launcher copy, `check` of
      `crates/sandbox-instabox/tests/runtime_boundary.rs`. That test keeps
      its own launch form and argument order.
    - Cost: one more real-UID test that needs passwordless `sudo`. The same
      test can also run `image::root_command`. Without that, the second
      launcher copy stays untested, which the Boat image scrub and the
      InstaBox bootstrap both use.
  - **C.** Build every real-UID fixture command from the product builder,
    so that every real-UID test runs the product launcher. Effort: Large.
    - The product builders already take the paths as inputs. Each builder
      takes a validated `RuntimeLayout` (`command.rs:22`, `:50-56`,
      `:86-91`, `:122`). Boat passes its fixed `LAYOUT`, with the paths
      `/home/user` and `/var/lib/sandbox-boat`
      (`crates/sandbox-boat/src/trusted_runtime/layout.rs:6-18`). The
      fixtures use temporary paths. The real-account fixture already builds
      a `RuntimeLayout` with those paths for its bundles (`fixture.rs:72-84`),
      so the builders can take that layout.
    - The builders are public, so the fixtures can call them directly. C
      then replaces the copied argument lists of `fixture.rs:88-97`,
      `:161-170`, `terminal_fixture.rs:198-203`, `image_fixture.rs:43-50`,
      and `bootstrap_tests.rs:115-126`, `:184-186`, and `:202-208`. It also
      replaces the copies of the terminal launch form at
      `terminal_fixture.rs:159-160`, `terminal_supervisor_tests.rs:150-151`,
      and `terminal_restore_tests.rs:38-39`. C needs no new public function.
    - C also covers the detached terminal launch builder,
      `command::terminal_launch_detached`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:109-119`).
      It runs the command of `command::terminal_launch` through
      `/usr/bin/setsid -f` with null standard streams. The fixtures that
      start a terminal supervisor can start it with the generated detached
      command instead of the copied launch form.
    - `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_detached_tests.rs`
      is the precedent. It builds the detached launch command with the
      layout of the fixture, runs it through `/usr/bin/bash -c` in the root
      namespace of `namespace_python`, and keeps the checks of the record and
      the transcript. Keep the current assertions of each test that moves to
      the product builders.
    - `namespace_python` adds `unshare` and `timeout` wrappers, which the
      builder must allow.
    - C as listed covers only the fixtures under
      `crates/sandbox-runtime-assets/tests/trusted_runtime/`. It covers the
      third launcher copy only if it also builds the command of `check` in
      `crates/sandbox-instabox/tests/runtime_boundary.rs` with
      `image::root_command`, as `bootstrap.rs:29-53` does. The test then
      must know the scenario paths before it builds the command, but
      `fixture.py` creates them today. The argument order still copies
      `bootstrap.rs:32-52`, because `bootstrap::command` is private to its
      crate.
  - **D.** Use one product launcher builder for `command.rs` and
    `image.rs`, and test it once with the test of B. Effort: Medium.
    - The two launchers differ today. `python` adds each argument through
      `push_argument`. It adds an argument as it is when the argument is not
      empty and has only ASCII letters, digits, `.`, `_`, `-`, and `/`. It
      puts any other argument in single quotes
      (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:132-156`).
      `root_command` sends the base64 helper source as an argument. It adds
      the entry through `push_argument`, without base64, and it
      base64-encodes only the other arguments
      (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:68-77`).
      One builder must keep both forms, or the image loader must change.
    - Cost: the image scrub command changes shape, so its text checks at
      `image_scrub_tests.rs:81` and `_tests_/image_scrub_tests.rs:184` must
      move to the shared builder.
    - Cost: the InstaBox bootstrap command changes shape too, because it
      starts the boundary helper through `image::root_command` on every
      attempt (`crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:29-53`).
      The InstaBox fake finds that command by the text ` boundary_entry `
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:80-83`),
      and `runtime_process_tests.rs:157-162` checks parts of it. Both must
      follow the new shape.
  - The options keep the letters of their source item, so they are not in
    effort order.
- **Left out:**
  - A harness-wide change to the test copies alone: it only tests the
    test's own copy of the launcher.
  - A live Boat or InstaBox test as the only proof: live tests need
    credentials and the `live-boat` or `live-instabox` feature, so the
    default gate never runs them.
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
    (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:50-73`).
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
    `command::bootstrap` and `command::abandon` (`command.rs:22-36`,
    `:122-125`), which use `python`. Option D here replaces that builder. The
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
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    weaker link, the same test file. The loader lock of its option C needs a
    real-UID test of the lock order, which can run the generated launch
    command as `terminal_detached_tests.rs` does. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    command and the same test. That item changes the list of login files
    that `bootstrap::command` passes to the boundary helper
    (`crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:29-53`), and
    the `profile` scenarios of
    `crates/sandbox-instabox/tests/runtime_boundary.rs` and its fixture.
    Option D here changes the launch form of that command, and option C here
    can move `check` of that test to the product builder. The login startup
    item also cites the launcher `image::root_command` as evidence that the
    isolated Python of each image scrub step starts after InstaBox login
    startup. Whichever change lands second keeps the other. Neither item
    waits for the other.
  - `plans/follow-ups/boat-restored-cleanup-drive-exit-untested.md`: a
    weaker link, the same test file. Its option A adds a restored-cleanup
    case, which
    `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore_tests.rs`
    runs through `run_restore_fixture`. Option C here replaces the copied
    launch form of that function (`terminal_restore_tests.rs:38-39`). The
    changes do not conflict.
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
  - `plans/follow-ups/instabox-desktop-listener-rule.md`: the same test
    files, `crates/sandbox-instabox/tests/runtime_boundary.rs` and its
    `fixture.py`. Its options B, C, and D change the listener tests
    (`runtime_boundary.rs:41-60`) and the `tcp-` scenarios
    (`fixture.py:79-84`), and option C here can move `check` (`:8-33`) to
    the product launcher. Whichever change lands second keeps the other.
    Neither item waits for the other.
  - `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`: the same
    class in the Agent37 tests. Its fake server answers commands by helper
    name, and its real-account tests build their own inputs. An offline
    executor for one adapter could serve both. Neither item waits for the
    other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: a weaker
    link, the same test file,
    `crates/sandbox-boat/tests/boat_control/terminal_lifecycle_tests.rs`. Its
    fix can move the line `:72` that this item cites. Neither item waits for
    the other.
- **Recommendation:** D. It removes the duplicate launcher and proves the
  product command once, for every trusted helper.
- **Action:** fix after merge, apply D, because the problem is in launcher
  and test code that the branch that found it did not change.
