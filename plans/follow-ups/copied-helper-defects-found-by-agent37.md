# Copied helpers carry defects that Agent37 guards

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The process, file, image, and
  terminal milestones of the Agent37 adapter plan found these defects in the
  copied trusted helpers. Decision 2 of that plan, of 2 December 2026, forbids
  edits of the copy, so each defect waits for a shared fix.
- **Location:** `crates/sandbox-agent37/src/trusted_runtime/helpers/process.py:17-21`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/files.py:20-45`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/files.py:94-122`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/common.py:172-181`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/image_loader.py:10-15`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/image_scrub.py:80-82`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/image_capture.py:17-21`,
  `crates/sandbox-agent37/src/trusted_runtime/staged.rs:28-36`,
  `crates/sandbox-agent37/src/trusted_runtime/process.rs:29-39`,
  `crates/sandbox-agent37/src/trusted_runtime/process.rs:71`,
  `crates/sandbox-runtime-assets/src/regular_file_write.py:32-36`,
  `crates/sandbox-runtime-assets/src/regular_file_write.py:79-121`,
  `crates/sandbox-runtime-assets/src/regular_file_write.py:256-261`,
  `crates/sandbox-runtime-assets/src/regular_file_cleanup.py:24-29`,
  `crates/sandbox-runtime-assets/src/regular_file_cleanup.py:135-174`.
- **Reason:** The defects are in shared helper code, and the shared helpers
  are not on `main` yet. The Agent37 adapter guards each defect that its
  calls can reach, except the credential-file check, the supervisor event
  decoder, and the four defects that have their own items.

- **Terms:**
  - **Copy:** `crates/sandbox-agent37/src/trusted_runtime/`, a byte-identical
    copy of `crates/sandbox-runtime-assets/src/trusted_runtime/` at commit
    `0a409dd` of the unmerged branch
    `calummoore/instabox-shared-helpers-and-fixes-n11o`.
  - **Shared writer and reconciler:** `regular_file_write.py` and
    `regular_file_cleanup.py` in `crates/sandbox-runtime-assets/src/` on
    `main`. E2B, Boat, and Agent37 run them.
  - **Workload:** the restricted account that runs caller code.
- **Background:**
  - The trusted helper source decision of 2 December 2026 says that a
    review finding in copied code becomes a follow-up item against the
    shared crate. A wrapper fixes it in Agent37 only when Agent37 use makes
    it worse. The same decision forbids edits of the copy.
  - Each entry below gives the defect, its effect, and the Agent37 guard of
    today. The paths without a crate are in `crates/sandbox-agent37/`.
  - Real-account checks on 2 December 2026 reproduced the image loader, the
    credential-file, and the zero-limit defects. The other entries come from
    a read of the code.
  - **The supervisor enters the working directory as root.**
    `src/trusted_runtime/helpers/process.py:17-21` starts the child with
    `subprocess.Popen(cwd=..., preexec_fn=handoff)`. Python changes the
    directory before it calls `preexec_fn`, so the change runs as root
    before `handoff` drops to the workload (`common.py:184-191`).
    - Effect: root follows each symlink of the path, and the workload process
      starts in a directory that it could not enter itself.
    - Agent37 guard: the manifest runs `/usr/bin/python3` with
      `src/runtime/helpers/workload_exec.py` from `/`
      (`src/process/settings.rs:133-155`). That wrapper enters the directory
      after the drop and exits 126 when it cannot.
    - Boat runs the same `process.py` and passes the caller's directory
      straight into the manifest (`crates/sandbox-boat/src/process/execution.rs:64`,
      `crates/sandbox-boat/src/process/collected.rs:28`). So Boat has the
      defect with no guard.
  - **The root parser accepts `.` and `..` parts.** `absolute_parts` in the
    shared writer (`regular_file_write.py:32-36`) and reconciler
    (`regular_file_cleanup.py:24-29`) checks only empty parts.
    - Effect: a root such as `/workspace/..` opens `/`.
    - Agent37 guard: `src/backend/files.rs:169-195` refuses empty, `.`, and
      `..` parts in the root and the path before any request. Boat and E2B
      refuse them too (`crates/sandbox-boat/src/files/validation.rs:19`,
      `crates/sandbox-e2b/src/backend/files.rs:116`).
  - **The reconciler trusts the owner IDs in a commit marker.**
    `committed_identity` (`regular_file_cleanup.py:135-145`) reads the
    numeric UID and GID from the marker, and `finish_target` (`:147-174`)
    gives the file to them without a check against the current workload.
    - Effect: a marker from an earlier workload account gives the file to an
      account that no longer runs the caller's work.
    - Agent37 guard: `src/runtime/helpers/file_action.py:40-44` refuses a
      marker whose IDs differ from the current workload, or belong to root or
      the controller.
  - **The export can publish `finished` after a failed read.** `dispatch`
    (`src/trusted_runtime/helpers/files.py:94-122`) sets `finished` before
    `export_file` runs, and it publishes the marker in `finally` with its
    errors suppressed.
    - Effect: the staging of a failed read looks complete to the image
      scrub, which removes completed staging.
    - Agent37 guard: the file wrapper accepts a result only in a receipt with
      the exact attempt and action from a child that exited normally
      (`src/runtime/helpers/file_action.py:60-68`). The adapter never reads
      the marker.
  - **A short positive `pread` breaks the export.** `export_file`
    (`files.py:32-40`) stages each chunk with the length that `pread` gave.
    `ReadResult::chunk_lengths` (`src/trusted_runtime/staged.rs:79-88`)
    requires full chunks before the last one.
    - Effect: the read fails with `BackendUnavailable` and returns no data.
    - Agent37 guard: none needed, because the read fails closed.
  - **The reconciler reads a growing file without end.** `finish_target`
    (`regular_file_cleanup.py:147-174`) checks the size and then reads to EOF
    (`:158-163`). A file that a workload process keeps growing keeps the
    reconciler reading.
    - Agent37 guard: the file wrapper runs the reconciler with a timeout
      (`src/runtime/helpers/file_action.py:56-64`), and the adapter treats a
      timeout as unconfirmed.
  - **The writer can fail after its commit.** The writer unlinks the commit
    marker and then syncs the state directory (`regular_file_write.py:256-257`).
    A failed sync exits 49 (`:260-261`) for a write that committed.
    - Agent37 guard: every exit except 0 and the definitive rejections goes
      to the reconciler (`src/runtime/file.rs:130-150`, `:254-263`). The
      reconciler reports a commit when the target matches the expected size
      and digest.
  - **A renamed temporary directory escapes cleanup.** The writer creates a
    root-owned temporary directory beside the target
    (`regular_file_write.py:79-110`) and removes it only by name
    (`:113-121`). The workload owns that parent directory, so it can rename
    the temporary directory.
    - Effect: the renamed directory stays, and the workload cannot remove it
      while it holds the staged file. An interrupted commit then stays
      unconfirmed.
    - Agent37 guard: none. The adapter returns `FileWriteUnconfirmed` when it
      cannot prove the commit.
  - **Normal cleanup does not sync the parent directories.** `clean_attempt`
    (`src/trusted_runtime/helpers/common.py:172-181`) removes the two attempt
    directories by full path and syncs neither parent. The abandon helper
    syncs the parent (`abandon.py:42`).
    - Effect: a crash after cleanup can leave an empty attempt directory.
    - Agent37 guard: none.
  - **The image loader fails after an entry that returns no text.**
    `image_loader.py:10-15` writes the result of the entry to stdout. An entry
    that returns `None`, such as `image_cache_cleanup`, raises a `TypeError`.
    The loader then exits 49 after the entry did its work.
    - Agent37 guard: Agent37 calls only entries that return an
      acknowledgment (`src/trusted_runtime/image.rs:40-56`). The cache
      cleanup runs inside the quiesce entry.
  - **The credential-file check misses files below an unreadable
    directory.** `image_clean_workload` runs as the workload and checks
    `.git-credentials`, `.netrc`, and `.ssh/id_rsa` with `os.path.exists`
    (`src/trusted_runtime/helpers/image_scrub.py:12`, `:80-82`).
    `os.path.exists` returns false when a parent denies access. So a setup
    command that sets `~/.ssh` to mode 0000 hides `~/.ssh/id_rsa`, and the
    image keeps the key.
    - Agent37 guard: none. Image preparation runs the copied quiesce step
      unchanged (`src/backend/image_scrub.rs:25-40`).
    - The shared helper that Boat and InstaBox run is fixed. The branch
      `calummoore/instabox-sandbox-provider-egfl` fixed it on 5 December
      2026, with the option that the user chose that day
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:80-85`).
      The shared check calls `os.stat` as the workload, and it follows
      symlinks. It counts a credential path as absent only after
      `FileNotFoundError` or `NotADirectoryError`. Every other error, such
      as "permission denied", fails image preparation, and Boat and
      InstaBox report `ImageScrubFailed`. The fixture cases
      `scrub_credentials` and `credential_links` in
      `crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_fixture.py`
      cover the rule.
    - Only the Agent37 copy and E2B keep the gap. This item owns the gap of
      the Agent37 copy, which gets the fix through the swap of
      `plans/follow-ups/agent37-copied-trusted-runtime.md`. E2B has the
      same gap, because `test ! -e` passes for an unreadable parent
      (`crates/sandbox-e2b/src/backend/image_realization.rs:66-68`).
      `plans/follow-ups/image-scrub-rules-copied-per-provider.md` owns the
      E2B gap. So the shared Python rule is now stricter than the E2B rule.
  - **The capture helper keeps all output for a zero limit.**
    `image_capture.py:17-21` runs `del tail[:-limit]`. For a limit of 0, that
    deletes nothing, so the helper keeps every byte and reports one count
    byte more than it kept.
    - Agent37 guard: Agent37 always passes the shared limit of 4,096 bytes
      (`src/backend/image_phase.rs:51-54`).
  - **The read header decoder accepts a JSON array.** `ReadWire`
    (`src/trusted_runtime/staged.rs:28-36`) derives `Deserialize`, and serde
    also accepts its five fields as a positional JSON array.
    - Agent37 guard: since commit `8afca9a` of 2 December 2026, file reads
      and terminal transcript reads share one download, which refuses a
      header that does not start with `{` before it decodes the header
      (`src/runtime/export.rs:27-31`). Before that commit, only the
      transcript read had this check. Since commit `244d4bb` of 3 December
      2026, that check is the object-only decoder of `src/reply.rs:1-23`,
      which the control and exec replies and the other helper replies also
      use.
  - **The supervisor event decoder accepts a JSON array.** `Inner`
    (`src/trusted_runtime/process.rs:29-39`) derives `Deserialize` with
    `deny_unknown_fields`, and `EventDecoder::event` decodes each event line
    with `serde_json::from_slice` (`:71`). Serde also accepts its seven
    fields as a positional JSON array, and `deny_unknown_fields` does not
    stop that. The Agent37 process reader decodes each line through it
    (`src/process/batch.rs:64`), so this decoder does not use
    `src/reply.rs`.
    - Effect: an event line in array form counts as a valid event.
    - Agent37 guard: none in code. Only the root supervisor of the attempt
      writes event lines, to root-owned storage that the workload cannot
      write, and the workload output reaches a line only as base64 in its
      `data` field. So an array line needs a fault of the trusted
      supervisor.
  - Four more defects of the copy already have their own items. Each item
    records the same defect in the shared helpers that Boat and InstaBox
    run. The Agent37 facts are here:
    - The storage-lock timeout exits 49 like a record fault:
      `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`.
      The Agent37 root wrapper waits for the shared lock within its budget
      and exits 85, which the adapter reports as `BackendUnavailable`
      (`src/runtime/helpers/terminal_action.py:15-24`,
      `src/runtime/terminal_action.rs:44-49`). Restored cleanup has no such
      wait, so its lock timeout still gives an internal error.
    - Close waits only 2.75 seconds for the supervisor to exit:
      `plans/follow-ups/boat-close-wait-misses-final-sync.md`. In the copy,
      the wait is at `src/trusted_runtime/helpers/terminal_control.py:10` and
      `:175-184`. The Agent37 close reports exit 49 as an internal error
      (`src/backend/terminal_operations.rs:118-149`). No guard.
    - A failed capture publication after a synced transcript reports
      `Failed`: `plans/follow-ups/boat-capture-completion-can-report-failed.md`.
      In the copy, the publication is at
      `src/trusted_runtime/helpers/terminal.py:98-119`. No guard.
    - Restored cleanup stops every process whose command line contains
      `sandbox-drive-`: `plans/follow-ups/boat-drive-helper-stop-not-shared.md`.
      In the copy, the stop is at
      `src/trusted_runtime/helpers/terminal_cleanup.py:3` and `:43-58`.
      The Agent37 image scrub runs a stop of the same helpers
      (`src/trusted_runtime/helpers/image_scrub.py:21-25`, `:102`). Agent37
      has no drive helpers, so both stops can only end unrelated processes.
      No guard.
- **Problem:** The copied helpers and the shared writer and reconciler carry
  the defects above, each with its line. The Agent37 adapter guards most of
  them in its own wrappers. The credential-file check
  (`src/trusted_runtime/helpers/image_scrub.py:80-82`), the supervisor event
  decoder (`src/trusted_runtime/process.rs:71`), and the four defects with
  their own items have no guard.
- **Impact if no action:** An image can keep a credential file that a setup
  step hid below an unreadable directory. Each adapter that runs these
  helpers without the Agent37 guards meets the other defects, and Boat
  already meets the working-directory defect.
- **Root question:** How do the shared helpers get the fixes for the defects
  that the Agent37 work found, so that no adapter needs its own guard?
- **Options:**
  - **A.** Fix only the defects that reach an adapter today: the
    credential-file check, the working directory of Boat, and the four items
    above. Leave the guarded defects. Effort: Medium. The guards then stay
    the only protection.
  - **B.** Fix the defects in Agent37 wrappers now, as
    `src/runtime/helpers/resize_process.py` overrides copied functions.
    Effort: Medium. Boat and E2B keep the defects, and the swap must keep or
    drop each wrapper.
  - **C.** Fix each defect in `sandbox-runtime-assets` after the shared
    helpers reach `main`, each with a real-account regression test. Then
    remove each Agent37 guard that a fix makes unneeded. Agent37 gets the
    fixes through the swap of
    `plans/follow-ups/agent37-copied-trusted-runtime.md`. Effort: Large.
- **Left out:** Edits of the copy: the trusted helper source decision of
  2 December 2026 forbids them, so that the swap stays mechanical.
- **Wider fix:** C. One fix in the shared code reaches every adapter, and
  the adapter guards can go.
- **Previous examples:** The shared-helper branch fixed three High helper
  defects in commit `f42721a` and deleted their Boat items.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: this work waits
    for the shared helpers on `main`, and it reaches Agent37 through that
    swap.
  - The four items named above: each holds one defect of this list in full.
    Fix them in the same shared change, or in their own branches. They are
    `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`,
    `plans/follow-ups/boat-close-wait-misses-final-sync.md`,
    `plans/follow-ups/boat-capture-completion-can-report-failed.md`, and
    `plans/follow-ups/boat-drive-helper-stop-not-shared.md`.
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: it shares
    the credential rule between E2B and Boat. Make the unreadable-parent fix
    in that shared rule.
  - `plans/follow-ups/boat-deletion-replies-accept-json-arrays.md`: the same
    class as the read header and event decoder defects here, a derived
    decoder that accepts a JSON array, in the Boat deletion replies. Neither
    item waits for the other.
  - `plans/follow-ups/shared-deletion-proof-rule.md`: the same class in
    provider deletion answers. Its rule asks for named fields of a JSON
    object. Neither item waits for the other.
- **Recommendation:** C. It fixes each defect once for every adapter.
- **Action:** fix after merge, apply C, because the shared helpers must reach
  `main` first, and each defect is rare or already guarded in Agent37.
