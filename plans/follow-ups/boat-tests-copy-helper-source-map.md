# Real-UID tests copy the helper source map

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds a problem outside the scope that the finding check of review
  finding 22 found at
  `crates/sandbox-boat/tests/trusted_runtime/helper_sources.rs:9`.
- **Location:** `crates/sandbox-boat/tests/trusted_runtime/helper_sources.rs:9-34`,
  `crates/sandbox-boat/src/trusted_runtime/manifest.rs:96-145`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/loader.py:81-100`,
  `crates/sandbox-boat/tests/trusted_runtime/fixture.rs:85`.
- **Reason:** Neither the test source map nor the production manifest
  changed in the reviewed range, so the review left the gap outside its
  scope.

- **Terms:**
  - **Trusted bundle:** the `bundle.json` that each trusted attempt stages.
    `Bundle::new` builds it with the base64 source of each helper module, at
    `manifest.rs:96-145`.
  - **Real-UID tests:** the tests under
    `crates/sandbox-boat/tests/trusted_runtime/` that run the trusted
    helpers as root and as real accounts through passwordless `sudo`.
  - **Exit 49:** the exit code of the trusted loader for any unexpected
    error, at `loader.py:95-100`. The adapter treats it as a failed helper.
- **Background:**
  - `Bundle::new` lists 11 sources, at `manifest.rs:104-143`: `common`,
    `process`, `files`, `writer`, `cleanup`, and six terminal modules.
  - The production loader reads each module from `bundle['sources']` by
    name, at `loader.py:81-92`. It loads `common`, `process`, and `files`
    for every action, and the six terminal modules for `terminal-*`
    actions. A missing name raises an error, and the loader exits with 49.
  - The real-UID tests build their bundles from `helper_sources::sources()`,
    at `tests/trusted_runtime/helper_sources.rs:9-34`. It is a hand-written
    copy of the same 11 entries. `tests/trusted_runtime/fixture.rs:85` puts
    it into each test bundle.
  - The image helpers had the same kind of copy. Commit `3004710` of
    2026-11-28 made one constant for production and tests:
    `BoatSandboxBackend::IMAGE_HELPER_SOURCE`, a `#[doc(hidden)]` public item
    at `crates/sandbox-boat/src/backend/image_scrub.rs:19-31`.
    `tests/trusted_runtime/image_fixture.rs:30` and `:41` load it.
- **Problem:** A module that is missing from the production map passes every
  real-UID test, because the tests use their own copy. In production, each
  action that loads that module fails with exit 49.
- **Impact if no action:** A refactor that adds or renames a helper module
  can break each process, file, or terminal action on Boat while the default
  gate passes. Only a live Boat test would show it.
- **Root question:** How do the real-UID tests load the exact helper sources
  that production ships?
- **Options:**
  - **A.** Expose the production source map through one `#[doc(hidden)]`
    public function, as `IMAGE_HELPER_SOURCE` exposes the image source.
    `helper_sources.rs` then calls it and keeps only `LOADER`.
    Effort: Small.
  - **B.** Add a test that compares the test map with the production map. It
    keeps two lists, and it is a test for the class, so it needs the user.
    Effort: Small.
  - **C.** Move the real-UID tests into the crate, so that they call
    `Bundle::new` directly. The unit test binary then needs passwordless
    `sudo` and a copy of the namespace harness `namespace_python`, at
    `crates/sandbox-boat/tests/trusted_runtime/terminal_fixture.rs:174`.
    Effort: Medium.
- **Left out:**
  - A loader that skips a missing module. It hides the defect, and the
    action then fails later with a `NameError`.
  - Change nothing. A missing module stays invisible to the gate.
- **Wider fix:** A. The tests then use the production map, so no copy can
  drift.
- **Previous examples:** Before commit `3004710` of 2026-11-28, the image
  fixture loaded its own list of image modules. A review of 2026-11-28
  showed that a shipped cache command without the `paths` module passed the
  fake-server and real-UID tests. The real command stopped with a
  `NameError`, and the image loader turned it into exit 49.
- **Related:**
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    class. Tests copy a product launch piece instead of using it. Its option
    B exposes the launcher builder through a `#[doc(hidden)]` function, as
    option A here does for the source map. Do both in one branch.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: its option B
    adds a shared stop module to the trusted bundle. Until option A here
    lands, that change must add the module to both lists by hand.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    loader, `loader.py`. If its option B adds a helper module, the copied
    source map must get it too, until option A here lands.
  - `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`: the
    same cause in the Agent37 tests, which run helpers with inputs that the
    tests build themselves. Neither item waits for the other.
- **Recommendation:** A. It removes the copy with one small change, as the
  image helpers already do.
- **Action:** fix after merge, apply A, because the problem is in test and
  manifest code that the reviewed range did not change.
