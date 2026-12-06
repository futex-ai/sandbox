# Two runtimes stop drive helpers differently

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, PR #21, wider fix B of
  review finding 14 of round 3, from its finding check of 2026-11-28. The
  check of review finding 25 of round 4 on the same day named the shared
  exit tracker as part of it. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`. On 2026-12-02 the branch
  `calummoore/agent37-sandbox-provider-jnf8` added the Agent37 facts.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:24`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:43`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:61`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:139`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:101`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:175`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:11`,
  `crates/sandbox-boat/src/backend/image_scrub.rs:27`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_cleanup.py:3`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_cleanup.py:43-58`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/image_scrub.py:98-103`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:27-31`,
  `crates/sandbox-agent37/src/backend/image_scrub.rs:25-32`.
- **Reason:** The image-scrub branch applied the direct fix, and the shared
  stop reaches the separate terminal helper runtime outside that branch.

- **Terms:**
  - **Drive helper:** an inherited `sandbox-drive-*` credential process that
    serves the drive mount `/drives/me` and the directory
    `/tmp/sandbox-drive`.
  - **Image scrub:** the trusted root step `image_scrub`
    (`image_scrub.py:101-113`) that runs before Boat captures an image source.
  - **Restored cleanup:** the trusted root action
    `terminal-restore-cleanup` (`terminal_cleanup.py:77-105`) that removes
    all terminal state after a restore.
  - **pidfd:** a Linux descriptor that refers to one process, also after the
    system reuses its PID.
- **Background:**
  - The requirement is the same for both paths. `docs/sandbox-image-contract.md:49-50`
    says: "Inherited credential or drive helpers must be stopped with bounded
    escalation, and maintenance or image preparation fails unless their exit
    is confirmed."
  - `docs/e2b-terminals-images-and-screens.md:92-94` says: "Both image scrub and
    restored-terminal cleanup also stop inherited `sandbox-drive-*`
    credential helpers with bounded TERM/KILL polling and fail unless their
    exit is confirmed." Boat applies it "as on E2B"
    (`docs/boat-runtime.md:200-202`).
  - The image scrub runs these steps in order (`image_scrub.py:101-106`):
    1. It stops the configured image process names with
       `image_stop_processes` (`image_scrub.py:103`).
    2. It unmounts the drive and checks that `mountpoint` reports no mount
       (`image_unmount`, `image_scrub.py:35-60`, called at `:104`).
    3. It stops the drive helpers with `image_stop_processes`
       (`image_scrub.py:105`).
    4. It removes the drive directory without following links
       (`image_remove_drive`, `image_scrub.py:63-68`, called at `:106`).
  - `image_stop_processes` is at `image_processes.py:139-168`. It excludes
    its own launch chain (`image_launch_chain`, `image_processes.py:62-75`).
    It holds one pidfd for each target through TERM and KILL. It confirms
    exit on those pidfds and fails when a final rescan finds a new match.
  - Restored cleanup stops the drive helpers with `pkill -f` for the pattern
    `[s]andbox-drive-` (`terminal_stop_drive_helpers`,
    `terminal_cleanup.py:43-58`). After TERM and again after KILL, it polls
    `pgrep -f` 20 times at 0.1-second steps. Each `pkill` and `pgrep` call
    also has its own 2-second timeout (`terminal_cleanup.py:19-21`).
  - So restored cleanup confirms exit by name, not by pidfd, and it has no
    launch-chain exclusion.
  - Its unmount step does not check the mount again after `fusermount3` or
    `umount -l` (`terminal_unmount_drive`, `terminal_cleanup.py:24-40`). Its
    own removal step is `terminal_remove_drive` (`terminal_cleanup.py:61-74`).
  - Since 1 December 2026, both paths get the drive paths from one source.
    The shared value `DRIVE_PATHS` holds the drive mount `/drives/me` and the
    drive directory `/tmp/sandbox-drive`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/layout.rs:22-26`).
    The image scrub takes both paths as arguments, with no defaults
    (`image_scrub.py:101`, entry at `:116-121`), and Boat passes
    `DRIVE_PATHS` to it (`crates/sandbox-boat/src/backend/image_scrub.rs:48-49`).
    The restored-cleanup manifest carries the same value
    (`crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:107-113`,
    `crates/sandbox-boat/src/backend/terminal_operations.rs:105`).
    - The helper selectors stay apart and fixed in each helper: the prefix
      `sandbox-drive-` of the image scrub (`image_scrub.py:13`, `:21-25`),
      and the pattern `[s]andbox-drive-` of restored cleanup
      (`terminal_cleanup.py:3`). The review check of that change named
      option B here as the wider fix for the selector and the stop logic.
    - The real-account scrub cases call the production entry
      `image_scrub_entry` with the fixture's own mount and drive directory
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:187-190`).
  - The two paths ship in separate helper bundles. The terminal helpers load
    from the bundle source map (`source_map`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:175-204`)
    through `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:129-134`.
    The image helpers load from `BoatSandboxBackend::image_helper_source`
    (`crates/sandbox-boat/src/backend/image_scrub.rs:27-30`) through
    `image_loader.py`. That function adds Boat's `image_token.py` to the
    shared image source of `image::helper_source`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:11-26`).
  - A review of 2026-11-28 found that the image scrub skipped drive helpers
    that run as root or as the controller. Its finding check chose to select
    drive helpers and the configured image process names by name on every
    account, as E2B and restored cleanup do.
  - Commit `3004710` of 2026-11-28 applied that choice. The check recorded
    one shared selection and confirmed shutdown, this item, as the wider fix
    after the merge.
  - A later review of the same day led to commit `ab7a58c` of 2026-11-29. It
    made `image_stop_processes` one exit tracker for the named-helper stop
    and the workload stop. Its finding check left the sharing with restored
    cleanup to this item.
  - The image path tests an unconfirmed exit: the case `scrub_survivor`
    holds a target alive after KILL with ptrace and expects exit 49
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py:244-265`).
    No test reaches the unconfirmed exit of restored cleanup.
  - The Agent37 adapter runs a copy of the same restored cleanup
    (`crates/sandbox-agent37/src/trusted_runtime/helpers/terminal_cleanup.py`)
    and of the same image scrub
    (`crates/sandbox-agent37/src/trusted_runtime/helpers/image_scrub.py`).
    Agent37 has no drive, so both get two drive paths below its private
    state root that it never creates
    (`crates/sandbox-agent37/src/runtime/terminal.rs:27-31`,
    `crates/sandbox-agent37/src/backend/image_scrub.rs:25-32`). The unmount
    and removal steps then do nothing. The image scrub got these paths in
    review round 1 of the Agent37 branch on 2026-12-02, commit `9b85280`.
    That review also made Agent37 refuse a `mount_path` of `/tmp`,
    `/var/tmp`, or a direct child of either.
  - The name-based stops still run on both Agent37 paths. Restored cleanup
    ends every process whose command line contains `sandbox-drive-`
    (`terminal_cleanup.py:3`, `:43-58`). The image scrub stops every process
    whose name starts with, or whose command line contains, that prefix
    (`image_scrub.py:21-25`, `:102`). On Agent37, these stops can only end
    unrelated processes. `docs/agent37-adapter.md`, section "Image
    Preparation, Terminals, And Screens", states both stops.
- **Problem:** Two privileged stop paths apply one requirement with
  different selection, exit-confirmation, and unmount rules. A fix or a
  regression in one path does not reach the other, and the tests of one
  path do not cover the other.
- **Impact if no action:** Restored cleanup keeps a weaker stop than the
  image scrub, without pidfd exit checks, launch-chain exclusion, or an
  unmount check. A later fix of the image stop can miss restored cleanup
  again.
- **Root question:** How do the image scrub and restored cleanup stop
  inherited drive helpers, and confirm their exit, by one rule?
- **Options:**
  - **A.** Keep the two stops. Add the missing test of restored cleanup and
    the unmount check. The rules stay apart. Effort: Small.
  - **B.** Share one stop module between the two helper bundles. This is the
    wider fix that the check recorded. Effort: Medium.
    - Move these parts into one helper source:
      - the pidfd selector with the launch-chain exclusion
      - the exit tracker and the drive-helper matcher
      - the unmount with its check
      - the drive removal without following links
    - Load that source in both bundles. Restored cleanup uses it instead of
      `pkill` and `pgrep`.
    - The new module reaches the real-account tests without a second list.
      The real-account fixture builds each test bundle with `Bundle::new`
      from a test layout with neutral values (`test-terminal-identity-v1`,
      `test-terminal`, `.test-write-`), and then puts the test's JSON
      manifest into the `manifest` field
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:72-84`,
      `:106-113`). So the tests load the production source map, and
      `crates/sandbox-runtime-assets/tests/trusted_runtime/helper_sources.rs`
      holds only the loader.
    - Keep the selection on every account. A narrower account set would
      narrow restored cleanup. The outcome rules block that form of B,
      because it removes behaviour that restored cleanup has today.
    - Keep the user-namespace selection of the workload stop. Since
      1 December 2026, the workload stop also selects each process in a user
      namespace that the workload owns, signals it through its pidfd, and
      confirms its exit (`image_namespace_owned_by`,
      `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:38-55`,
      `:100-103`). It walks the owner chain with the `NS_GET_OWNER_UID` and
      `NS_GET_PARENT` requests. The test
      `image_quiesce_confirms_exit_in_a_workload_owned_user_namespace`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_tests.rs:61-71`)
      covers it.
      - The selector and the exit tracker that B moves hold this check, so
        the shared stop module must keep it for the workload stop. The
        named-helper stops select on every account, so the check does not
        change them.
      - Files that a subordinate ID owns still stay, because
        `image_clean_workload` removes only the temporary entries that the
        workload UID owns
        (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:71-79`).
    - Keep the order of restored cleanup: supervisors, terminal storage, the
      unmount, the drive helpers, and then the drive directory
      (`terminal_cleanup.py:99-105`). So the terminal storage, with its
      capture entries, goes before drive cleanup starts. The test
      `terminal_restored_cleanup_finishes_terminal_work_before_a_drive_failure`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore_tests.rs:13-16`)
      pins that order. `docs/boat-runtime.md:199-202` lists the steps of
      restored cleanup, but it states no order.
    - The two unmounts check the parent folder in different ways.
      `image_unmount` needs a parent that root or the controller owns, with
      no group or world write
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:42-45`).
      `terminal_unmount_drive` refuses a writable parent only when the entry
      is not root-owned
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_cleanup.py:28`).
      A shared module with only the image rule can refuse an unmount that
      restored cleanup does today, which the outcome rules block for the same
      reason as a narrower account set. So the shared module takes the rule
      from its caller, or the user accepts the stricter rule for restored
      cleanup.
    - The image commands run `mountpoint` and `umount` with a fixed `PATH`
      and `LC_ALL` (`image_scrub.py:28-32`). The terminal commands pass no
      environment (`terminal_cleanup.py:19-21`), so they get the empty
      environment that the launcher's `env -i` leaves
      (`crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:132-136`).
      The shared module uses one of the two.
    - Move the restored-cleanup case that fakes `pgrep`
      (`crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_restore.py:40-63`)
      to the shared stop, for example with the ptrace survivor of
      `scrub_survivor`.
    - Cost: both bundles and the real-UID tests of both runtimes change. A
      fault in the shared module reaches both paths at once.
  - **C.** Let restored cleanup call the image helper runtime for its drive
    steps, as a second trusted helper call after the terminal steps.
    Effort: Medium.
    - The drive steps then run outside the terminal storage lock.
    - A failure of the second call leaves terminal state removed and the
      drive state kept, so a caller must retry restored cleanup.
- **Left out:**
  - Trusted launch records for drive helpers: it fails the goal. The
    adapter starts no `sandbox-drive-*` process, so launch records can never
    name them, and the name scan stays necessary.
  - A detection step without a signal: it fails the goal. The requirement
    says that the helpers must be stopped, and the root helpers can stop
    them.
  - A helper shared with E2B now: E2B has no Python stop to share.
    - E2B runs its image scrub as a workload shell script, and its restored
      cleanup as a root shell script with `pkill` and `pgrep`
      (`crates/sandbox-e2b/src/backend/terminal_storage.rs:19-41`).
    - The verified transport call of 2026-11-04 says: "Share unchanged file
      assets through `sandbox-runtime-assets`." A design call of 2026-11-28
      read it as "only unchanged assets are shared".
    - A decision of 1 December 2026 for the InstaBox adapter moved Boat's
      provider-neutral trusted helpers and their wire codecs into
      `sandbox-runtime-assets`. Paths, names, and schema IDs became
      parameters. So both Boat helper bundles of this item now come from
      that crate. E2B still uses only the file writer and the reconciler of
      that crate.
    - If E2B gets a trusted pidfd stop, as one option of
      `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md` proposes, that
      stop can become one shared asset.
- **Wider fix:** B. One stop module for every privileged named-process stop
  makes the two paths unable to drift.
- **Previous examples:** Commit `3004710` of 2026-11-28 fixed one drift of
  this class. Before it, the image scrub filtered drive helpers by the
  workload UID, while restored cleanup selected them on every account.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md` and
    `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the Agent37
    copy runs this restored cleanup, and a shared fix reaches it only
    through that swap. Neither item waits for the other.
  - `plans/follow-ups/boat-restored-cleanup-drive-exit-untested.md`: the same
    code. It adds the missing test of the unconfirmed exit of restored
    cleanup. If B lands first, write that test against the shared stop.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    same cause. Restored cleanup runs its drive steps while it holds the
    exclusive terminal storage lock, and the drive-helper stop alone can poll
    for about 4 seconds. A concurrent terminal call waits at most 2 seconds
    for the lock, so it can time out. That item gives the lock timeout its
    own exit code and result. Option C here moves the drive steps out of the
    lock, which shortens that hold. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    file, `image_scrub.py`. That item moves the file rules into a shared
    asset. The changes do not conflict.
  - `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md`: the same cause
    in E2B, a `pkill` stop with no launch-chain exclusion. Its pidfd option
    builds the same stop for E2B. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: option B
    here adds a module to the image helper source. The shared
    `image::helper_source` composes that source
    (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:11-26`), and
    `BoatSandboxBackend::image_helper_source` adds Boat's `image_token.py`
    (`crates/sandbox-boat/src/backend/image_scrub.rs:27-30`). Option D of
    that item rebuilds `root_command`, which sends that source. Boat's
    `root_command` (`image_scrub.rs:80-86`) calls the shared
    `image::root_command` (`image.rs:61-79`). If both land, the new launcher
    must send the new module.
  - `plans/follow-ups/boat-close-wait-misses-final-sync.md`: the same storage
    lock. Restored cleanup runs its drive steps under the exclusive lock. A
    terminal close needs the shared lock, and it waits at most 2 seconds for
    it. Option A there releases the lock before the close waits. Neither item
    waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md` and
    `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same loader,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py`.
    Option B here adds a module to its source lists at `loader.py:121-133`. The
    changes do not conflict.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    helpers. That item gives the trusted helpers one directory API. If it
    lands first, the shared stop module of option B here removes the drive
    directory through that API. The unmount commands stay outside that API.
    Neither item waits for the other.
  - `plans/follow-ups/helper-stop-paths-not-shared.md`: the same class, stop
    code that several helpers copy. That item joins the process stop paths
    into one routine. A shared module can serve both items. Neither item waits
    for the other.
- **Recommendation:** B. It gives both paths the tested pidfd stop and the
  unmount check, and one fix then reaches both.
- **Action:** fix after merge, apply B, because it reaches the terminal
  helper runtime outside the image-scrub work, and both paths meet the
  requirement today.
