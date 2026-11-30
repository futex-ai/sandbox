# Completed file staging has no completion record

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #21. It
  holds the wider fix B of review finding 18. The final call of 2026-11-28
  extended it to read exports, from the problem that the finding check of
  finding 18 found at `crates/sandbox-boat/src/files/read.rs:55`.
- **Location:** `crates/sandbox-boat/src/trusted_runtime/helpers/image_staging.py:32-47`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/image_staging.py:72-94`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/files.py:20-45`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/files.py:48-71`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/process.py:52-61`,
  `crates/sandbox-boat/src/files/read.rs:47-61`,
  `crates/sandbox-boat/src/files/write.rs:79-86`.
- **Reason:** The review fixed uploaded bytes directly, and one completion
  record changes the process, read, and write helpers outside the scrub
  work.

- **Terms:**
  - **Attempt:** one trusted runtime operation with a random 32-character
    hex ID. Its controller staging is `/home/user/.sandbox-boat/<ID>/`, and
    its root state is `/var/lib/sandbox-boat/<ID>/`.
  - **Staging step:** the image scrub step `image_staging_entry`, at
    `image_staging.py:97-100`. It removes the staging of completed attempts
    before Boat captures the image source.
  - **`finished` marker:** a root-owned `0600` file in the root state of an
    attempt that holds the attempt ID. Only the process supervisor writes
    it, at `process.py:52-61`.
  - **Write fence:** the root record `/var/lib/sandbox-boat/fences/<ID>` of
    a file write. The shared writer removes it after a confirmed commit, at
    `crates/sandbox-runtime-assets/src/regular_file_write.py:256`. The
    `reconcile` action keeps it, also when it finds the write committed.
  - **Real-UID tests:** the tests under
    `crates/sandbox-boat/tests/trusted_runtime/` that run the trusted
    helpers as root and as real accounts through passwordless `sudo`.
- **Background:**
  - Image sources are `IdleAutoPause` sandboxes with snapshots on, by the
    owner's decision of 2026-11-28 on image sources. A saved snapshot copies
    the whole disk, controller staging included, into every sandbox that
    starts from it.
  - The staging step removes an attempt only when its root state holds a
    valid `finished` marker and no write fence exists for it, at
    `image_staging.py:72-94`. `docs/boat-runtime.md:203` says: "It removes
    only completed adapter staging."
  - A file read runs the trusted `read` action. `export_file` writes the
    requested bytes as `chunk-N` files into controller staging, at
    `files.py:20-45`. The adapter downloads them and then calls a
    best-effort `clean`, at `files/read.rs:59-61`. `Attempt::cleanup` has a
    2-second limit, at `trusted_runtime/attempt.rs:165-174`.
  - A terminal output read runs the same `read` action on the terminal
    storage, so it also stages `chunk-N` files. `read_transcript` builds that
    `Manifest::Read` at
    `crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:28-39`.
    Options A and B mark those attempts too. Its abandon guard at
    `transcript.rs:38` removes the staging only while Boat still runs
    trusted helpers.
  - A file write uploads chunks, runs `assemble`, and runs the writer. The
    direct fix of commit `3004710` of 2026-11-28 makes `assemble` unlink
    each chunk after it copies the chunk into the root-owned payload, at
    `files.py:48-71`. So a confirmed write leaves no caller bytes in
    staging.
  - After the writer succeeds, the write also calls a best-effort `clean`,
    at `files/write.rs:79-86`. The `clean` action removes both directories
    of the attempt, at `trusted_runtime/helpers/common.py:172-181`.
  - When the writer gives no clear result, the write runs `reconcile` or
    `reconcile-resolved`, at `files/write.rs:87-111`. `reconcile` keeps the
    fence. A write that it finds committed returns success with the fence
    kept, at `files/write.rs:99-102`.
  - The Boat wrapper `writer` at `trusted_runtime/helpers/files.py:74-86`
    starts the shared writer and reconciler of `sandbox-runtime-assets`. The
    README of that crate says: "Provider-specific changes belong in the
    owning adapter."
  - The staged `bundle.json` of a read holds the root, the path, the offset,
    and the size limit. The bundle of a write holds the root, the path, the
    size, and the digest.
- **Problem:** File operations write no completion record. When the `clean`
  of a completed read fails, its `chunk-N` files with the file bytes stay in
  controller staging, and the staging step skips them. When the `clean` of
  a completed write fails, its `bundle.json` and empty directories stay, and
  the staging step skips them too.
- **Impact if no action:** A saved image can hold copies of file contents
  that a read exported before preparation. Such a copy survives also when
  the scrub removes or checks the original, for example a credential file
  that the caller deleted before preparation.
- **Root question:** How does the image scrub find every completed adapter
  attempt, so that it removes all completed staging and keeps active and
  fenced attempts?
- **Options:**
  - **A.** Add a completion record for reads only. The trusted `read`
    action writes the `finished` marker after it writes the last chunk. The
    staging step then removes the chunks of a read whose `clean` failed. It
    leaves the write leftovers. Effort: Small.
  - **B.** Use one completion record for process, read, and write attempts.
    Effort: Medium.
    - Each trusted action that ends an operation writes the same root-owned
      `finished` marker in its root state.
    - The process supervisor keeps its marker. The `read` action writes the
      marker after its last chunk.
    - The Boat wrapper at `files.py:74-86` writes the marker after the
      shared writer exits with a known result. The shared asset does not
      change.
    - The staging step keeps one predicate: a valid marker, and no write
      fence. So a write that keeps its fence keeps its staging, as today.
    - Add real-UID cases: a read whose `clean` does not run, and a confirmed
      write whose `clean` does not run. Then run the staging step, and
      expect both attempts to be gone.
    - Keep the test
      `image_staging_cleanup_removes_completed_attempts_and_preserves_active_state_and_fences`
      at `crates/sandbox-boat/tests/trusted_runtime/image_storage_tests.rs:85`.
    - Cost: a read that runs at the same time as the staging step can lose
      its chunks before the adapter downloads them. That read fails, and
      nothing leaks. The image phases at
      `docs/sandbox-image-contract.md:22-37` run no other step on the source
      during its preparation.
  - **C.** Give image preparation its own staging root, and remove that
    root completely in the scrub. It covers only the input files of the
    preparation. Reads and writes from earlier calls stay. Effort: Large.
- **Left out:**
  - A longer limit or a retry for the best-effort `clean`. A best-effort
    call can still fail, and the staging step still cannot tell a completed
    attempt from an active one.
  - A guess from the shape of an attempt, such as an empty state directory
    and no fence. It breaks "It removes only completed adapter staging",
    because a write between its upload and `assemble` has the same shape.
  - A preparation failure when the `clean` of an input write fails. It adds
    a new failure for a write that committed, which only the user can add.
  - Change nothing. Exported bytes can keep reaching saved images.
- **Wider fix:** B. One record and one predicate cover every completed
  attempt, whatever operation made it.
- **Previous examples:** Commit `3004710` of 2026-11-28 fixed the same leak
  for uploaded write bytes with the `assemble` unlink. The process
  supervisor's `finished` marker is the only completion record today.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same code
    and an overlap. Both cover the chunks of a file read whose `clean`
    fails. That item reclaims staging that no live attempt owns, with a
    lease. This item lets the staging step remove completed staging at
    once. Do both in one branch, or let the staging step also accept an
    expired lease.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    runner file, `crates/sandbox-boat/src/trusted_runtime/helpers/process.py`.
    The fixes do not conflict.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same `read` export. Its option C replaces the transcript export with
    one combined helper. That helper must also write the `finished` marker
    that options A and B here add.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: it cites
    the same runner file, `process.py:17`, only as evidence. Its fix changes
    `crates/sandbox-boat/src/backend/image_phase.rs`. The fixes do not
    conflict.
- **Recommendation:** B. It removes every completed attempt with one rule
  and keeps the fence rule for writes.
- **Action:** fix after merge, apply B, because it reaches helpers outside
  the scrub work and adds no rejection of a valid request.
