# CI Python is newer than the test minimum

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Test.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, review round 1
  finding 6 and its finding check. A review of this branch found a fixture
  that needed Python 3.12. The branch fixed it with `ctypes` in commit
  `e463cdb` and wrote the 3.10 minimum into the README. The final call of
  1 December 2026 asks the user whether CI runs on that minimum.
- **Location:** `.github/workflows/ci.yml:15`,
  `crates/sandbox-runtime-assets/README.md:144-145`.
- **Reason:** Options A and B change the CI runner or the documented test
  prerequisite, and a stricter gate is a choice for the user.

- **Terms:**
  - **Gate:** the checks that CI runs for each pull request and each push to
    `main` (`.github/workflows/ci.yml:37-56`), ending with
    `cargo xtask check`.
  - **Real-account tests:** the tests of the `trusted_runtime` test target of
    `sandbox-runtime-assets`. They run the shipped helpers and their fixtures
    with the host `/usr/bin/python3`, as root and as separate Linux accounts.
  - **Runner image:** the GitHub-hosted machine image that `runs-on` selects.
- **Background:**
  - CI runs the gate on `runs-on: ubuntu-latest`
    (`.github/workflows/ci.yml:15`). GitHub moves that label to newer Ubuntu
    releases over time.
  - Ubuntu 22.04 ships Python 3.10 as `/usr/bin/python3`, and Ubuntu 24.04
    ships Python 3.12. GitHub hosts both as the images `ubuntu-22.04` and
    `ubuntu-24.04`. GitHub also retires old images: it retired
    `ubuntu-20.04` in April 2025.
  - The README of `sandbox-runtime-assets` says that the real-account tests
    "need Linux, passwordless `sudo`, Python 3.10 or later at
    `/usr/bin/python3`, and `/usr/bin/unshare`"
    (`crates/sandbox-runtime-assets/README.md:144-145`). Commit `e463cdb` of
    1 December 2026 added the version, when it fixed the namespace fixture
    below.
  - Two terminal tests need Python 3.10. In
    `crates/sandbox-runtime-assets/tests/trusted_runtime/`,
    `terminal_recorder_faults.py:68` uses `fcntl.F_SETPIPE_SZ`, and
    `terminal_transcript_failure.py:17` uses `fcntl.F_GETPIPE_SZ`. Python
    added both constants in 3.10.
  - A review of this branch on 1 December 2026 found a fixture that needed
    Python 3.12. `image_process_fixture.py` called `os.unshare` and
    `os.setns`, which Python added in 3.12. On Python 3.10 or 3.11, the probe
    failed before it reached the code under test. A review found it, not the
    gate. Commit `e463cdb` replaced both calls with `ctypes` calls
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:32-41`).
  - Much of the test Python is text inside Rust strings, for example the
    `root_python` scripts of the real-account tests. A tool that reads only
    the Python files does not see that code.
- **Problem:** The gate runs on a Python that is newer than the documented
  test minimum. A test that needs a newer Python passes CI, but it fails on a
  host that meets the README. The namespace fixture above was one such test.
- **Impact if no action:** A host that meets the documented prerequisites can
  fail the default gate during fixture setup. Each new test that uses a newer
  Python feature adds one more place that a later pin must fix.
- **Root question:** How does the gate prove that the tests run on the
  documented minimum Python?
- **Options:**
  - **A.** Pin the CI runner to `ubuntu-22.04`, whose `/usr/bin/python3` is
    3.10, the README minimum. A test that needs a newer Python then fails
    CI. Effort: Medium.
    - Cost: the gate runs on an older image. Each step of the gate must pass
      there once, for example the namespace and PTY tests, so the effort is
      Medium.
    - Cost: GitHub retires runner images, as it retired `ubuntu-20.04` in
      April 2025. When it retires `ubuntu-22.04`, the pin must move to a
      newer image, and the README minimum must move with it.
  - **B.** Raise the README minimum to Python 3.12, and pin the CI runner to
    `ubuntu-24.04`, whose `/usr/bin/python3` is 3.12. Effort: Small.
    - Cost: a host with Python 3.10 or 3.11, such as Ubuntu 22.04, no longer
      meets the prerequisite.
  - **C.** Keep `ubuntu-latest` and the README minimum. A review must find
    each test that needs a newer Python. Effort: Small.
    - Cost: the class stays open, and the runner can move to a newer Python
      at any time.
  - The options are not in effort order. A comes first, because it is the
    wider fix and the recommendation.
- **Left out:**
  - A second CI job on the minimum image, beside `ubuntu-latest`. No
    requirement of the gate differs between the two images, so one pinned
    job gives the same proof at half the cost.
  - A scanner that looks for Python features newer than the minimum. It
    cannot see the Python code that the tests keep in Rust strings.
  - A pinned interpreter, such as one that `actions/setup-python` installs.
    The helpers and the fixtures run `/usr/bin/python3` as root, so another
    interpreter does not test what the README requires.
  - Skip a test on an older Python. The gate then passes without the check.
- **Wider fix:** A. CI then runs on the documented minimum, so the gate finds
  each test that needs a newer Python.
- **Previous examples:**
  - A review of this branch on 1 December 2026 found a namespace fixture
    that needed Python 3.12. Commit `e463cdb` fixed it with `ctypes`.
  - The two terminal tests that need Python 3.10, which set the README
    minimum.
- **Related:**
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    the same kind of cause, a Python that is older than the code needs. That
    item covers the Python of the sandbox image, and this item covers the
    Python of the test host. The fixes stay separate. Neither item waits for
    the other.
  - `plans/follow-ups/boat-stall-tests-race-and-skip-close.md`: the same
    fixture file, `terminal_recorder_faults.py`. Its stall hook sets the
    pipe size with `fcntl.F_SETPIPE_SZ` (`:68`), one of the two places that
    need Python 3.10. Its option A rewrites that hook, so the new hook must
    keep to the README minimum. Under option A here, CI checks that. Neither
    item waits for the other.
  - `plans/follow-ups/boat-capture-completion-can-report-failed.md`: a weak
    link. Its option D adds a full-disk test on the pattern of
    `terminal_transcript_failure.py`, which uses `fcntl.F_GETPIPE_SZ`, a
    Python 3.10 constant. That test must keep to the README minimum too.
    Neither item waits for the other.
- **Recommendation:** A. CI then runs on the documented minimum, and the
  prerequisite does not change. B is the cheaper choice if the user accepts
  the higher minimum.
- **Action:** ask the user, because option A adds a stricter gate, and the
  outcome rules leave that choice to the user. Option C keeps both the gate
  and the prerequisite.
