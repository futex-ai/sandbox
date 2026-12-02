# Image scrub file rules are copied per provider

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds the wider fixes B of review findings 19 and 21. The final call of
  2026-11-28 joined them into one follow-up with a fuller fixture.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/image_scrub.py:8-12`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_scrub.py:71-83`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_scrub.py:92-110`,
  `crates/sandbox-e2b/src/backend/image_realization.rs:63-69`,
  `crates/sandbox-runtime-assets/src/lib.rs:1-8`.
- **Reason:** The review fixed the Boat copy directly, and this wider fix
  changes the E2B scrub and the shared assets crate.

- **Terms:**
  - **Image scrub:** the preparation step that removes and checks credential
    state before a provider saves an image source.
  - **Temporary-entry rule:** remove each top-level entry of `/tmp` and
    `/var/tmp` that the workload owns, except names that start with a dot.
  - **Credential rule:** fail when the workload home holds
    `.git-credentials`, `.netrc`, or `.ssh/id_rsa`, or when one of five
    credential variables has a nonempty value.
  - **`sandbox-runtime-assets`:** the internal crate at
    `crates/sandbox-runtime-assets/` that holds trusted helper source for
    both adapters.
- **Background:**
  - E2B runs its scrub as a workload shell script, `QUIESCE_AND_SCRUB` at
    `image_realization.rs:22-70`. Its rule lines are these:
    - Line 65 removes the temporary entries:
      `find /tmp /var/tmp -mindepth 1 -maxdepth 1 ! -name '.*' -user "$sandbox_uid" -exec rm -rf -- {} +`.
    - Lines 66-68 run `test ! -e` for the three credential files. `test`
      follows symlinks.
    - Line 69 runs `test -z` over `GIT_ASKPASS`, `SSH_ASKPASS`,
      `SSH_AUTH_SOCK`, `AWS_ACCESS_KEY_ID`, and
      `GOOGLE_APPLICATION_CREDENTIALS`. So only a nonempty value fails.
      The test reads the environment of the scrub shell itself, which is the
      default environment of a new workload process.
  - Boat ports these rules to Python. `image_clean_workload` at
    `image_scrub.py:71-83` runs as the workload after the workload stop. It
    removes the temporary entries and skips dot names. It checks the
    credential files with `os.path.exists`, and then it cleans caches.
  - `image_credential_environment` at `image_scrub.py:92-95` fails on a
    nonempty listed variable. `image_scrub` applies it to each live workload
    process at `image_scrub.py:105-110`. It runs as root and reads
    `/proc/<pid>/environ`, because each Boat scrub step runs as root, at
    `crates/sandbox-boat/src/backend/image_scrub.rs:71-74`.
  - So both copies use the same names and the same nonempty test, but they
    read different environments. Boat workload processes start with a
    fresh environment, at `docs/boat-adapter.md:126-128`.
  - `docs/boat-runtime.md:221` says: "The scrub runs every E2B scrub step."
  - The first Boat port drifted from E2B in three details. It deleted hidden
    temporary entries. It refused an empty `SSH_AUTH_SOCK`. It refused a
    symlinked `~/.ssh`, which E2B accepts. Commit `3004710` of 2026-11-28
    fixed all three in Boat.
  - E2B tests assert only the script text, for example `! -name '.*'`, at
    `crates/sandbox-e2b/src/backend/_tests_/image_realization_tests.rs:126-133`.
  - Boat runs real-UID fixtures in
    `crates/sandbox-boat/tests/trusted_runtime/image_process_fixture.py`.
    The temporary cases are in `scrub_helpers` at lines 187-225. The
    credential cases are in `scrub_credentials`, `empty_credential`, and
    `credential_links`, from line 271.
  - `sandbox-runtime-assets` shares the file writer and the reconciler
    today, at `crates/sandbox-runtime-assets/src/lib.rs:5-8`. Its README at
    `crates/sandbox-runtime-assets/README.md` lists only these two assets.
    It says: "Keep helper invocation arguments and exit codes stable when
    extracting assets. Provider-specific changes belong in the owning
    adapter."
  - The verified transport call of 2026-11-04 says: "Share unchanged file
    assets through `sandbox-runtime-assets`." A design call of 2026-11-28
    read it as "only unchanged assets are shared", so the Boat terminal code
    stayed a Boat copy.
  - E2B already runs a trusted Python helper as the workload for cache
    cleanup, through `trusted_python::command_args`, at
    `crates/sandbox-e2b/src/backend/image_cache_cleanup.rs:12-26`.
- **Problem:** The temporary-entry rule and the credential rule have two
  copies in two languages, each with its own tests. A change to one copy
  does not reach the other, and the first Boat port drifted in three
  details.
- **Impact if no action:** A later change can again delete files that one
  provider keeps, or refuse a source that the other provider accepts. Only a
  review that reads both copies finds such a drift.
- **Root question:** How do the E2B and Boat scrubs apply one
  temporary-entry rule and one credential rule, so that a change reaches
  both providers?
- **Options:**
  - **A.** Keep both copies. Add a table test that runs the E2B lines and
    the Boat predicates on the same cases and requires the same verdict.
    Both texts must first move to a place that both crates can read, because
    `sandbox-boat` must not depend on `sandbox-e2b`. It is a test for the
    class, so it needs the user. Effort: Medium.
  - **B.** Put both rules into one shared trusted asset in
    `sandbox-runtime-assets`. Effort: Medium.
    - The asset holds the variable names, the file names, the nonempty
      test, the dot-name exclusion, and symlink following for the credential
      files.
    - The temporary-entry cleanup and the credential-file check run as the
      workload in both adapters. E2B runs them through `trusted_python` in
      place of lines 65-68 of its script. Boat calls them from
      `image_clean_workload`.
    - The environment predicate takes an environment as input. Each adapter
      keeps its own source: E2B passes the environment of its own workload
      process, and Boat passes each live workload process, read as root.
      So neither provider changes what it checks.
    - The two adapters load Python helper source in different ways. Boat
      joins its image helper files into one source,
      `BoatSandboxBackend::IMAGE_HELPER_SOURCE`
      (`crates/sandbox-boat/src/backend/image_scrub.rs:21-30`), and calls a
      named entry. E2B runs one whole script with its arguments through
      `trusted_python::command_args`, as the cache cleanup does
      (`crates/sandbox-e2b/src/backend/image_cache_cleanup.rs:16-26`). So the
      shared asset must define functions that Boat can join and call, and
      also run as a whole script with arguments for E2B.
    - E2B keeps its behaviour, its phase errors, and its exit codes, as the
      README of the assets crate requires. Both adapters run the asset
      without change, so B fits the call of 2026-11-04.
    - Add the new asset to the README of `sandbox-runtime-assets` and to
      `crates/sandbox-runtime-assets/src/lib.rs`.
    - One fuller fixture runs the asset for both adapters. It holds a
      non-hidden and a hidden workload entry in each temporary directory, a
      non-hidden workload directory with a hidden child, and a
      controller-owned entry. It also holds empty and nonempty credential
      variables, and credential files behind a symlinked parent.
    - Cost: the E2B scrub phase starts one more Python process.
  - **C.** Keep both copies, and state the two rules once under
    "Preparation Safety" in `docs/sandbox-image-contract.md`. It prevents no
    drift by itself, and it adds a requirement, so it needs the user.
    Effort: Small.
- **Left out:**
  - Share only the name lists. Each adapter then keeps its own value test,
    so the empty-value drift can come back.
  - Remove the E2B dot-name exclusion to match the first Boat port. It
    overrides tested behaviour on `origin/main`, and no evidence shows that
    the exclusion is wrong for E2B.
  - Copy the E2B shell line word for word into the Boat helper. Boat then
    loses its descriptor-relative removal, and a copied line can drift in
    the same way.
  - One environment source for both adapters. E2B would then refuse a
    source for a variable in a live process, or Boat would check less. Each
    is a change of behaviour that only the user can choose.
- **Wider fix:** B. One asset holds both rules, so the two providers cannot
  drift.
- **Previous examples:** Commit `3004710` of 2026-11-28 fixed the dot-name,
  empty-value, and symlink drifts in Boat. Commit `ab7a58c` of 2026-11-29
  added a test that pins the workload identity of these Boat file steps.
- **Related:**
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the same
    credential rule. The Boat, Agent37, and E2B checks miss a credential
    file below a directory that the workload cannot read, because
    `os.path.exists` and `test -e` report it as absent. Make that fix in the
    shared rule. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: the same
    rules. That item decides where the docs state them, and its option B is
    option C here. If the user chooses that doc rule, make both changes in
    one branch.
  - `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md`: the same E2B
    script. Its wider fix moves the named-process stop of that script into a
    trusted helper. Neither item waits for the other.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: the same
    file, `image_realization.rs`. The changes do not conflict.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    file, `image_realization.rs`, and the same kind of wider fix, one shared
    rule for both providers. The fixes do not conflict.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same file,
    `image_scrub.py`. Its option B moves the drive-helper stop into a shared
    module, and option B here moves the file rules into a shared asset. The
    changes do not conflict.
  - `plans/follow-ups/boat-scrub-misses-subordinate-id-processes.md`: the
    same temporary-entry rule. A change of that rule for subordinate IDs
    belongs in the shared asset of option B here.
- **Recommendation:** B. It removes the second copy and gives both providers
  one tested rule.
- **Action:** fix after merge, apply B, because it changes the E2B scrub and
  the shared assets crate, and both copies use the same rules today.
