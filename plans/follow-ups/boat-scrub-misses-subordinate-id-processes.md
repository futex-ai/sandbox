# Scrub misses workload processes under subordinate IDs

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. The
  finding check of review finding 16 found it at
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_processes.py:43`.
  The final call of 2026-11-28 put it outside the scope, partly covered by
  the kernel `kill(-1)` fix of finding 16.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/image_processes.py:27-29`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_processes.py:52-88`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_processes.py:111-152`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_scrub.py:71-79`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/bootstrap.py:92-104`.
- **Reason:** The direct fix covers the signal path, and the remaining gap
  needs a workload account with subordinate IDs, which the default account
  does not have.

- **Terms:**
  - **Workload:** the restricted non-root account that runs caller code on
    Boat. The default account is `sandbox-workload`.
  - **Subordinate IDs:** UID and GID ranges in `/etc/subuid` and
    `/etc/subgid`. They let an account map other IDs inside a user namespace
    that it creates, for example for a rootless container.
  - **Workload stop:** `image_stop_workload` at
    `image_processes.py:151-152`. The scrub runs it before the file checks,
    the cache cleanup, and the size measurement.
  - **pidfd:** a Linux descriptor that refers to one process, also after the
    system reuses its PID.
  - **Exit tracker:** the part of `image_stop_processes` that holds a pidfd
    for each selected process until that process exits, at
    `image_processes.py:111-137`.
- **Background:**
  - `docs/boat-runtime.md:201-203` says that the scrub "stops workload
    processes before the measurement, because Boat captures a running source
    and a later write can land in the save."
  - The workload stop calls `image_stop_processes` with the workload, at
    `image_processes.py:111-137`:
    - It selects each process whose real, effective, saved, or filesystem
      UID is the workload UID. Root reads these UIDs from
      `/proc/<pid>/status`, at `image_processes.py:27-29` and `:73-75`.
    - A child that drops to the workload sends `kill(-1, SIGTERM)` and later
      `kill(-1, SIGKILL)`, at `image_processes.py:120-121`, `:126-128`, and
      `:144-148`.
    - It signals each selected process through its pidfd and waits for its
      exit. It fails when a final rescan finds a selected process, at
      `image_processes.py:122-137`.
  - A process under a subordinate ID shows a host UID from the subordinate
    range, not the workload UID. So the scan never selects it.
  - The kernel lets the workload signal the processes of a user namespace
    that the workload owns. So the `kill(-1)` broadcast reaches such a
    process, but the scrub never confirms its exit.
  - After the stop, `image_clean_workload` runs as the workload. It removes
    only the temporary entries that the workload UID owns, at
    `image_scrub.py:71-79`. E2B uses the same UID test, at
    `crates/sandbox-e2b/src/backend/image_realization.rs:65`.
  - The adapter creates its default workload account with
    `useradd --system`, at `bootstrap.py:101-103`. That account gets no
    subordinate IDs. A configured workload account can have them. No doc
    covers subordinate IDs.
- **Problem:** The workload stop confirms the exit only of processes that
  carry the workload UID. A process under a subordinate ID of the workload
  gets the broadcast signals, but the scrub never checks that it ended. Its
  temporary files also stay.
- **Impact if no action:** Such a process can still run, or still be ending,
  when the file checks and the cache cleanup run. Its later writes and its
  temporary files can land in the saved image.
- **Root question:** How does the scrub stop every process under workload
  control and confirm its exit, also under the workload's subordinate IDs?
- **Options:**
  - **A.** Refuse a source whose workload account has subordinate IDs,
    before preparation. It adds a new rejection, so it needs the user.
    Effort: Small.
  - **B.** Also select processes by user-namespace ownership. Effort: Medium.
    - For each process, open `/proc/<pid>/ns/user`. Walk to the initial
      namespace with the `NS_GET_PARENT` ioctl, and read each owner with
      the `NS_GET_OWNER_UID` ioctl.
    - Python has no constants for these two requests. Their values come from
      `linux/nsfs.h`, where `NSIO` is `0xb7`: `NS_GET_PARENT` is
      `_IO(NSIO, 0x2)`, which is `0xb702`, and `NS_GET_OWNER_UID` is
      `_IO(NSIO, 0x4)`, which is `0xb704`. Use them with `fcntl.ioctl`.
    - Select the process when the workload owns one of those namespaces.
      Hold its pidfd, signal it, and confirm its exit with the exit tracker.
    - A process that does not exit fails the scrub, as a workload process
      does today under `docs/boat-runtime.md:201-203`. So B adds no new kind
      of failure.
    - Files that a subordinate ID owns still stay. Their removal needs the
      subordinate ranges and more rights than the workload has.
    - Add a real-UID case with a process in a user namespace of the
      workload, when the test host allows it.
  - **C.** Contain every workload launch, in a dedicated cgroup or a PID
    namespace. The scrub then ends and confirms all of them through the
    container, whatever their IDs. No Boat doc confirms a writable cgroup
    hierarchy, and the change reaches every launch path. Effort: Large.
  - **D.** Document the limit in the section "Image Preparation" of
    `docs/boat-runtime.md`. The scrub confirms the exit only of processes
    under the workload UID, and a source must not give the workload
    subordinate IDs. It adds a requirement, so it needs the user.
    Effort: Small.
- **Left out:**
  - A second `kill(-1)` broadcast with a longer wait. It still confirms
    nothing for a process that the scan cannot see.
  - Change nothing. The gap stays for each configured account with
    subordinate IDs.
- **Wider fix:** C. Containment ends and confirms every process of the
  workload, whatever its IDs.
- **Previous examples:** A review of 2026-11-28 found that the PID-list scan
  missed a child that started during the scan. Commit `3004710` of
  2026-11-28 added the `kill(-1)` broadcast as the workload, which also
  reaches the user namespaces that the workload owns.
- **Related:**
  - `plans/follow-ups/boat-drive-helper-stop-not-shared.md`: the same
    selector and tracker in `image_processes.py`. Its option B moves them
    into a shared stop module. If it lands first, make option B here in that
    module.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    temporary-entry rule. A change of that rule for subordinate IDs belongs
    in its shared asset.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: option D here
    adds a scrub limit to the docs whose place that item chooses.
- **Recommendation:** B. It closes the gap for processes with the existing
  exit tracker and no new kind of failure. C is the stronger fix, but it
  changes every launch path.
- **Action:** fix after merge, apply B, because the gap needs a configured
  workload account with subordinate IDs, and the change reaches the shared
  process scan.
