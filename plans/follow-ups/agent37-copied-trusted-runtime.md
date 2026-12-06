# Agent37 runs its own copy of shared helpers

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. It records decision 2 of the
  Agent37 adapter plan, "Trusted helper source", of 2 December 2026, and the
  copy exception of its test module.
- **Location:** `crates/sandbox-agent37/src/trusted_runtime/`,
  `crates/sandbox-agent37/src/lib.rs:17-23`,
  `crates/sandbox-agent37/tests/trusted_runtime/entry.rs:3-12`,
  `crates/sandbox-agent37/tests/trusted_runtime/mod.rs:9`,
  `crates/sandbox-agent37/src/runtime/file.rs:25`,
  `crates/sandbox-agent37/src/runtime/terminal_action.rs:18-24`,
  `crates/sandbox-agent37/src/runtime/resize.rs:15-23`,
  `crates/sandbox-agent37/README.md` (section "Trusted Runtime" and the copy
  rule under "Development"), `crates/sandbox-runtime-assets/src/lib.rs:1-8`.
- **Reason:** The shared helpers are not on `main` yet. Their source commit
  `0a409dd` exists only on the unmerged branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`.

- **Terms:**
  - **Trusted helpers:** the root Python scripts and their Rust codecs that
    bootstrap a sandbox and run processes, terminals, file transfers, and
    image scrubs. Agent37 runs them through root exec.
  - **Shared-helper branch:** `calummoore/instabox-shared-helpers-and-fixes-n11o`.
    At its commit `0a409dd`, `crates/sandbox-runtime-assets/src/trusted_runtime/`
    holds Boat's helpers, moved into the shared crate with fixes.
  - **Swap:** the change that deletes the Agent37 copy and imports the
    helpers from `sandbox-runtime-assets`.
- **Background:**
  - Decision 2 of the Agent37 adapter plan, of 2 December 2026, chose the
    copy. The orchestrator decided it under the working mode that Cal set
    for that plan.
    - Copy only the `trusted_runtime` module of `0a409dd`: the sources under
      `crates/sandbox-runtime-assets/src/trusted_runtime/` and the tests under
      `crates/sandbox-runtime-assets/tests/trusted_runtime/`.
    - Take the atomic writer and its reconciler from `sandbox-runtime-assets`
      on `main`, where they are identical.
    - Edit no copied file, and put all Agent37 code in separate modules.
    - Replace the copy with `sandbox-runtime-assets` when the shared helpers
      reach `main`. This item is that replacement.
  - The decision rejected these alternatives. Waiting for the shared helpers
    blocks the adapter for an unknown time. Stacking on the shared-helper
    branch brings InstaBox changes into the adapter branch. A pinned git
    dependency on `0a409dd` adds a second crate with the same name and breaks
    when that commit is rebased. Boat's helpers on `main` carry three known
    High defects. New helpers have no review history.
  - A `diff -r` on 2 December 2026 against `git archive 0a409dd` found the
    sources byte-identical. The copy has about 4,000 lines of sources and unit
    tests and about 4,300 lines of integration tests.
  - The copied tests have one edit: `tests/trusted_runtime/mod.rs:9` adds
    `mod image_mount_tests;`, because the copied fixtures are private to that
    module. The other files of that directory that `0a409dd` lacks are Agent37
    tests: `entry.rs`, `local_tests.rs`, `port_guard_tests.rs`,
    `terminal_transfer_tests.rs`, `image_mount_tests.rs`, and their Python
    fixtures. `image_mount_tests.rs` uses the copied fixtures `fixture.rs`,
    `image_fixture.rs`, and `terminal_fixture.rs`.
  - `tests/trusted_runtime/entry.rs:3-12` compiles the copied tests against
    the copy. It declares `extern crate self as sandbox_runtime_assets;` and
    includes `../../src/trusted_runtime/mod.rs` with a `#[path]` attribute.
  - `src/lib.rs:17-23` declares the copy with `#[expect(dead_code)]` for
    eight unused copied items: `WRITE_REVOKED`, `TERMINAL_DELIVERY_UNKNOWN`,
    `RECONCILIATION_FAILED`, `image::MEASURE`, `layout::DEFAULT_WORKLOAD_USER`,
    `layout::DRIVE_PATHS`, `RuntimeLayout::terminal_storage_path`, and
    `TerminalIdentity::log_path`. `layout::DRIVE_PATHS` became unused on
    2 December 2026, when the Agent37 image scrub moved to absent drive
    paths below its state root.
  - About 20 Agent37 modules import `crate::trusted_runtime`. Four places
    include copied helper sources by path: `src/runtime/file.rs:25` and
    `src/runtime/terminal_action.rs:24` include `loader.py`,
    `src/runtime/terminal_action.rs:20` includes `terminal_storage.py`, and
    `src/runtime/resize.rs:19` includes `process.py`. That last include
    builds the hidden public constant
    `Agent37SandboxBackend::RESIZE_PROCESS_SOURCE`, which the Linux resize
    fixture also stages (`tests/trusted_runtime/local_tests.rs:79`). The
    Agent37 tests also include copied sources by path, for example
    `tests/trusted_runtime/local_tests.rs:24-32`.
  - On `main`, `crates/sandbox-runtime-assets/src/lib.rs` exports only
    `REGULAR_FILE_WRITE` and `REGULAR_FILE_CLEANUP`. At `0a409dd` it also
    declares `pub mod trusted_runtime;`, but `loader.py`, `process.py`, and
    `terminal_storage.py` stay private there. For example, `command.rs:9`
    holds `LOADER` as a private constant.
  - Decision 2 also asked to record the open defects that the copy inherits.
    These items record the same defects in the shared helpers of
    `sandbox-runtime-assets`, which Boat and InstaBox run:
    - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`
    - `plans/follow-ups/boat-close-wait-misses-final-sync.md`
    - `plans/follow-ups/boat-capture-completion-can-report-failed.md`
    - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`
    - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`
    - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md` lists the
    defects that the Agent37 work found in the copy.
  - Three open items exist only on the shared-helper branch at `0a409dd`. They
    also apply to the copy:
    - `image-scrub-removes-unacknowledged-write-staging` (High): a write that
      exits 0 publishes `finished` and removes its fence at once. An image
      scrub before the adapter receives that exit removes the bundle that
      reconciliation needs. The adapter then returns `FileWriteUnconfirmed`
      for a write that committed.
    - `image-scrub-removes-export-chunks-before-download` (Medium): the `read`
      action publishes `finished` before the adapter downloads the chunks. An
      image scrub in that window removes them, and the read fails.
    - `trusted-helpers-lack-one-directory-api` (Medium): each helper builds
      its own path walk with its own checks, and `clean_attempt` removes
      directories by full path.
  - Four items on this branch do not apply to the copy, because the
    shared-helper branch fixed them before `0a409dd`, in commits `f42721a` and
    `e463cdb`: `boat-file-staging-lacks-completion-record.md`,
    `boat-recorder-end-check-misses-staged-output.md`,
    `boat-scrub-misses-subordinate-id-processes.md`, and
    `boat-tests-copy-helper-source-map.md`.
- **Problem:** The Agent37 crate carries its own copy of about 8,300 lines of
  trusted helper code. Boat has another copy on `main`, and the shared-helper
  branch has a third. A fix in one copy does not reach the others.
- **Impact if no action:** Each helper fix must be made up to three times, and
  the copies drift. The Agent37 adapter keeps each inherited defect until
  someone ports its fix by hand. Each new Agent37 module that includes a
  copied source by path, or overrides a copied function as
  `src/runtime/helpers/resize_process.py` does, adds work to the swap.
- **Root question:** How does the Agent37 adapter run one maintained copy of
  the trusted helpers?
- **Options:**
  - **A.** Keep the copy, and copy the shared module again after each shared
    fix. Record the new source commit in the README and save a byte
    comparison. Effort: Small for each copy, and the work repeats. Between
    two copies, the code still drifts.
  - **B.** Make the swap after the shared helpers reach `main`. Effort:
    Medium.
    - Compare the shared module on `main` with `0a409dd`:
      `git diff 0a409dd main -- crates/sandbox-runtime-assets/src/trusted_runtime`.
      Each later change changes Agent37 behaviour, so check it against the
      Agent37 wrappers.
    - Export `loader.py`, `process.py`, and `terminal_storage.py` from the
      shared crate as public source constants. Use them at the four
      include sites above.
    - Delete `crates/sandbox-agent37/src/trusted_runtime/` and the
      `#[expect(dead_code)]` block. Import
      `sandbox_runtime_assets::trusted_runtime` in its place.
    - Delete the copied tests, because the shared crate runs them. Keep the
      Agent37 tests and the copied fixtures that they use, or move
      `image_mount_tests.rs` into the shared test suite. Remove the
      `extern crate self` shim, and register `image_mount_tests` without the
      copied `mod.rs`.
    - Replace the README section "Trusted Runtime" and the copy rule under
      "Development". Then run `cargo xtask check`.
- **Left out:**
  - A pinned git dependency on `0a409dd`: decision 2 rejected it for the
    reasons above, and they still hold.
  - A move of the Agent37 copy into `sandbox-runtime-assets` on `main` first:
    the shared-helper branch makes the same move with more fixes, so the two
    changes conflict. B is better on every point.
- **Wider fix:** B. One copy in one crate removes the drift.
- **Previous examples:** Commit `3004710` of 2026-11-28 fixed a drift between
  two copies of the drive-helper stop. `plans/follow-ups/image-scrub-rules-copied-per-provider.md`
  and `plans/follow-ups/boat-drive-helper-stop-not-shared.md` record the same
  class.
- **Related:**
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: its fixes go
    into the shared crate, and they reach Agent37 only through this swap.
  - The six inherited items above: their fixes reach the Agent37 copy only
    through this swap. Neither side waits for the other. They are
    `plans/follow-ups/boat-unrun-attempt-staging-stays.md`,
    `plans/follow-ups/boat-close-wait-misses-final-sync.md`,
    `plans/follow-ups/boat-capture-completion-can-report-failed.md`,
    `plans/follow-ups/boat-drive-helper-stop-not-shared.md`,
    `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`,
    and `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`.
  - `plans/follow-ups/agent37-exec-command-text-carries-caller-data.md`: a
    keyed bundle digest changes the shared loader, so that work is simpler
    after this swap. Neither item waits for the other.
  - `plans/follow-ups/shared-recorder-shell-start-failures.md`: its fix
    changes the shared recorder, and it reaches Agent37 through this swap.
  - `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py`:
    since 5 December 2026, its credential-file check refuses a credential
    path that the workload cannot reach. It counts a path as absent only
    after `FileNotFoundError` or `NotADirectoryError`. The Agent37 copy
    keeps the old `os.path.exists` check, and
    `plans/follow-ups/copied-helper-defects-found-by-agent37.md` records
    that gap. This swap brings the fix, and so the new refusal, to Agent37
    image preparation.
  - `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`: its
    option C builds an offline executor on the harness of
    `tests/trusted_runtime/`, which option B here partly deletes, and it
    uses `RESIZE_PROCESS_SOURCE`, whose include option B moves. Neither item
    waits for the other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: the Agent37
    copy also runs `terminal-init` before `terminal-identity`. When this item
    moves Agent37 to the shared helpers, option B there also removes that
    call. Neither item waits for the other.
- **Recommendation:** B. It ends the drift and keeps every Agent37 wrapper.
- **Action:** fix after merge, apply B, because the shared helpers must reach
  `main` before the swap can import them.
