# Boat and E2B sizes count bind mounts twice

- **Severity:** High. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1, a problem
  outside the scope that the finding check of finding 2 found.
- **Location:** `crates/sandbox-boat/src/backend/image_scrub.rs:68`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_measure.py`
  (`image_measure`),
  `crates/sandbox-runtime-assets/tests/trusted_runtime/image_storage_fixture.py`
  (`measure_same_device_bind`), `crates/sandbox-runtime-assets/README.md`
  (the `image` bullet of "What This Crate Does"),
  `crates/sandbox-e2b/src/backend/image_realization.rs:71-74`
  (`SIZE_COMMAND`),
  `crates/sandbox-e2b/src/backend/_tests_/backend_conformance_process.rs:29`,
  `crates/sandbox-e2b/src/backend/_tests_/image_safety_tests.rs:51`
  (`size_command_rejects_partial_output_from_failed_du`), and
  `docs/boat-runtime.md:226-227`.
- **Reason:** The Boat and E2B measurements are the same on the primary
  branch, and the over-count needs a bind mount on the root filesystem of the
  source.

- **Terms:**
  - **Image measurement:** the last step of image preparation. The shared
    entry `image_measure` runs `/usr/bin/du` as root and prints the total
    size in bytes.
  - **Measurement root:** a path from which `image_measure` counts apparent
    file sizes.
  - **Same-device bind mount:** a mount that shows a directory at a second
    path on the same filesystem. Each file below it then has two paths, and
    `du -x` follows both.
- **Background:**
  - Boat ends image preparation with the image measurement.
    `scrub_and_measure` in `crates/sandbox-boat/src/backend/image_scrub.rs`
    builds its command with no measurement root (`:68`). The entry then
    measures `/` alone.
  - `image_measure` checks that each root exists and is a canonical
    absolute path with no symlink. It passes every root to one `du -sbxc`
    run and returns the final `total` line. It fails unless `du` exits 0
    with no error output and a positive total. `-x` keeps `du` on the
    filesystem of each root, and `-b` counts apparent sizes.
  - InstaBox passes `/` and `/data`, so its `du` run has two arguments.
  - E2B does not use the shared entry. Its `SIZE_COMMAND`
    (`crates/sandbox-e2b/src/backend/image_realization.rs:71-74`) runs
    `du -sbx /` with one argument, and it takes the first number of the
    output as the size.
  - GNU `du` facts, tested on 4 December 2026 with coreutils 9.4 in a
    private mount namespace:
    - With one argument, `du -sbx P` counted a 1000-byte file twice when
      `P/A` was bind-mounted at `P/B`. It reported 2000.
    - With two arguments, `du -sbxc P P/B` gave a total of 1000, and
      `du -sbxc P/A P/B` gave 1000.
    - With two or more arguments, `du` tracks every file and directory that
      it has seen. With one argument, it tracks only files with more than
      one link.
    - With the one root given twice, `du -sbxc P P` printed one line for `P`
      and a total of 1000. `du` printed no line for the second `P`.
  - The finding check measured the review host. There, `du -sbx /var/lib`
    reported 270,000,163 bytes more than `du -sbxc /var/lib /var/lib/xkb`.
  - The `image` bullet of `crates/sandbox-runtime-assets/README.md` states
    the rule. With one root, such as the default `/` that Boat measures,
    `du` counts a same-device bind mount twice.
  - `docs/boat-runtime.md:226-227` says: "The size measurement runs as root
    and never returns a partial total." No doc says how Boat or E2B counts a
    bind mount.
  - Preparation returns the size as `size_bytes` of `BackendPreparedImage`,
    the "Observed retained image size in bytes"
    (`crates/sandbox-interface/src/backend_images.rs:36-37`). The durable
    image phases of `docs/sandbox-image-contract.md` tell the caller to
    persist that size and to keep it with the completed snapshot.
  - The severity is High, because the call returns a wrong size, and the
    severity scale grades wrong output High. The likelihood is Rare, because
    only a bind mount on the root filesystem of the source causes it.
  - The fix gets harder later. The caller stores each size with its
    snapshot, and the fix does not correct the sizes that callers stored
    before it.
- **Problem:** Boat and E2B measure `/` with one `du` argument. So `du`
  counts each file below a same-device bind mount twice, once at the mount
  and once at its source, and the returned size is too large.
- **Impact if no action:** A Boat or E2B source with a same-device bind
  mount reports an image size larger than its data. The caller stores that
  wrong size with the snapshot.
- **Root question:** How do the Boat and E2B image measurements count each
  file under `/` once, also when a bind mount shows it at a second path?
- **Options:**
  - **A.** Make `du` track every file also for one root. For example,
    `image_measure` gives the one root to `du` twice. Effort: Small.
    - The run of 4 December 2026 in **Background** shows the result: one
      line for the root, and the file counted once.
    - It changes only the shared helper, so every caller of the entry with
      one root gets the fix.
    - Add a one-root case beside `measure_same_device_bind` in
      `image_storage_fixture.py`, and update the rule in the README bullet.
    - Cost: with two arguments, `du` records the device and inode of every
      file and directory that it visits, so its memory grows with the number
      of entries under `/`. The fix relies on GNU `du` behaviour that a run
      showed, not on a documented option, so the fixture case must pin it.
      E2B keeps its own command, so its size stays too large.
  - **B.** Document the over-count in `docs/boat-runtime.md` and in
    `docs/e2b-terminals-images-and-screens.md`, each in its section Image
    Preparation. Effort: Small.
    - Cost: the sizes stay too large, and two protocol docs then accept a
      defect, so it needs the user.
  - **C.** Boat passes explicit measurement roots, as InstaBox does. With
    `/` and a second root on the saved disk, `du` gets two arguments and
    counts each file once. Effort: Medium.
    - Cost: Boat must first show which filesystems its saved disk carries,
      so that no root adds bytes that the image lacks. It fixes Boat only.
  - **D.** Apply A, and give `/` to `du` twice in the E2B `SIZE_COMMAND`
    too. Effort: Small.
    - The E2B command takes the first number of the output. With `/` given
      twice, that number counts each file once, because `du` prints no line
      for the second `/`.
    - The E2B conformance mock finds the command by the text `du -sbx`
      (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance_process.rs:29`),
      and `du -sbx / /` keeps that text. The test
      `size_command_rejects_partial_output_from_failed_du`
      (`crates/sandbox-e2b/src/backend/_tests_/image_safety_tests.rs:51`)
      runs the command with a fake `du`. Add an E2B case for the second `/`.
    - Cost: the costs of A, in two places. E2B keeps its own copy of the
      measurement, so the two copies can still drift.
- **Left out:**
  - Count with a Python walk that records each device and inode. `du` with
    two or more arguments already counts each file once, so A gives the
    same result with less code.
  - Subtract each bind mount that the mount table lists. It adds
    mount-table parsing for the result that A gives.
- **Wider fix:** D. Then no adapter counts a file twice when it measures one
  root.
- **Previous examples:** Review round 1 of the image-preparation branch found
  the same class in the multi-root measurement. A same-device bind mount
  below an earlier root counted twice. The fix of 4 December 2026 passes
  every root to one `du` run.
- **Related:**
  - `plans/follow-ups/image-scrub-rules-copied-per-provider.md`: the same
    E2B file, `image_realization.rs`, and the same cause. E2B keeps its own
    copy of a rule that the shared helpers hold for Boat. Its option B
    replaces the rule lines at `:63-69` with a shared asset, and option D
    here changes `SIZE_COMMAND` at `:71-74`. The changes do not conflict,
    and neither item waits for the other.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: a weaker
    link, the same doc paragraphs. Its option A edits the section Image
    Preparation of `docs/boat-runtime.md:221-228` and of
    `docs/e2b-terminals-images-and-screens.md`, where option B here adds a
    sentence. If both doc changes land, make them in one branch. Neither
    item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same Boat function, `scrub_and_measure`. The shared runner of
    its option C takes over the Boat measurement call
    (`crates/sandbox-boat/src/backend/image_scrub.rs:68`), which option C here
    changes to pass explicit roots. Option D here changes the shared helper
    `image_measure` and the E2B `SIZE_COMMAND`, not that call. Whichever
    change lands second keeps the measurement arguments of the other.
    Neither item waits for the other.
  - `plans/follow-ups/image-cache-refusal-test-accepts-late-failure.md`: a
    weaker link, the same fixture file, `image_storage_fixture.py`, and the
    same entry. Its option B adds `image_measure` to the set of step entries
    that the image loader runs, with no rename. Option A here changes the
    arguments that `image_measure` passes to `du` and adds a measure case to
    that fixture. The changes do not conflict, and neither item waits for
    the other.
- **Recommendation:** D. It fixes both callers that measure one root, with
  the change that a run already shows.
- **Action:** fix after merge, apply D, because the Boat and E2B measurements
  are unchanged by the image-preparation branch, and the over-count needs a
  bind mount on the root filesystem of the source.
