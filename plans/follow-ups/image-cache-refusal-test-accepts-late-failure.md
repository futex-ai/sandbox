# Cache refusal test passes after the cleanup runs

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Test.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, a problem
  outside the scope that the review found. Rewritten the same day after a
  fresh check of the item.
- **Location:** `crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_fixture.py`
  (`cache_entry_refused`),
  `crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_tests.rs:30`
  (`image_loader_refuses_standalone_cache_cleanup`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_loader.py:6-15`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_cache_cleanup.py:8-16`
  (`image_cache_cleanup`), and
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:71-83`
  (`image_clean_workload`) and `:86-89` (`image_quiesce`).
- **Reason:** Every option that keeps the cache cleanup from running as a root
  entry adds a new refusal to a trusted helper, and only the user adds one.

- **Terms:**
  - **Image loader:** `image_loader.py`, the root Python program of each
    command that `image::root_command` builds. It runs one named function of
    the helper source and prints its result.
  - **Step entry:** a helper function that an adapter names in such a
    command, such as `image_scrub_entry` or `image_measure`.
- **Background:**
  - `image_cache_cleanup` (`image_cache_cleanup.py:8-16`) removes the cache
    paths `.cache`, `.npm/_cacache`, and `.cargo/registry/cache` below a home,
    through no-follow descriptors. It returns nothing.
  - The scrub calls it at the end of `image_clean_workload`
    (`image_scrub.py:71-83`), and `image_quiesce` (`:86-89`) runs that
    function as the workload with `image_as_workload`.
  - The image loader runs any function of the helper source that the command
    names. It calls the function, writes the result to stdout, and exits 49
    on any exception (`image_loader.py:6-15`). It has no list of allowed
    entries.
  - The test `image_loader_refuses_standalone_cache_cleanup`
    (`image_storage_tests.rs:30`) runs the case `cache_entry_refused` of
    `image_storage_fixture.py`. The case runs `image_cache_cleanup` as an entry
    on a new, empty workload home and expects exit 49 with no output.
  - The entry runs the cleanup and returns `None`. The loader then fails on
    `sys.stdout.write(None)`, and that failure gives the exit 49. So the case
    passes although the cleanup ran as root. The home is empty, so the run
    removes nothing that the test could see.
  - The case came in this form with the Boat parity change of 1 December
    2026, commit `2a2ac83`.
  - The loader runs these step entries today:
    - from the shared image source: `image_scrub_entry`,
      `image_quiesce_entry`, `image_staging_entry`, and `image_measure`;
    - from the Boat extension: `image_token_entry`;
    - from the InstaBox extension: `image_port_tokens_entry`,
      `image_port_agent_entry`, and `image_swap_entry`;
    - from other InstaBox sources that use `image::root_command`:
      `boundary_entry` in `boundary.py` and `port_token_entry` in
      `port_tokens.py`.
  - The shared helpers also hold functions that are not step entries but end
    in `_entry`: `image_entry`, `image_require_entry`, and
    `image_remove_entry` (`image_paths.py:40`, `:51`, `:57`).
- **Problem:** The case passes because the loader fails to write `None` after
  the cleanup has run. It cannot tell a refusal from a cleanup that ran, so
  its test name claims a refusal that does not exist.
- **Impact if no action:** A later change that runs the cache cleanup, or
  another helper that is not a step, as a root entry passes this test,
  although the scrub runs the cleanup as the workload.
- **Root question:** How do the loader and its test keep a helper that is not
  a step entry, such as the cache cleanup, from running as a root entry?
- **Options:**
  - **A.** The cache cleanup refuses to run as root, as `image_measure`
    refuses to run without root. Effort: Small.
    - `image_cache_cleanup` raises before it opens a path when its effective
      user is root.
    - The case puts a cache in the home and checks that the cache stays.
    - Cost: a new refusal in a shared helper, and it covers this one helper
      only.
  - **B.** The loader runs only the step entries of its source. Effort:
    Small.
    - Each helper source declares the set of its step entries, and each
      extension adds its own, for example in a `IMAGE_STEP_ENTRIES` set. The
      sets hold exactly the entries in **Background**.
    - The loader refuses any other name with exit 49 before it calls a
      function. No entry needs a new name.
    - The case puts a cache in the home and checks that the cache stays.
    - Cost: a new refusal in the shared loader, and each new step entry must
      join its set.
  - **C.** Rename the test and the case to what they prove today: the loader
    exits 49 when an entry returns no text. Effort: Small.
    - Cost: no test then guards a root call of the cache cleanup.
  - **D.** Remove the case, because no refusal exists. Effort: Small.
    - Cost: it removes a test of live code, so it needs the user.
- **Left out:**
  - A rule in the loader that accepts every name that ends in `_entry`. It
    fails the goal, because `image_entry`, `image_require_entry`, and
    `image_remove_entry` end in `_entry` too. It also needs the rename of
    `image_measure`, which Boat and InstaBox send. The rename changes
    `image::MEASURE` (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:58`)
    and the literal `"image_measure"` in
    `crates/sandbox-instabox/tests/instabox_control/support/image_routes.rs:27`
    and `:98`, `crates/sandbox-instabox/src/backend/_tests_/image_scrub_support.rs:46`,
    `crates/sandbox-boat/tests/boat_control/support/image_scrub_fixture.rs:14`,
    `crates/sandbox-boat/src/backend/_tests_/image_scrub_tests.rs:31`, and 12
    calls in `image_storage_fixture.py`.
  - Check the type of the result in the loader before it writes. The cleanup
    has already run by then, so the case still cannot show a refusal.
- **Wider fix:** B. One rule in the shared loader keeps every helper function
  that is not a step entry from running as a root entry, for both adapters.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: the same rule.
    That item documents that the scrub file steps run as the workload, and
    this item keeps the cache step from running as a root entry. Neither item
    waits for the other.
  - `plans/follow-ups/boat-image-size-counts-bind-mounts-twice.md`: a weaker
    link, the same fixture file, `image_storage_fixture.py`, where option A
    there adds a measure case. B here needs no rename of `image_measure`.
    Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same image loader. Option B here adds an entry rule to
    `image_loader.py`, and its option D says that the image loader may have
    to change for one shared launcher builder. Whichever change lands second
    keeps the rule of the other. Neither item waits for the other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link, the same helpers. The cache cleanup walks with `image_directory`,
    which option C there moves onto one directory API. Neither item waits for
    the other.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: a weaker
    link, the same function, `image_clean_workload`, which runs the cache
    cleanup after the file rules that option B there moves into a shared
    asset. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-unreadable-credential-path.md`: a weaker
    link, the same function, `image_clean_workload`. That item changes the
    credential-file check, which runs before the cache cleanup. The changes
    do not conflict.
- **Recommendation:** B. It makes the test name true for every helper that is
  not a step, and it needs no new name.
- **Action:** ask the user, because B adds a new refusal to the shared loader,
  and no test-only option meets the goal: a test cannot keep the loader from
  running a helper, and a case that checks a seeded cache fails today.
