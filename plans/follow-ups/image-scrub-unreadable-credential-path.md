# Image scrub accepts an unreadable credential path

- **Severity:** High. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Security.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 1, finding 47,
  and its finding check. The check added option D, the `NotADirectoryError`
  rule of option A, and the deliberate change of the `credential_links`
  expectation.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:12`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:80-82`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:86-89`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_paths.py:40-44`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:287-301`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:313-339`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_tests.rs:31-47`,
  `crates/sandbox-instabox/src/backend/image_scrub.rs:78`,
  `crates/sandbox-boat/src/backend/image_scrub.rs:56`.
- **Reason:** Option A adds a new refusal of image preparation and
  deliberately reverses a test expectation that an earlier review added on
  purpose, and option D keeps that case, so the user must choose.

- **Terms:**
  - **Image scrub:** the preparation step that checks and removes sensitive
    state before a caller saves the sandbox as a snapshot.
  - **Workload account:** the restricted sandbox account that runs caller
    code.
  - **Shared helper:** the trusted Python helper source in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/`. Boat and
    InstaBox run it. Agent37 runs its own copy, and E2B runs its own shell
    script.
- **Background:**
  - InstaBox and Boat run the shared image scrub before they report that a
    source is ready for capture. The quiesce step is `image::QUIESCE` at
    `crates/sandbox-instabox/src/backend/image_scrub.rs:78` and
    `crates/sandbox-boat/src/backend/image_scrub.rs:56`.
  - `image_quiesce` (`image_scrub.py:86-89`) stops the workload and then
    runs `image_clean_workload` as the workload account through
    `image_as_workload`.
  - `image_clean_workload` checks the three names of
    `IMAGE_CREDENTIAL_FILES` (`image_scrub.py:12`): `.git-credentials`,
    `.netrc`, and `.ssh/id_rsa`, under the workload home. It raises
    `ValueError` when `os.path.exists` is true (`:80-82`).
  - Any exception in that workload child fails preparation.
    `image_as_workload` exits 49 in the child on any exception, and the
    parent then raises `ValueError`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_accounts.py:33-44`).
    The image loader then exits 49 (`image_loader.py:14-15`). The adapters
    map that exit to `ImageScrubFailed`
    (`crates/sandbox-instabox/src/backend/image_scrub.rs:102-106`,
    `crates/sandbox-boat/src/backend/image_scrub.rs:63-65`). So a
    `PermissionError` that the check does not catch already fails
    preparation, with no new error path.
  - `os.path.exists` returns false for every `OSError`, also for "permission
    denied". `image_scrub.py:81` is the only `os.path.exists` in the shared
    helpers. `image_entry` (`image_paths.py:40-44`) already treats only
    `FileNotFoundError` as absent.
  - The check follows symlinks, as the E2B rule `test ! -e` does. Commit
    `3004710` of 2026-11-28 made Boat follow them. That commit is on the
    branch `calummoore/boat-parity-lifecycle-and-images-sdai`. `main` holds
    it in the squash commit `2a2ac83` (#25), as it holds `ab7a58c`.
  - The real-account test
    `image_quiesce_checks_credential_file_targets_through_symlinks`
    (`image_process_tests.rs:43-47`) runs the fixture case
    `credential_links` (`image_process_fixture.py:313-339`). Its last case
    (`:329-339`) points `.netrc` at a file in a `root:root` directory of mode
    `0750` outside the workload home. It expects the quiesce step to succeed
    with `__SANDBOX_IMAGE_QUIESCED__`. Commit `ab7a58c` of 2026-11-29, a
    fix of the Boat image scrub review on the same Boat branch, added that
    case. It proves that the
    check runs as the workload. It is not a product rule that a protected
    target must pass.
  - The test `image_scrub_refuses_workload_credential_files_and_environment`
    (`image_process_tests.rs:31-35`) runs `scrub_credentials`
    (`image_process_fixture.py:287-301`). It covers readable files only.
  - The real-account cases run in the `trusted_runtime` test target of
    `sandbox-runtime-assets`, for example
    `cargo test --locked -p sandbox-runtime-assets --test trusted_runtime credential`.
    They need passwordless `sudo -n`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:54`).
  - The image scrub fails closed. It refuses capture and never deletes or
    repairs the caller's files. `docs/sandbox-image-contract.md` says:
    "Preparation and recovery failures never implicitly destroy the
    caller-owned source."
- **Problem:** A setup command can set `~/.ssh` to mode `0000`. The
  workload then cannot reach `~/.ssh/id_rsa`, `os.path.exists` returns
  false, and the scrub reports success with the key still on disk. Real-account
  checks of the identical Agent37 copy on 2 December 2026 reproduced this.
- **Impact if no action:** A credential file can survive image preparation
  and become part of a snapshot. A consumer that obtains the saved storage
  can then use that credential.
- **Root question:** How does image preparation prove that the known
  credential paths are clear before it permits capture?
- **Options:**
  - **A.** Query the file metadata as the workload, for example with
    `os.stat`, which follows symlinks. Accept absence only after
    `FileNotFoundError` or `NotADirectoryError`. Every other error fails
    preparation. Effort: Small.
    - `NotADirectoryError` must count as absent. Otherwise a home where
      `.ssh` is an ordinary file fails preparation.
    - Extend `scrub_credentials` with a permission failure: a `~/.ssh` of
      mode `0000` that holds `id_rsa` must exit 49.
    - Change the protected-target case of `credential_links`
      (`image_process_fixture.py:329-339`) on purpose, from success to exit
      49. Under A, a symlink to a target that the workload cannot reach
      fails preparation, also outside the home.
    - The shared Python rule then becomes stricter than the E2B rule
      `test ! -e` (`crates/sandbox-e2b/src/backend/image_realization.rs:66-68`).
      Update the credential entry of
      `plans/follow-ups/copied-helper-defects-found-by-agent37.md` and the
      Related notes of `plans/follow-ups/image-scrub-rules-copied-per-provider.md`
      to say so.
    - Cost: a caller with an unreachable credential path, for example a
      protected symlink target, gets a new `ImageScrubFailed`.
  - **B.** Check the credential metadata as root after the workload stop.
    Keep the symlink behaviour and the workload account for the other
    cleanup steps. A clean but restricted directory then passes. Effort:
    Medium.
    - Cost: root follows symlinks that the workload controls. That weakens
      the workload boundary that commit `ab7a58c` pinned.
    - The protected-target case of `credential_links` also becomes a
      refusal, because root can read the target.
  - **C.** Put the credential check in one trusted helper that every adapter
    runs: Boat, InstaBox, E2B, and Agent37 after its move to the shared
    helpers. Effort: Large. It changes E2B and needs a review of the E2B and
    Agent37 behaviour.
  - **D.** Run the check as the workload, and walk each credential path from
    the home one part at a time with `lstat`. Effort: Medium.
    - A part inside the home that the workload cannot reach fails
      preparation.
    - The walk follows a symlink. When the workload cannot reach the
      target of a symlink outside the home, the check accepts it, as
      `credential_links` expects today.
    - "File not found" and "not a directory" count as absent.
    - Cost: more helper code than A, with relative and chained links. A
      link to an unreadable credential outside the home still passes, but
      the snapshot holds that target file anyway.
    - D also refuses an unreachable path inside the home that the E2B
      `test ! -e` lines accept. So D needs the same two follow-up updates as
      A.
- **Left out:**
  - Delete the credential files during the scrub. It changes the caller's
    files and breaks the fail-closed rule.
  - A shared absence rule for all trusted helpers. `image_scrub.py:81` is
    the only `os.path.exists` in the shared helpers, and `image_entry`
    already treats only "file not found" as absent.
- **Wider fix:** C. One implementation applies one absence rule for every
  adapter. Option B of `plans/follow-ups/image-scrub-rules-copied-per-provider.md`
  already holds that move.
- **Previous examples:** The Agent37 work recorded the same failure in its
  copy and in the E2B shell check, in
  `plans/follow-ups/copied-helper-defects-found-by-agent37.md`. The move of
  the Boat helpers into `sandbox-runtime-assets` on this branch brought the
  failure to InstaBox.
- **Related:**
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the same
    defect in the Agent37 copy and in E2B. When this item lands, its
    credential entry must say that the shared helper is fixed, and that only
    the Agent37 copy and E2B keep the gap. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the wider
    fix, option C here. When option A, B, or D here lands, its Related
    notes must say that the shared Python rule is stricter than the E2B
    rule. Neither item waits for the other.
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: the Agent37 copy
    gets this fix only through that swap.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: no doc states
    the credential-file step. If that item adds the doc text, it must state
    the absence rule that this item chooses.
  - `plans/follow-ups/image-cache-refusal-test-accepts-late-failure.md`: a
    weaker link, the same function, `image_clean_workload`. The changes do
    not conflict.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link. Option D here adds one more path walk inside a helper, and that
    item gives the trusted helpers one directory API. If that API exists
    first, D uses it. Neither item waits for the other.
- **Recommendation:** A. It is the simplest rule that fails closed, and it
  keeps the workload boundary that commit `ab7a58c` protected. Choose D only
  if a symlink to a protected file outside the home must keep passing. C
  best protects the codebase, through the shared-rule item.
- **Action:** ask the user, because A adds a new refusal of image
  preparation and reverses the `credential_links` expectation that commit
  `ab7a58c` added on purpose, and D keeps that case at more cost.
