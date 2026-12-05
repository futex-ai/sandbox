# Image scrub removes export chunks before download

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-shared-helpers-and-fixes-n11o`, review round 2
  finding 9. Extended on 2026-12-04 from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1, finding 5,
  and its finding check: the same race in the InstaBox adapter. Options G
  and H come from that review, and options I and J from its check.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:129-131`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/files.py:149-152`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_staging.py:72-94`,
  `crates/sandbox-boat/src/trusted_runtime/staged.rs:19-40`,
  `crates/sandbox-instabox/src/files/read.rs:51-94` (`read_chunks`),
  `crates/sandbox-instabox/src/backend/image_scrub.rs:90-93` (the
  `image::STAGING` step of `scrub_and_measure`).
- **Reason:** The race needs an image scrub during a read of the same
  source, and each real fix changes the export transport or the staging
  lifecycle beyond the reviewed diff.

- **Terms:**
  - **Export:** the trusted `read` action. It writes the requested bytes as
    `chunk-N` files into the controller staging of the attempt, and it prints
    a header with the sizes and the digest (`export_file` and its
    `export_descriptor`, `files.py:23-52`). The read form of the shared
    `terminal-identity` action
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:180-204`)
    exports a transcript range in the same way, but it publishes no
    `finished` marker. Only InstaBox sends the read argument of that action
    today.
  - **`finished` marker:** a root-owned file in the root state of an
    attempt. It tells the image staging step that the attempt is complete.
  - **Image staging step:** the step of the image scrub that removes
    completed staging before Boat or InstaBox captures an image source.
- **Background:**
  - The `read` action is marked whenever it ends, also on an error. The
    completion step of `dispatch()` publishes the `finished` marker when the
    action returns (`files.py:129-131`, `:149-152`).
  - Boat downloads the chunks only after the action has returned.
    `read_verified_chunks` decodes the header (`staged.rs:25`) and then
    downloads each chunk (`:27-38`).
  - The image staging step removes an attempt that has a valid marker and no
    write fence (`image_staging.py:72-94`). So a scrub that runs between the
    export and the download removes the chunks.
  - A local check showed it. The helper declared a nine-byte chunk, the
    scrub returned success, and it deleted that chunk before the download.
  - A file read maps any error of `read_verified_chunks` to
    `runtime.unavailable()` (`crates/sandbox-boat/src/files/read.rs:91-94`).
    A transcript read does the same
    (`crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:67-70`).
  - The InstaBox image scrub runs the same shared staging step:
    `image::STAGING` in `scrub_and_measure`
    (`crates/sandbox-instabox/src/backend/image_scrub.rs:90-93`). It passes
    the staging root `/data/home/.sandbox-instabox` and the state root
    `/data/.sandbox-instabox`.
  - The InstaBox file read meets the same race. `read_chunks` in
    `crates/sandbox-instabox/src/files/read.rs` runs the `read` action
    (`:61`) and then downloads each chunk (`:76-89`). Any error of a download
    gives `BackendUnavailable`, through `backend.runtime_unavailable()`.
  - Each new adapter that uses the export adds a read path that the fix must
    change, so the fix gets harder later.
  - Option B of the deleted item `boat-file-staging-lacks-completion-record`
    accepted this race as a cost. Its text was: "a read that runs at the same
    time as the staging step can lose its chunks before the adapter
    downloads them. That read fails, and nothing leaks. The image phases at
    `docs/sandbox-image-contract.md:22-37` run no other step on the source
    during its preparation." The image phases are now in the section Durable
    Image Phases of that doc (`docs/sandbox-image-contract.md:34-52`).
  - On 1 December 2026, Cal decided to fix the three High helper defects in
    the shared helpers, in the plan decision "Inherited helper defects: B and
    C" (<https://github.com/futex-ai/sandbox/blob/f87375d3ebf3d51b680fc1067555c71bc83d7fd7/plans/instabox-adapter.md#L69-L74>). Commit `f42721a`
    applied the recommended option B of that deleted item, as its message
    says: "Each fix applies the recommended option of its follow-up item."
    Option A of that item was "a completion record for reads only", and it
    "leaves the write leftovers". The choice was B, "one completion record
    for process, read, and write attempts".
  - This item removes that accepted cost. It changes no decision: the marker
    and its removal rule stay.
- **Problem:** The `read` action publishes `finished` before the adapter
  downloads the chunks. An image scrub of the same source in that window
  removes the chunks, and the read fails. Boat and InstaBox both meet this
  race.
- **Impact if no action:** A Boat file read, a Boat transcript read, or an
  InstaBox file read can return `BackendUnavailable` although the helper
  exported the bytes. Nothing leaks, and a retry of the read can succeed.
- **Root question:** How does a read keep its exported bytes until the
  adapter has downloaded them, while the image scrub still removes completed
  staging?
- **Options:**
  - **A.** Document the trade-off: a read during image preparation can fail
    with `BackendUnavailable`. Effort: Small.
    - Cost: it adds a documented failure, so it needs the user.
  - **B.** The adapter re-exports once after a lost chunk. When a download
    fails because a chunk is gone, Boat or InstaBox runs a new export and
    downloads again. Effort: Small.
    - Cost: a second scrub can still remove the second export, and a large
      read exports twice.
  - **C.** Give each read a lease through its download deadline. The staging
    step keeps an export with a live lease, and the adapter ends the lease
    after the last verified chunk. Effort: Medium.
    - Cost: a lease file and its end in the read path, and an end call that
      can fail.
    - C keeps the exported chunks of a live read in staging. So an image
      saved while the lease is live can carry the file bytes. The decided
      option chose a failed read over that leak ("That read fails, and
      nothing leaks"), so C needs the user.
  - **D.** Let the staging step wait for a live export. Effort: Medium.
    - Cost: the image scrub then waits for a download that it cannot see,
      so it needs a bound.
  - **E.** Extend the staging lifecycle of option D of
    `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md` to
    reads. The scrub removes the chunks of a read only after the adapter
    resolves the read, or after its lease expires. Effort: Large.
    - Cost: it changes the staging rules of the read helper too.
    - E keeps the exported chunks of a live read in staging. So an image
      saved while the lease is live can carry the file bytes. The decided
      option chose a failed read over that leak ("That read fails, and
      nothing leaks"), so E needs the user.
  - **F.** Stream the verified bytes from the trusted helper, with no chunks
    on disk. Effort: Large.
    - Cost: the file bytes must take the same exec stream that already
      carries caller output
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:59`),
      with monitoring off.
      `docs/boat-adapter.md:133-134` says that monitoring off prevents
      retained command and output history. F rests on the same documented
      guarantee that the process path relies on today, so it needs no new
      credential. A run of the existing `live-boat` suite can confirm it.
    - On InstaBox, the bytes can take a streamed exec, as `Attempt::attach`
      (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:133-148`) does
      over `InstaboxRuntimeTransport::stream`
      (`crates/sandbox-instabox/src/transport/runtime.rs:133`).
      `docs/instabox-runtime.md:36-37` says that every exec sends
      `noHistory: true`, so InstaBox keeps no command text or output in its
      history. A run of the existing `live-instabox` suite can confirm it.
    - With no chunks on disk, the scrub has nothing to remove, and no copy
      of the bytes can reach a saved image.
  - **G.** Serialize reads and the image scrub in the adapter. The adapter
    does not start an image scrub on a source while a read on that source
    still downloads its chunks. Effort: Medium.
    - Cost: the adapter must track the running reads of each source, and
      the rule holds only for the calls through that adapter instance.
  - **H.** Take a durable lease on the source for preparation. The lease
    lets the running file calls finish before the staging step, and it
    holds until the capture ends. Effort: Large.
    - Cost: preparation and the capture are separate calls, so the caller
      and the adapter must coordinate the lease through a durable record.
      Other calls on the source then wait or fail, which the contract does
      not state, so H needs the user.
  - **I.** Reserve the source for preparation in the image contract. Effort:
    Small.
    - `docs/sandbox-image-contract.md` and `docs/juno-adoption.md` then say
      that the caller sends no other call to the source from the start of
      preparation until the snapshot creation ends, and that an overlapping
      call can fail.
    - For file reads, an overlapping read can fail with
      `BackendUnavailable`, as it can today.
    - Today `docs/juno-adoption.md`, section Durable Image Orchestration,
      tells the consumer only to create the source once and to call
      `prepare_image` once. No doc forbids other calls on the source during
      preparation.
    - The same rule is option G of
      `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`
      and option B of
      `plans/follow-ups/instabox-image-scrub-races-port-publish.md`. One
      user decision covers all three items.
    - Cost: a new caller rule in the shared contract, so it needs the user.
      Nothing in the adapter enforces it.
  - **J.** Write the read exports to a private memory filesystem that the
    snapshot does not carry. Effort: Medium.
    - The staging step then removes no chunks before a capture, and no
      saved image can carry the exported bytes.
    - Cost: each adapter must download the chunks from the new place, and
      nobody has checked that the file routes of Boat and InstaBox reach it.
- **Left out:**
  - A fixed cleanup delay. It still races a slow download. It also uses the
    whole scrub budget, new calls can start during the delay, and young
    staging can still reach the capture.
- **Wider fix:** F. No exported bytes stay on disk, so neither the scrub nor
  a saved image can reach them. Writes and processes have the same kind of
  gap. On InstaBox, a process attempt also publishes `finished` before the
  adapter's last `attach`. Option D of
  `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`
  covers write and process attempts with one completion rule.
- **Previous examples:** Option B of the deleted item
  `boat-file-staging-lacks-completion-record` named this race and accepted
  it as a cost.
- **Related:**
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same cause. The staging step trusts a marker that the helper writes
    before the adapter has used the result. There a write loses its bundle.
    Its option D keeps today's rule for reads, and it relies on F here to
    remove the chunks of reads. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same export. The Boat transcript read runs the `read` action today,
    so it has this race. Option C of that item moves it to the read form of
    `terminal-identity`, which publishes no `finished` marker, so the scrub
    never removes its chunks. If option F here lands first, the read form
    streams its bytes in the same way. Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same staging
    code. Its option D gives every attempt a lease. Option C here needs a
    lease for each read, so build both on one lease. Neither item waits for
    the other.
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: a weaker
    link, the same files, `files.py` and `image_staging.py`. Its option C
    moves the staging removal onto one directory API, and option F here
    writes no chunks. The changes do not conflict, and neither item waits
    for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: its
    option C plans the shared lease for InstaBox, with the reclaim rule of
    the Boat lease. Build the read lease of option C here on that lease. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    cause. The scrub removes state that another call on the same source
    still uses. Option I here is the same caller rule as option B there, so
    one user decision covers both. Neither item waits for the other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    InstaBox scrub path, `scrub_and_measure` in
    `crates/sandbox-instabox/src/backend/image_scrub.rs`. Its staging step
    runs through the login startup of that item. Its option F adds a seal
    check to the first scrub step, and this item changes what the staging
    step removes. Whichever fix lands second keeps the rule of the other.
    Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: the same
    cause for process calls. Option I here is option A there, so one user
    decision covers both. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same staging step, `image::STAGING`, and the same scrub budget.
    The shared runner of option C there runs that step under one 300-second
    deadline, and the wait of option D here spends that budget. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-large-terminal-read-misses-cutoff.md`: a
    weaker link, a shared approach. A large InstaBox terminal read downloads
    up to 64 chunks one after the other before its cutoff. F here, applied
    to that read, would remove those chunk downloads. The race here does not
    reach that read, because it publishes no `finished` marker. Neither item
    waits for the other.
- **Recommendation:** F. It removes the race and the exported copy on disk.
  If the transport proof of F fails, apply B. If the user wants the overlap
  rule written first, add I, which needs the user.
- **Action:** fix after merge, apply F, because the race is rare and F changes
  the export transport beyond the reviewed diff.
