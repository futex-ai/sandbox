# Docs omit scrub file steps and their account

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Docs or spec.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds two problems outside the scope. The finding check of review finding
  19 found that the E2B image scrub text, now at
  `docs/e2b-terminals-images-and-screens.md:90`, does not describe the
  temporary, credential-file, and credential-environment steps. The finding
  check of review finding 28 found that no doc names the account of the
  scrub file steps.
- **Location:** `docs/e2b-terminals-images-and-screens.md:90-104`,
  `docs/boat-runtime.md:221-228`, `docs/sandbox-image-contract.md:44-59`.
- **Reason:** The branch that found these gaps changed no protocol doc, and
  the base docs already left them out.

- **Terms:**
  - **Image scrub:** the preparation step that stops inherited helpers,
    removes and checks credential state, and cleans caches before a provider
    saves an image source.
  - **Scrub file steps:** three steps of the scrub that touch workload
    files: the temporary-entry cleanup, the credential-file check, and the
    cache cleanup.
  - **Credential-environment check:** the scrub step that fails when a
    listed credential variable has a nonempty value.
  - **Workload:** the restricted non-root account that runs caller code.
- **Background:**
  - E2B runs its scrub on the workload connection, at
    `crates/sandbox-e2b/src/backend/image_realization.rs:146-159` and
    `crates/sandbox-e2b/src/backend/mapping.rs:96-107`. Its script
    `QUIESCE_AND_SCRUB`, at `image_realization.rs:22-70`, has these rules:
    - Line 65 removes each top-level entry of `/tmp` and `/var/tmp` that the
      workload owns, except names that start with a dot.
    - Lines 66-68 fail when the workload home holds `.git-credentials`,
      `.netrc`, or `.ssh/id_rsa`. The check follows symlinks.
    - Line 69 fails when `GIT_ASKPASS`, `SSH_ASKPASS`, `SSH_AUTH_SOCK`,
      `AWS_ACCESS_KEY_ID`, or `GOOGLE_APPLICATION_CREDENTIALS` has a
      nonempty value. It reads the environment of the scrub shell, which is
      the default environment of a new workload process.
  - E2B runs its cache cleanup as the workload too, at
    `image_realization.rs:153-159`.
  - Boat runs the three scrub file steps as the workload, through
    `image_as_workload` at
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:89-92`.
    The test case `credential_links` at
    `crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:322`
    pins that identity.
  - Boat runs its credential-environment check as root. Root reads the
    environment of each live workload process, at `image_scrub.py:107-112`.
  - Boat also runs the named-process stop, the drive work, the token
    removal, the staging cleanup, and the measurement as root.
  - Since 1 December 2026, the workload stop of the Boat scrub also selects
    each process in a user namespace that the workload owns, signals it
    through its pidfd, and confirms its exit (`image_namespace_owned_by`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:38-55`,
    `:100-103`). It walks the owner chain with the `NS_GET_OWNER_UID` and
    `NS_GET_PARENT` requests. The test
    `image_quiesce_confirms_exit_in_a_workload_owned_user_namespace`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_tests.rs:61-71`)
    covers it.
    - Files that a subordinate ID owns still stay, because
      `image_clean_workload` removes only the temporary entries that the
      workload UID owns (`image_scrub.py:71-79`). So the temporary-entry rule
      that this item states still covers only the entries that the workload
      UID owns.
    - No scrub limit for subordinate IDs waits for the doc place that this
      item chooses.
  - `docs/e2b-terminals-images-and-screens.md:90-98` describes the
    named-process stop, the drive-helper stop, and the cache removal of the
    E2B scrub. It does not describe the temporary-entry cleanup, its
    dot-name exclusion, the credential-file check, or the
    credential-environment check.
  - `docs/e2b-terminals-images-and-screens.md:99-104` names the identity of
    setup, verification, and measurement, but not of the scrub.
  - `docs/boat-runtime.md:221` says: "The scrub runs every E2B scrub step."
    So the Boat requirement points to rules that only the E2B code defines.
  - "Preparation Safety" in `docs/sandbox-image-contract.md:44-59` names
    the identity of setup, verification, and measurement. It names no
    account for the scrub file steps.
  - The `documentation` skill of `futex-ai/skills` sets a target of about
    250 lines for each doc. A change that touches a longer doc splits it
    into linked pages in the same change. Measure a doc with `wc -l`, for
    example `wc -l docs/e2b-terminals-images-and-screens.md`.
- **Problem:** No protocol doc states the temporary-entry rule, the
  credential-file rule, or the credential-environment rule of the scrub. No
  doc names the account that runs the scrub file steps.
- **Impact if no action:** A reader cannot check an adapter against a stated
  rule, so a drift between the two scrubs shows only in a code review. A
  change that runs the scrub file steps as root would contradict no doc,
  although root can follow links that the workload cannot follow.
- **Root question:** Where do the docs state the rules and the account of
  the scrub file steps, so that a reader can check each adapter against
  them?
- **Options:**
  - **A.** State them in the adapter docs. Effort: Medium.
    - In `docs/e2b-terminals-images-and-screens.md`, section "Image
      Preparation", describe the temporary-entry rule, the
      credential-file rule, and the credential-environment rule. Say that
      the scrub file steps run as the workload, and that the environment
      check reads the default environment of a new workload process.
    - In `docs/boat-runtime.md`, say that the scrub file steps run as the
      workload. Say that root runs the environment check over each live
      workload process, and the other scrub steps.
    - Split each changed page that then passes the length target.
    - The current behaviour becomes a stated requirement of each adapter.
  - **B.** State them once in the image contract. Effort: Small.
    - Under "Preparation Safety" in `docs/sandbox-image-contract.md`, state
      the three rules, and that the scrub file steps run with the workload
      identity.
    - For the environment rule, state the shared minimum: the scrub fails
      when the workload environment holds a nonempty listed variable. Each
      adapter doc can say which environment it reads.
    - `docs/boat-runtime.md:227` already links the image contract.
      The E2B pages need no change.
    - The rules become a requirement for every adapter.
- **Left out:**
  - A code comment that states the rules. A comment does not bind the other
    adapter, and requirements belong in protocol docs.
  - Change nothing. The code stays the only definition, and the Boat rule
    keeps pointing to it.
  - Only two approaches are real: the rules live in each adapter doc, or
    once in the shared contract.
- **Wider fix:** B. One stated rule binds both adapters, so a drift of
  either scrub contradicts a doc.
- **Previous examples:** The first Boat port of the scrub drifted from E2B
  in three details while no doc stated the E2B rules. It deleted hidden
  temporary entries, refused an empty `SSH_AUTH_SOCK`, and refused a
  symlinked `~/.ssh`. Commit `3004710` of 2026-11-28 fixed them.
- **Related:**
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    rules. Its option C is option B here. If the user chooses B, make both
    changes in one branch.
  - The credential-file absence rule: since 5 December 2026, the shared
    helper that Boat and InstaBox run counts a credential path as absent
    only when `os.stat` as the workload fails with `FileNotFoundError` or
    `NotADirectoryError`. Every other error, such as "permission denied",
    fails preparation
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:80-85`).
    The E2B `test ! -e` lines and the Agent37 copy still accept an
    unreachable path as absent. A doc text for the credential step must
    state the rule of each adapter.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: both change the E2B
    protocol pages. Option A here changes
    `docs/e2b-terminals-images-and-screens.md`. The edits do not conflict.
  - `plans/follow-ups/e2b-image-preparation-outlives-timeout.md`: its option
    A changes `docs/e2b-files-and-processes.md`, and option A here changes
    `docs/e2b-terminals-images-and-screens.md`. The edits do not conflict.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    paragraph, section "Image Preparation" of
    `docs/e2b-terminals-images-and-screens.md`, lines 77-105. Its option B
    changes the promise at lines 80-82, and this item changes lines 90-104. Its
    option C adds a rule under "Preparation Safety" in
    `docs/sandbox-image-contract.md`, where option B here adds rules. Make
    the doc changes of both items in one branch.
  - `plans/follow-ups/boat-image-size-counts-bind-mounts-twice.md`: a weaker
    link, the same doc paragraphs. Its option B adds a sentence to the
    section Image Preparation of `docs/boat-runtime.md:221-228` and of
    `docs/e2b-terminals-images-and-screens.md`, where option A here adds
    rules. If both doc changes land, make them in one branch. Neither item
    waits for the other.
  - `plans/follow-ups/image-cache-refusal-test-accepts-late-failure.md`: the
    same rule. This item documents that the scrub file steps run as the
    workload, and that item keeps the cache step from running as a root entry.
    Neither item waits for the other.
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: the same
    section, Preparation Safety of `docs/sandbox-image-contract.md`. Option B
    here states the scrub file rules there, and option B there adds a
    sentence on the source class there. Make the doc changes of both items in
    one branch. Neither item waits for the other.
- **Recommendation:** B. The image contract already holds the other shared
  scrub rules, and one statement there binds both adapters and each later
  adapter. A states each rule twice, in two adapter docs that can drift
  apart, and it adds lines to `docs/boat-runtime.md`, which is near the
  250-line target.
- **Action:** ask the user, because each option writes current scrub
  behaviour into a protocol doc as a new requirement, and the user reviews
  each new requirement.
