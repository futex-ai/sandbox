# Trusted helpers lack one directory API

- **Severity:** Medium. **Effort:** Large. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Security.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, review round 1
  finding 1 and its finding check. The final call of 1 December 2026 fixed
  bootstrap in commit `e463cdb` and kept one directory API for all helpers
  for after the merge. Updated 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 2, finding 6.
  The item now names the three actions that create terminal storage, with
  the `terminal-identity` path that InstaBox create and recovery use since
  that day. It also links the item on the untested refusals of the terminal
  supervisor.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:29`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:18`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/abandon.py:9`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:6`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:4`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_paths.py:21`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py`
  (`clean_attempt`).
- **Reason:** Commit `e463cdb` already protects the bootstrap paths that the
  review found, and one API changes the directory handling of every helper
  beyond the reviewed diff.

- **Terms:**
  - **Trusted helpers:** the root Python helpers under
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/`. Boat runs
    them today, and the InstaBox adapter will run them too.
  - **Workload:** the restricted non-root account that runs caller code.
  - **No-follow traversal:** a walk that opens each part of a path with
    `O_NOFOLLOW`, relative to the descriptor of its parent. A symlink in the
    path then fails the open.
  - **Runtime layout:** the checked paths and names that an adapter gives to
    the helpers (`RuntimeLayout`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/layout.rs`).
- **Background:**
  - The helpers run as root. Since commit `e463cdb` of 1 December 2026, the
    runtime layout names four directories: the controller home, the staging
    root, the root state, and the workspace (`layout.rs:82-87`). Terminal
    storage is not a layout setting. It is the child `terminals` of the root
    state (`layout.rs:121-124`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:66`).
  - Three helper actions create terminal storage through
    `terminal_storage(create=True)` (`terminal_storage.py:59-89`). That
    function walks with `terminal_path_parent`, and it makes the leaf with
    `os.mkdir` through the parent descriptor:
    - `terminal-init`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:166-168`).
    - `terminal-supervise`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:159`).
    - `terminal-identity` (`terminal_control.py:180-204`, the call at
      `:183`). Since 5 December 2026, InstaBox create and recovery run no
      `terminal-init`. So their first identity read is the call that creates
      terminal storage on a new machine. Review finding 6 of branch
      `calummoore/instabox-terminal-budgets-8jhk` added real-helper refusal
      cases for this path: a symlinked storage directory and a swapped state
      directory in `terminal_storage_rejects_symlinks_before_create_or_cleanup`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_supervisor_tests.rs`),
      and an unsafe mode of the root state in
      `terminal_controller_storage_rejects_writable_foreign_and_root_state_owners`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_controller_storage_tests.rs`).
  - Each helper reaches its directories through its own no-follow
    traversal. There are six, and each keeps its own ancestor rule:
    - `directory_parent` and `directory` in `bootstrap.py:29` and `:43`.
      Each ancestor must belong to root or to the expected owner, and no
      group or other account may write it, unless root owns it and it is
      sticky (`check_ancestor`, `bootstrap.py:20-25`). For the workspace, the
      expected owner is root (`prepare_workspace`, `:99-104`).
    - `terminal_path_parent` in `terminal_storage.py:6-29`. Each ancestor
      below `/` must belong to root, and no group or other account may write
      it, unless it is sticky (`:18-25`). With the optional
      `terminal_controller_ancestor` bundle field, which only InstaBox sets,
      an ancestor above the root state may instead belong to the controller
      when no group or other account can write it. The root state itself
      must still belong to root.
    - `open_path` in `loader.py:18-31`, `directory` in `abandon.py:9-19`,
      `confined_file` in `files.py:4-20`, and `image_directory` in
      `image_paths.py:21-37`. These four check no ancestor. They only refuse
      symlinks, and their callers check the leaf where they need to.
  - `clean_attempt` removes the two attempt directories by full path:
    `os.rmdir(staging_root + '/' + attempt)` and
    `os.rmdir(state_root + '/' + attempt)`, its last two lines. Today the
    parents are private: the controller owns the staging root with mode
    `0700`, and root owns the root state.
  - Two removals through descriptors already exist: `remove` in
    `abandon.py:22-44`, and `image_remove_staging_directory` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:50`.
  - Some root operations take full paths outside these walks:
    - The unmount steps run `mountpoint`, `fusermount3`, and `umount -l` on
      the full path of the drive mount
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:30-39`,
      `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:48-59`).
      Before that, each step checks the parent of the mount through a
      descriptor (`terminal_cleanup.py:25-29`, `image_scrub.py:36-45`).
    - The shared writer and reconciler have their own walks
      (`crates/sandbox-runtime-assets/src/regular_file_write.py:46`, `:55`,
      `crates/sandbox-runtime-assets/src/regular_file_cleanup.py:38`, `:51`).
      All three adapters run them as whole scripts in their own namespace.
      Boat and InstaBox run them through `writer` (`files.py:104-121`), and
      E2B runs them too.
  - Review round 1 of this branch found that bootstrap called `mkdir` and
    `chown` on full paths before it checked them. A symlink in a parent
    directory could redirect both calls. A local test on the base branch
    showed that a parent symlink redirected `os.mkdir`, and that the
    `O_NOFOLLOW` open went through the parent symlink. Boat's layout and the
    planned InstaBox layout were safe.
  - Commit `e463cdb` of 1 December 2026, on the branch
    `calummoore/instabox-shared-helpers-and-fixes-n11o`, fixed bootstrap. It
    now creates the staging root and the workspace through checked parent
    descriptors, and it changes their owner with `fchown` on the opened leaf
    (`owned_directory`, `bootstrap.py:63-76`; `staging_directory`,
    `:79-96`; `prepare_workspace`, `:99-104`). The test
    `bootstrap_rejects_a_workspace_parent_symlink_without_creating_the_workspace`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/bootstrap_tests.rs:104-134`)
    covers it.
  - The final call of 1 December 2026 kept one directory API for after the
    merge, because it changes the directory handling of every helper beyond
    the reviewed diff, and because the InstaBox lanes will use it.
  - The severity is Medium, not High, because no current layout lets the
    workload redirect a root operation. The class is a risk for later
    layouts and later callers. The confidence is Medium, because the code
    shows the separate walks and the removal by full path, but nobody showed
    a redirect with a current layout.
- **Problem:** Each helper builds its own path walk, with its own checks, and
  `clean_attempt` still removes directories by full path. Nothing in the code
  stops a new root call on a full path, or a walk without the ancestor
  checks. Three earlier defects of this kind each needed a review to find.
- **Impact if no action:** A later helper or layout can let caller code
  redirect a root directory creation, ownership change, or removal outside
  the configured tree. Each new caller of the helpers, such as the InstaBox
  adapter, adds work to the fix.
- **Root question:** How do the trusted helpers create, open, and remove
  directories so that no path string that the workload can change redirects
  a root operation?
- **Options:**
  - **A.** Fix only the removal by full path. `clean_attempt` removes the
    attempt directories through descriptors of their parents, for example
    with `remove` of `abandon.py:22-44` or `image_remove_staging_directory`
    of `image_staging.py:50`. The six walks stay apart. Effort: Small.
    - Cost: the six walks stay separate copies with different rules, and a
      new helper can still add a call on a full path.
  - **B.** Keep the code, and add a check over the helper sources. The check
    fails on a root call that takes a path without `dir_fd`, such as
    `os.mkdir`, `os.rmdir`, `os.chown`, or `os.open`. Effort: Medium.
    - Cost: it needs an allow list for the correct absolute opens, such as
      `os.open('/', FLAGS)` at the start of each walk and the reads under
      `/proc`. It finds calls, but it does not unify the six walks. It is a
      check for the class, so it needs the user.
  - **C.** Give the helpers one directory API, rooted in descriptors that the
    adapter controls. Effort: Large.
    - One helper module opens a directory from a trusted descriptor with a
      no-follow walk. It creates a leaf through its parent descriptor, hands
      the leaf over with `fchown`, and removes a child through its parent
      descriptor. It can start from `remove` of `abandon.py:22-44` and
      `image_remove_staging_directory` of `image_staging.py:50`.
    - Move the six walks and `clean_attempt` onto that module.
      `clean_attempt` then removes the attempt directories through
      descriptors of the staging root and the root state.
    - Each walk keeps its present ancestor rule, which its caller gives to
      the module: the owner rule of bootstrap, the root rule of terminal
      storage, and no ancestor rule for the loader, abandonment, the file
      helpers, and the image paths. So C adds no new rejection.
    - A stricter rule for the four walks that check no ancestor today would
      add a new rejection. For example, `confined_file` walks to caller files
      below the workspace, whose directories the workload owns. That part
      needs the user.
    - C does not cover the unmount commands. `mountpoint`, `fusermount3`,
      and `umount -l` take a path string, so they keep their parent checks.
    - C does not cover the walks of the shared writer and reconciler. Both
      adapters run them as whole scripts in their own namespace, so they can
      use the API only if each script carries it. That changes an asset that
      E2B runs.
    - Add a real-account case with a parent symlink for each operation:
      create, open, hand over, and remove.
    - Cost: every helper and its real-account tests change. A fault in the
      shared module reaches every helper at once.
- **Left out:**
  - A path check followed by a call on the full path. The path can change
    between the check and the call.
  - `openat2` with `RESOLVE_BENEATH` or `RESOLVE_NO_SYMLINKS` as a separate
    option. It is one way to build C, not another approach. The Python `os`
    module has no wrapper for it.
  - Restrict layouts to direct children of known trusted directories. It
    limits the places that adapters can configure, and it does not cover the
    removal by full path.
  - Change nothing, or add a README rule. Neither stops a new call on a full
    path.
- **Wider fix:** C. One API makes the checked descriptor walk the only way
  that a helper reaches a directory.
- **Previous examples:**
  - Commit `0bb5791` of 2026-09-21, on the branch `calummoore/halifax-v2`,
    made E2B terminal storage creation and cleanup reject symlink traversal.
  - Commit `1928e2c` of 2026-11-28, on the branch
    `calummoore/boat-parity-terminals-b25n`, made Boat restored cleanup
    remove the drive directory without following a symlink.
  - Review round 1 of this branch found that bootstrap called `mkdir` and
    `chown` on full paths. Commit `e463cdb` fixed it.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same code.
    Its option D adds a trusted deletion path for expired attempts to
    bootstrap, beside `clean_attempt`. If that item lands first, C must also
    move that deletion onto the new API. Neither item waits for the other.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same
    helpers. Its option B moves the unmount check and the drive removal into
    one shared stop module. If C lands first, that module removes the drive
    directory through the new API. The unmount commands stay outside C.
    Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same walk, `terminal_path_parent`. Its option C moves Boat to the
    read form of the shared `terminal-identity` action, which opens the
    transcript under the storage lock and which InstaBox already uses. If C
    here lands first, that action opens terminal storage through the new API,
    with the root rule of terminal storage and its controller-ancestor
    opt-in. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    walk, `image_directory`. Its option B moves the temporary-entry rule and
    the credential-file check into one shared asset that E2B runs as a whole
    script. That asset can use the new API only if it carries it. Neither
    item waits for the other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    the same file, `bootstrap.py`. Its option A adds a Python version check
    to bootstrap. C changes how bootstrap creates its directories. The
    changes do not conflict, and neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    a weaker link, the same files, `files.py` and `image_staging.py`. Its
    option D changes when the staging step removes an attempt, and option C
    here moves `image_remove_staging_directory` onto one directory API. The
    changes do not conflict, and neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    a weaker link, the same files, `files.py` and `image_staging.py`. Its
    option F streams the read bytes, so the export then writes no chunks for
    the API of option C here to remove. The changes do not conflict, and
    neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: its
    option C adds a trusted deletion path for expired attempts to bootstrap.
    Build it on the API of option C here if this item lands first. Neither
    item waits for the other.
  - `plans/follow-ups/boat-rejected-write-skips-clean.md` and
    `plans/follow-ups/resolved-cleanup-can-recover-a-commit.md`: weaker links,
    the same reconciler, `regular_file_cleanup.py`. Each changes what the
    reconciler does after its directory opens. The changes do not conflict.
  - `plans/follow-ups/workload-launchers-lack-shared-child-entry.md`: a weaker
    link. It changes how a workload child enters the caller's directory. The
    changes do not conflict.
  - `plans/follow-ups/image-cache-refusal-test-accepts-late-failure.md`: a
    weaker link, the same helpers. The cache cleanup, `image_cache_cleanup`,
    walks with `image_directory`, which option C here moves onto one
    directory API. Option B there keeps that cleanup from running as a root
    entry of the image loader. Neither item waits for the other.
  - `plans/follow-ups/terminal-supervise-storage-refusals-untested.md`: the
    same walk, `terminal_path_parent`, and the same class. That item adds the
    real-helper refusal cases that `terminal-supervise` lacks: a symlinked
    storage directory, a swapped state directory, and an unsafe parent. C
    here moves the walk onto one API, and those cases still test the
    supervisor's own storage call. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-unreadable-credential-path.md`: a weaker
    link. Its option D adds one more path walk to the image scrub helper,
    which C here would move onto one directory API. Neither item waits for
    the other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: the same
    helper, `terminal_storage(create=True)`. Its option B removes
    `terminal-init`, one of the three actions that create terminal storage.
    Neither item waits for the other.
- **Recommendation:** C. It makes one checked walk the only way that a helper
  creates, opens, or removes a directory, before the InstaBox adapter adds
  callers.
- **Action:** fix after merge, apply C, because it changes the directory
  handling of every helper beyond the reviewed diff, and commit `e463cdb`
  already protects bootstrap.
