# Real-UID tests copy the helper source map

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds a problem outside the scope that the finding check of review
  finding 22 found then at
  `crates/sandbox-boat/tests/trusted_runtime/helper_sources.rs:9`. The copy
  of three bundle layout fields joined it on 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- **Location:** `crates/sandbox-runtime-assets/tests/trusted_runtime/helper_sources.rs:9-34`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:152-205`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:86-105`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:89-92`.
- **Reason:** Neither the test source map nor the production manifest
  changed in the reviewed range, so the review left the gap outside its
  scope.

- **Terms:**
  - **Trusted bundle:** the `bundle.json` that each trusted attempt stages.
    `Bundle::new` builds it, at `manifest.rs:152-173`. It takes the base64
    source of each helper module from the public function `source_map()`, at
    `manifest.rs:175-205`.
  - **Real-UID tests:** the tests under
    `crates/sandbox-runtime-assets/tests/trusted_runtime/` that run the
    trusted helpers as root and as real accounts through passwordless `sudo`.
    Boat's real-account target `crates/sandbox-boat/tests/trusted_runtime/`
    keeps only its image token tests. It reuses the shared fixture modules,
    `helper_sources.rs` included, through `#[path]`
    (`crates/sandbox-boat/tests/trusted_runtime/mod.rs:8-18`).
  - **Exit 49:** the exit code of the trusted loader for any unexpected
    error, at `loader.py:100-105`. The adapter treats it as a failed helper.
- **Background:**
  - `source_map()` lists 11 sources, at `manifest.rs:177-201`: `common`,
    `process`, `files`, `writer`, `cleanup`, and six terminal modules.
    `Bundle::new` calls it, at `manifest.rs:167`.
  - The production loader reads each module from `bundle['sources']` by
    name, at `loader.py:86-97`. It loads `common`, `process`, and `files`
    for every action, and the six terminal modules for `terminal-*`
    actions. A missing name raises an error, and the loader exits with 49.
  - The real-UID tests build their bundles from `helper_sources::sources()`,
    at `crates/sandbox-runtime-assets/tests/trusted_runtime/helper_sources.rs:9-34`.
    It is a hand-written copy of the same 11 entries.
    `crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:89` puts
    it into each test bundle.
  - The same test bundle also copies three layout fields with Boat's values:
    `write_temp_prefix`, `terminal_schema`, and `terminal_process_name`
    (`fixture.rs:90-92`). The helpers read them
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:76`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_identity.py:7`,
    `:11`). In production, `Bundle::new` takes them from a validated
    `RuntimeLayout` (`manifest.rs:168-170`).
  - The image helpers had the same kind of copy. Commit `3004710` of
    2026-11-28 made one constant for production and tests,
    `BoatSandboxBackend::IMAGE_HELPER_SOURCE`. On 1 December 2026, the
    helpers moved into `sandbox-runtime-assets`, and two functions replaced
    that constant:
    - The public function `image::helper_source` joins the shared image
      modules and an adapter extension
      (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:11-26`).
    - The `#[doc(hidden)]` public function
      `BoatSandboxBackend::image_helper_source()` gives Boat's production
      source, with Boat's token module
      (`crates/sandbox-boat/src/backend/image_scrub.rs:22-27`).
    - The shared fixture loads `image::helper_source("")`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_fixture.rs:16`,
      `:42`). Boat's token tests load
      `BoatSandboxBackend::image_helper_source()`
      (`crates/sandbox-boat/tests/trusted_runtime/image_storage_tests.rs:14`).
- **Problem:** A module that is missing from the production map passes every
  real-UID test, because the tests use their own copy. In production, each
  action that loads that module fails with exit 49. A layout field that
  `Bundle::new` drops or renames also passes every real-UID test, for the
  same reason.
- **Impact if no action:** A refactor that adds or renames a helper module
  can break each process, file, or terminal action on Boat while the default
  gate passes. Only a live Boat test would show it.
- **Root question:** How do the real-UID tests load the exact bundle, with
  its helper sources and layout fields, that production builds?
- **Options:**
  - **A.** Build each test bundle with the production builder, and keep the
    test's own manifest. Effort: Small.
    - Since 1 December 2026, `Bundle::new` and `source_map()` are public in
      `sandbox-runtime-assets`, as `image::helper_source` is for the image
      source.
    - `Bundle::new` takes a typed `Manifest`, and `Manifest` derives
      `Serialize` but not `Deserialize`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:14-17`,
      `:154-159`). The 37 `Fixture::attempt` calls pass JSON values
      (`fixture.rs:67`), and no `Manifest` variant can hold some of them.
      For example,
      `crates/sandbox-runtime-assets/tests/trusted_runtime/marker_publication_tests.rs:13`
      passes `{"operation": "process"}` with no command.
    - So the fixture builds a `RuntimeLayout` with its own temporary paths.
      It calls `Bundle::new` with that layout and a placeholder manifest,
      serializes the bundle to a JSON value, and puts the test's JSON
      manifest into its `manifest` field. The sources and the layout fields
      then come from production, and each test keeps its own manifest.
    - `helper_sources.rs` then keeps only `LOADER`.
  - **B.** Add a test that compares the test map with the production map. It
    keeps two lists, and it is a test for the class, so it needs the user.
    Effort: Small.
- **Left out:**
  - Move the real-UID tests into the crate of `Bundle::new` as unit tests,
    so that they call `Bundle::new` directly. The unit test binary then needs
    passwordless `sudo` and a copy of the namespace harness
    `namespace_python`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_fixture.rs:211-230`).
    Since 1 December 2026, the tests are integration tests of
    `sandbox-runtime-assets`, where `Bundle::new` is public
    (`manifest.rs:152-173`). So option A reaches the same builder without
    the move.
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
    B exposes the launcher builder through a `#[doc(hidden)]` function. The
    source map that option A here uses is already public. Do both in one
    branch.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: its option B
    adds a shared stop module to the trusted bundle. Until option A here
    lands, that change must add the module to both lists by hand.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    loader, `loader.py`. If its option B adds a helper module, the copied
    source map must get it too, until option A here lands.
- **Recommendation:** A. It removes the copy with one small change, as the
  image helpers already do.
- **Action:** fix after merge, apply A, because the problem is in test and
  manifest code that the reviewed range did not change.
