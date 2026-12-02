# Image scrub can erase workspaces at reserved paths

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, fixed restored cleanup for its
  High review finding that cleanup could erase workspace files. It deferred
  the reservation of the drive paths, which also protects the image scrub.
- **Location:** `crates/sandbox-agent37/src/profile.rs:80-93`,
  `crates/sandbox-agent37/src/backend/image_scrub.rs:28-43`,
  `crates/sandbox-agent37/src/trusted_runtime/layout.rs:23-26`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/image_scrub.py:35-89`,
  `crates/sandbox-agent37/src/runtime/terminal.rs:27-31`,
  `crates/sandbox-agent37/src/runtime/helpers/accounts.py:89-101`.
- **Reason:** The case needs a deployment that sets a profile mount path at a
  reserved path, and the recommended fix adds a stricter profile validation.

- **Terms:**
  - **Mount path:** the `mount_path` of an Agent37 profile, where the billed
    data disk holds the workspace. It defaults to `/workspace`.
  - **Drive paths:** the shared constants `/drives/me` and
    `/tmp/sandbox-drive` (`layout.rs:23-26`). E2B and Boat use them for an
    inherited drive mount. Agent37 has no drive.
  - **Image scrub:** the root steps that clean an image source before
    capture.
- **Background:**
  - `Agent37Profile::with_mount_path` accepts any absolute path without empty,
    `.`, or `..` parts (`profile.rs:80-93`). Bootstrap refuses only `/`, an
    overlap with the controller home or the trusted state, and a path that is
    not a mount point (`accounts.py:89-101`).
  - Bootstrap makes the workload the owner of the mount path. Its ancestor
    check accepts a world-writable parent with the sticky bit, such as
    `/tmp` (`accounts.py:35-52`).
  - The image scrub passes the drive paths to the copied scrub step
    (`image_scrub.rs:28-35`). That step unmounts `/drives/me` when it is a
    mount (`image_scrub.py:35-61`), and it removes the tree at
    `/tmp/sandbox-drive` (`:63-68`).
  - The quiesce step then runs as the workload and removes each top-level
    entry of `/tmp` and `/var/tmp` that the workload owns and whose name does
    not start with a dot (`image_scrub.py:71-89`).
  - So image preparation erases or unmounts the workspace when the mount path
    is `/drives/me`, is `/tmp/sandbox-drive` or below it, or is a direct child
    of `/tmp` or `/var/tmp`. The removal deletes the files and then fails on
    the mount point, so preparation fails after the data is gone.
  - Restored terminal cleanup had the same risk with the drive paths. Commit
    `9191c36` gave it two paths below the private state root that Agent37
    never creates (`crates/sandbox-agent37/src/runtime/terminal.rs:27-31`).
    The image scrub still uses the shared drive paths.
- **Problem:** A profile mount path at a drive path or directly below a
  temporary directory makes the image scrub erase or unmount the workspace of
  the image source.
- **Impact if no action:** A deployment with such a mount path loses the
  prepared workspace of each image source, and every image preparation
  fails.
- **Root question:** How does image preparation keep its scrub steps away
  from the workspace?
- **Options:**
  - **A.** Give the image scrub the same never-created drive paths as
    restored cleanup. Effort: Small. It protects the drive paths but not the
    temporary directories.
  - **B.** Reserve the paths in profile validation. `with_mount_path` refuses
    a path that equals, contains, or lies below a drive path, and a path that
    equals or lies directly below `/tmp` or `/var/tmp`. Effort: Small. A
    deployment with such a path fails at construction and must move its
    mount path.
  - **C.** Drop the drive steps for providers without a drive, and let the
    quiesce step skip the mount path. Both changes are in the shared helpers.
    Effort: Medium.
- **Left out:** A bootstrap refusal alone: profile validation refuses the
  path before any provider request, so B is better on every point.
- **Wider fix:** B. A profile cannot hold a path that a scrub step touches.
- **Previous examples:** Commit `9191c36` fixed the same class in restored
  cleanup.
- **Related:**
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: restored
    cleanup still stops each process whose command line contains
    `sandbox-drive-`. Option C here also removes that stop for Agent37.
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: it shares the
    drive steps of the image scrub and restored cleanup. Option C here
    changes the same steps.
- **Recommendation:** B. It rejects each dangerous mount path at
  configuration and covers both scrub steps with one rule.
- **Action:** ask the user, because B adds a stricter validation of profile
  mount paths, and the rules leave that choice to the user.
