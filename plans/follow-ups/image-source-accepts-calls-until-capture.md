# Image sources accept other calls until capture

- **Severity:** High. **Likelihood:** Rare. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, finding 7,
  and its finding check. Option D and the Boat fact come from that check.
  Updated the same day after a fresh check of the item.
- **Location:** `crates/sandbox-instabox/src/backend/image_scrub.rs:77-80`
  (the `image::QUIESCE` step of `scrub_and_measure`),
  `crates/sandbox-instabox/src/backend/images.rs:50-62`,
  `crates/sandbox-boat/src/backend/image_scrub.rs:56`,
  `crates/sandbox-boat/src/backend/images.rs:50-62`,
  `crates/sandbox-e2b/src/backend/image_realization.rs:22-70`
  (`QUIESCE_AND_SCRUB`), `crates/sandbox-instabox/src/process/execution.rs:51-99`
  (`prepare`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:13`
  (`supervise`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:108`
  (`initialization_lock`), `crates/sandbox-interface/src/consumer.rs:16-24`
  (`SandboxConsumer`),
  `docs/instabox-terminals-images-and-screens.md:67-69`,
  `docs/boat-runtime.md:207-210` and `:223-225`,
  `docs/sandbox-image-contract.md:34-52`, and `docs/juno-adoption.md`,
  section Durable Image Orchestration.
- **Reason:** Cal chose option C on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Image preparation:** the `prepare_image` call, which stages files, runs
    setup and verification, scrubs, and measures a caller-owned source.
  - **Live snapshot:** a saved copy that the provider takes while the source
    keeps running.
  - **Workload stop:** the shared scrub step `image::QUIESCE`, which stops
    the workload processes that run when the step runs.
  - **Consumer class:** `SandboxConsumer`, the class that each sandbox carries
    in provider metadata: `Runtime` or `Browser`.
  - **Attempt:** one trusted runtime operation with its own bootstrap, such as
    a process, a file read, a file write, or a terminal.
- **Background:**
  - Preparation runs on a source that the caller created. The caller
    persists the measured size and then creates the snapshot in a separate
    call (`docs/sandbox-image-contract.md:34-52`, section Durable Image
    Phases).
  - The scrub stops the workload before the measurement.
    `docs/instabox-terminals-images-and-screens.md:67-69` says that it "stops
    every workload process before the measurement, because a live InstaBox
    snapshot does not pause the source and a later write can land in the
    snapshot".
    `docs/boat-runtime.md:223-225` says the same for Boat.
  - The workload stop covers only the processes that run when it runs. Nothing
    stops a new call after it. On InstaBox, `prepare` in
    `crates/sandbox-instabox/src/process/execution.rs` reads the machine and
    bootstraps an attempt for every process call. The shared `supervise`
    (`process.py:13`) then starts the child under the attempt's
    `child_lock`, after the `release` marker and a `cancel` check.
  - So an overlapping process call can start a workload process after the
    stop: during the later scrub steps, or after preparation returns and
    before the capture ends. The finding check of 4 December 2026 found the
    same on Boat: an overlapping Boat process call can start a workload
    process after Boat's stop (`crates/sandbox-boat/src/backend/image_scrub.rs:56`)
    and before the save.
  - E2B has a wider window. Its scrub script `QUIESCE_AND_SCRUB`
    (`crates/sandbox-e2b/src/backend/image_realization.rs:22-70`) stops only
    the configured named processes, the drive helpers, and the jobs of its
    own shell. E2B capture pauses the source only for its checkpoint and
    resumes it when the checkpoint ends (`docs/e2b-adapter.md`, section
    Transport And Reconciliation).
    So on E2B, any workload process, also one that an earlier call started,
    can change the source from the start of preparation until the capture
    pauses it.
  - The adapters reach the source in two ways during preparation:
    - InstaBox runs its own steps through its public entries:
      `prepare_source` calls `write_file` and, through `image_phase::run`,
      `stream_process` (`crates/sandbox-instabox/src/backend/images.rs:50-62`).
    - Boat runs them through its internal runtime: `backend.runtime.write_file`
      and `backend.runtime.stream_process`
      (`crates/sandbox-boat/src/backend/images.rs:50-62`).
  - The machine-wide lock of the shared trusted helpers is `bootstrap-lock`,
    which every attempt bootstrap takes (`initialization_lock`,
    `bootstrap.py:108`). E2B does not use these helpers for its processes.
  - No doc stops other calls on the source during preparation.
    `docs/juno-adoption.md`, section Durable Image Orchestration, tells the
    consumer only to create the source once and to call `prepare_image`
    once.
  - The Boat decision of 28 November 2026 on image sources chose that capture
    follows the resumable lifetime, so image sources are `IdleAutoPause`
    sandboxes. It rejected a source that only the caller owns, a profile
    flag, and a typed capture field. `docs/boat-runtime.md:207-210` states
    it: "The adapter has no caller-only source, profile flag, or typed
    capture field for image sources, because the resumable lifetime already
    gives a capture-enabled source."
  - Each InstaBox scrub step runs through the controller's login startup. So
    a login profile that loads a file that setup can write runs at each later
    scrub exec, as `plans/follow-ups/instabox-login-startup-files-unverified.md`
    records. A check inside the machine is only as strong as the fix of that
    item.
  - The fix gets harder later. Each caller workflow that creates ordinary
    sources for images adds work to a class-based fix.
- **Problem:** The workload stop covers only the processes that run when it
  runs. On InstaBox and on Boat, an overlapping call can start a workload
  process after the stop and before the capture ends. On E2B, the window
  covers the whole preparation.
- **Impact if no action:** Preparation can succeed while a new process changes
  the files that the scrub cleaned or that the measurement counted. The saved
  image can then hold changes that verification never checked.
- **Root question:** How does the source stay unchanged by every call other
  than the preparation's own calls, from the start of preparation until the
  capture ends?
- **Options:**
  - **A.** The caller reserves the source. Effort: Medium.
    - `docs/sandbox-image-contract.md` and `docs/juno-adoption.md` then say
      that the caller sends no other call to the source from the start of
      preparation until the snapshot creation ends, and that an overlapping
      call can fail.
    - The caller also waits for its earlier calls on the source to end before
      it starts preparation.
    - For process calls, an overlapping call can start a workload process
      that changes the prepared source. The rule makes that a caller error.
    - It is the same rule as option B of
      `plans/follow-ups/instabox-image-scrub-races-port-publish.md`, option I
      of `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`,
      and option G of
      `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`.
      One user decision covers all four items.
    - E2B: the rule is provider-neutral, so it covers E2B too.
    - Cost: a new caller rule in the shared contract, so it needs the user.
      Nothing in the adapter enforces it, and every caller must keep it.
  - **B.** An InstaBox preparation state, checked where workload processes
    start. Effort: Large.
    - Preparation records a state in the root-owned trusted state on `/data`.
      The state names the source machine, so a machine created from the image
      ignores it.
    - The state also holds a random token that the preparation keeps in
      memory. Each of the preparation's own attempts carries that token in
      its digest-checked bundle, so the check can tell them from other calls.
    - `supervise` checks the state and the token under `child_lock` before it
      starts the child, as an adapter option of the shared supervisor. So a
      start that was queued before the state also sees it.
    - The state stays through the capture. Test a queued process start.
    - E2B: not covered, because E2B runs no shared supervisor.
    - Cost: a new refusal of process calls on a prepared source, so it needs
      the user. It covers process starts on InstaBox only, and it runs inside
      the machine.
  - **C.** An image-source class that the source gets at creation. Effort:
    Large.
    - For example a third `SandboxConsumer` value. The caller creates each
      image source with it.
    - Each public runtime entry refuses a call on an image source with a
      typed error before dispatch. The entries already read the sandbox
      record: each InstaBox call reads the machine first, and each Boat call
      reads the sandbox in Boat's access gate.
    - The preparation's own calls skip the check by their path. Boat already
      runs them through its internal runtime. InstaBox must move them from its
      public `write_file` and `stream_process` to internal entries.
    - It covers every call kind and the time before the stop, through every
      adapter instance, with no record inside the machine. It also refuses a
      browser session as an image source, and port ingress refuses an image
      source, which closes the race of
      `plans/follow-ups/instabox-image-scrub-races-port-publish.md`.
    - E2B: E2B checks no class today. Its control client already reads the
      sandbox detail before each connect (`docs/e2b-adapter.md:105`), so each
      E2B entry can check the class on that read.
    - Cost: it reopens the Boat decision of 28 November 2026, which rejected
      a caller-only source, a profile flag, and a typed capture field. It
      changes the class rule of `docs/sandbox-contract.md:22-26`, the public
      interface type, and the caller workflow. It needs the user. If the user
      keeps that Boat decision, D is the strongest option left.
  - **D.** A prepared-source fence in the shared trusted helpers for every
    attempt kind. Effort: Large.
    - A root record that names the machine, written under the bootstrap
      lock, with a random token as in B.
    - The shared bootstrap refuses every new attempt whose bundle does not
      carry the token, and the supervisor checks again under its launch lock,
      `child_lock`.
    - The scrub cancels the attempts that have not started their child, and
      port publish refuses the recorded machine.
    - A contract rule and a conformance case.
    - E2B: not covered, because E2B runs its processes without the shared
      trusted helpers. E2B would need its own fence.
    - Cost: a new refusal of every call kind on a prepared source and a
      contract rule, so it needs the user. It runs inside the machine. Boat
      and InstaBox both use it.
- **Left out:**
  - A final process scan before the capture. It fails the goal, because it
    leaves a window between the scan and the capture.
  - Suspend the source. InstaBox refuses a save of a suspended machine
    (`docs/instabox-adapter.md`, section Saved Snapshots), and Boat captures a
    running source.
  - An adapter-local lock. It fails the goal across adapter instances.
  - A lease label on the machine without a record inside the machine. A call
    that read the machine before the label still starts its work.
  - Freeze the workload control group. It fails the goal for a process that
    a later call starts outside the frozen group, unless every start joins
    the group, and then it is the fence of D with more parts.
  - Verify the image on a restored machine. It finds a change only after the
    capture, and the saved image keeps the change.
  - Build the image away from a live source. It breaks the durable image
    phases of `docs/sandbox-image-contract.md`, which prepare a caller-owned
    source and capture it in a separate call.
- **Wider fix:** C. One class at creation refuses every other call before
  dispatch, through every adapter instance and in every adapter, and it also
  refuses browser sessions as image sources.
- **Previous examples:** The port-publish race and the two staging races have
  the same cause: no rule and no mechanism keeps other calls off the source
  from preparation to capture.
  `plans/follow-ups/instabox-image-scrub-races-port-publish.md`,
  `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`,
  and `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`
  record them.
- **Related:**
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    cause. Option A here is option B there. Option B here is an in-machine
    record, as option C there is. Option C here also closes that item,
    because port ingress then refuses an image source. Option D here holds
    the wider fix C of that item, because its fence makes port publish refuse
    the recorded machine. So that wider fix stays open here after option A
    there lands. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
    and `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same cause for file calls. Option A here is option I and option G
    there, so one user decision covers them. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    scrub path and a second route. Options B and D here run inside the
    machine, after the login startup of each exec, so they are only as strong
    as the fix there. Option C here does not wait for it.
  - `plans/follow-ups/browser-session-image-sources-pass-preparation.md`: a
    shared wider fix. Option C here also refuses a browser session as an
    image source, which is option E there. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link. The scrub step that option D here adds runs on the same budget and
    in the same step list as the shared runner there. Neither item waits for
    the other.
  - `plans/follow-ups/workload-launchers-lack-shared-child-entry.md`: a weaker
    link, the same function, `supervise`. Options B and D here add a check
    before the child starts, and option B there moves the child start into
    one shared entry. Whichever change lands second keeps the check of the
    other. Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    weaker link, the same shared attempt storage. Option D here cancels the
    attempts that have not started their child, and option C there reclaims
    abandoned attempts. Build both on one rule for finding unstarted
    attempts. Neither item waits for the other.
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: the same
    class rule. Its options B, C, and D state in the contract docs which
    operations each consumer class allows, and option C here adds a third
    class for image sources. A class list there must then cover that class
    too. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same function, `supervise`. Options B and D here add a check
    under `child_lock` before the child starts, and option B there adds the
    refusal of a launch after the cutoff at the same point. Whichever change
    lands second keeps the check of the other. Neither item waits for the
    other.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: a weaker
    link, the same rule for an attempt that has not started its child.
    Option D here cancels such attempts in the scrub, and option C there
    makes `terminate_group` report that it cancelled such an attempt. Both
    use the `cancel` marker under `child_lock`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:211-218`
    and `process.py:34-36`). Build both on one rule. Neither item waits for
    the other.
  - `plans/follow-ups/image-contract-omits-source-state-after-capture.md`:
    the same phase of image construction. Its options state the source state
    after capture, and the options here change which calls reach the source
    before capture. Neither item waits for the other.
- **Recommendation:** C. It keeps every other call off the source before
  dispatch, for every call kind, every adapter instance, and every adapter.
- **Decision:** Cal decided on 5 December 2026 to apply option C, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply C, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
