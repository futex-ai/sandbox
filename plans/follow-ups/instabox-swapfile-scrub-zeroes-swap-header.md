# Swapfile scrub zeroes the swap header page

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Small. **Confidence:** Low. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1. The
  orchestrator raised this question in the fix round of that review. It has
  no finding number.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/helpers/image_swap.py`
  (`image_swap_entry` and `image_swap_overwrite`),
  `crates/sandbox-instabox/src/backend/image_scrub.rs:86-89` (the `SWAP`
  step of `scrub_and_measure`),
  `crates/sandbox-instabox/tests/runtime_image/fixture.py` (the `header` case
  of `swap_erase`), `crates/sandbox-instabox/tests/runtime_image.rs`
  (`image_swap_scrub_zeroes_every_byte_including_a_swap_header`),
  `crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:45`,
  `crates/sandbox-instabox/README.md:493`, and
  `docs/instabox-terminals-images-and-screens.md:74-79`, section Image
  Preparation.
- **Reason:** The recommended option changes a requirement of
  `docs/instabox-terminals-images-and-screens.md`, and nobody has checked
  what a machine created from a snapshot does with the swapfile.

- **Terms:**
  - **Image scrub:** the trusted cleanup that InstaBox image preparation runs
    as root on the source before it measures the size. `scrub_and_measure`
    in `crates/sandbox-instabox/src/backend/image_scrub.rs` runs its steps.
  - **Swapfile step:** the scrub step `image_swap_entry` in
    `crates/sandbox-instabox/src/trusted_runtime/helpers/image_swap.py`. It
    turns `/data/swapfile` off and overwrites the file with zeros.
  - **Swap header page:** page 0 of a Linux swap area. `mkswap` writes it,
    and `swapon` reads it.
- **Background:**
  - InstaBox image preparation, `prepare_image` in
    `crates/sandbox-instabox/src/backend/images.rs`, writes the input files
    and runs setup and verification as the workload. It then runs the image
    scrub and measures the size. The caller then creates a snapshot of the
    source.
  - A snapshot carries the root filesystem and `/data`. So each machine
    created from a prepared image gets `/data/swapfile` as the scrub left it.
  - `scrub_and_measure` runs the swapfile step after the port-agent check
    and before the completed-staging removal. It passes `/data/swapfile`,
    `/proc/swaps`, and `/usr/sbin/swapoff` (`image_scrub.rs:86-89`).
  - When `/proc/swaps` lists the file, the step runs `/usr/sbin/swapoff` on
    it (`image_swap_deactivate`). It fails unless the table then no longer
    lists the file. It then writes zeros over every byte of the file in
    place, calls `fsync`, and leaves swap off (`image_swap_overwrite`). It
    refuses a symlink and a file with more than one link. A missing file
    passes only when it is not active swap.
  - `docs/instabox-terminals-images-and-screens.md`, section Image
    Preparation, says: "The scrub zeroes every byte of `/data/swapfile`,
    because a snapshot carries that file and it can hold paged-out secrets."
    `crates/sandbox-instabox/README.md:493` says that `image_swap.py`
    "zeroes every byte of it in place".
  - A Linux swap area keeps its header in page 0. Page 0 holds the boot
    bits, the version, the last page, the bad-page count, the UUID, the
    label, and the signature `SWAPSPACE2` in its last 10 bytes. The kernel
    never writes swapped pages into page 0.
  - After the zeroing, the file has no signature. `swapon` refuses it until
    `mkswap` runs again.
  - Nobody has checked whether a machine created from a snapshot runs
    `swapon` on `/data/swapfile` at boot, or whether it re-creates the swap
    area. That check needs a live InstaBox machine, a snapshot of it, and a
    machine created from the snapshot. It needs InstaBox credentials, and it
    can cost money.
  - A draft of the swapfile step kept page 0 when it ended with
    `SWAPSPACE2`. The orchestrator removed that on 4 December 2026, before
    the first commit of the image-preparation branch, because keeping the
    page changes the requirement above. That change waits for the user. So
    the committed step, `396e85b`, zeroes every byte.
  - The test `image_swap_scrub_zeroes_every_byte_including_a_swap_header`
    (`crates/sandbox-instabox/tests/runtime_image.rs`) runs the `header`
    case of `swap_erase`. That case writes a page 0 that ends with
    `SWAPSPACE2`, with the page size from `os.sysconf('SC_PAGE_SIZE')`. It
    expects every byte of the file to be zero afterwards.
  - The unit test `image_scrub_uses_gate_controller_and_configured_arguments_in_order`
    (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:45`)
    pins the arguments of the swapfile step.
  - The confidence is Low, because only half of the problem is shown. The
    test shows the zeroing. The boot behaviour of a machine created from a
    snapshot is unchecked.
  - The fix gets harder later. Each image prepared before the fix keeps a
    zeroed swap header, and the fix does not change those images.
- **Problem:** `image_swap_overwrite` writes zeros from offset 0 to the end of
  the file, so it also zeroes the swap header page. A prepared image then
  holds a `/data/swapfile` that `swapon` refuses until `mkswap` runs. Nobody
  knows yet what InstaBox does with that file at boot.
- **Impact if no action:** If InstaBox runs `swapon` on the file at boot and
  does not run `mkswap`, every machine created from a prepared image runs
  without swap. Such a machine has less memory headroom than its source had.
- **Root question:** How does the image scrub remove every paged-out secret
  from `/data/swapfile` and still leave a valid swap area for machines
  created from the image?
- **Options:**
  - **A.** Change nothing. Every byte stays zeroed. Effort: Small.
    - Cost: a machine created from the image runs without swap if it runs
      `swapon` at boot without `mkswap`.
  - **B.** Keep page 0 when it ends with `SWAPSPACE2`, and zero every byte
    after it. Effort: Small.
    - The step takes the page size of the running kernel,
      `os.sysconf('SC_PAGE_SIZE')`, and reads the last 10 bytes of page 0.
      It zeroes a file without the signature, or a file shorter than one
      page, in full, as today.
    - The `header` case of `swap_erase` then expects page 0 to stay and
      every later byte to be zero. A case without the signature still
      expects every byte to be zero.
    - Rename the test `image_swap_scrub_zeroes_every_byte_including_a_swap_header`
      to its new outcome, for example
      `image_swap_scrub_keeps_the_swap_header_and_zeroes_every_later_byte`.
    - Change the doc sentence to say that the scrub zeroes every page after
      the swap header. Change `crates/sandbox-instabox/README.md:493` in the
      same way.
    - Page 0 keeps the UUID and the label that `mkswap` wrote. They hold no
      paged-out data.
    - Cost: it changes the requirement of
      `docs/instabox-terminals-images-and-screens.md`, so it needs the user.
  - **C.** Zero every byte, then run `mkswap` on the file to write a fresh
    header. Effort: Medium.
    - The scrub passes `/usr/sbin/mkswap` as a fourth argument of the step,
      as it passes `/usr/sbin/swapoff` today. The step fails when `mkswap`
      fails.
    - The unit test `image_scrub_uses_gate_controller_and_configured_arguments_in_order`
      (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:45`)
      then expects the new argument.
    - Cost: a new trusted program call with its own failure path, and a
      stand-in program in the fixture, as `fake_swapoff` is for `swapoff`.
      The swap area gets a new UUID. It changes the requirement of
      `docs/instabox-terminals-images-and-screens.md`, so it needs the user.
  - **D.** First check on a live InstaBox machine whether a machine created
    from such a snapshot has swap. Then choose. Effort: Medium.
    - Cost: it needs InstaBox credentials and a live snapshot, and it can
      cost money. The choice waits for the check.
- **Left out:**
  - Remove `/data/swapfile` in the scrub. A is better on every point that
    anyone has checked. Both leave no paged-out data and no swap signature,
    and the removal also changes the requirement.
  - Truncate the file and allocate it again. `swapon` refuses a file with
    holes, and the new file has no signature either. So it gives the result
    of A at more cost.
- **Wider fix:** None. The problem is one step of one adapter, and B or C is
  its whole fix.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    scrub step list in `scrub_and_measure`, the same unit test
    `image_scrub_uses_gate_controller_and_configured_arguments_in_order`, the
    same real-account target `crates/sandbox-instabox/tests/runtime_image.rs`
    with its fixture, and the same doc section, Image Preparation of
    `docs/instabox-terminals-images-and-screens.md`. The changes do not
    conflict. Whichever item lands second keeps the step order and the
    arguments of the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    scrub path. The swapfile step runs through the controller's login
    startup, as every scrub step does. A fix there changes how the step
    starts, and a fix here changes what the step writes. The changes do not
    conflict, and neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same InstaBox step list and the same unit test. The shared
    runner of its option C takes over the loop that runs the swapfile step.
    Whichever change lands second keeps the steps of the other. Neither item
    waits for the other.
- **Recommendation:** B. Page 0 holds no paged-out data, so B keeps the
  security goal. Machines created from the image keep a valid swap area,
  whatever InstaBox does at boot.
- **Decision:** Cal decided on 5 December 2026 to apply option B, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because B changes the requirement of
  `docs/instabox-terminals-images-and-screens.md` that the scrub zeroes every
  byte of `/data/swapfile`, and no recorded user decision covers that change.
