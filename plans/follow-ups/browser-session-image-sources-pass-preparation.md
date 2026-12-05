# Browser sessions pass Boat and E2B snapshot checks

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, finding 8:
  the problems outside the scope that its finding check found, and the code
  part of the wider fix of that check. The contract sentence of that wider
  fix is in `plans/follow-ups/image-contract-omits-source-class-rule.md`.
  Options B and E come from that check. Rewritten the same day after a fresh
  check of the item.
- **Location:** `crates/sandbox-boat/src/backend/image_source.rs:14-35`
  (`require_ready`), `crates/sandbox-boat/src/backend/snapshots.rs:57-67`
  (the class refusal of capture),
  `crates/sandbox-boat/tests/boat_control/image_source_tests.rs:78`,
  `crates/sandbox-e2b/src/backend/image_realization.rs:113-128`
  (`prepare_source`), `crates/sandbox-e2b/src/backend/snapshots.rs:41-58`
  (capture), `crates/sandbox-e2b/src/backend/sandboxes.rs:58-64` (create),
  `crates/sandbox-e2b/src/control/api.rs:24` (`get_sandbox`),
  `crates/sandbox-instabox/src/backend/identity.rs:20-33`
  (`require_snapshot_consumer`), `crates/sandbox-interface/src/consumer.rs:5-24`
  (`SandboxConsumer`), `docs/instabox-adapter.md:50-52` and `:204`, section
  Saved Snapshots, `docs/boat-runtime.md:212-216`, section Image Preparation,
  `docs/e2b-terminals-images-and-screens.md:75`, section Image Preparation,
  and `docs/e2b-adapter.md:115`, section Transport And Reconciliation.
- **Reason:** The direct fix changes the Boat and E2B adapters and the shared
  interface crate, outside the InstaBox image-preparation change.

- **Terms:**
  - **Consumer class:** `SandboxConsumer`, the class that each sandbox
    carries in provider metadata: `Runtime` for ordinary sandboxes, or
    `Browser` for browser sessions.
  - **Browser-session source:** a sandbox with the `Browser` class that a
    caller passes to `prepare_image` or to snapshot capture.
  - **`holdsCreatorLogins`:** a Boat sandbox field that says whether the
    sandbox holds the logins of its creator. Boat preparation accepts a
    source only when Boat reports `false`.
- **Background:**
  - `docs/sandbox-contract.md:22-26`, section Identity And Ownership, says:
    "`SandboxConsumer` separates ordinary runtime sandboxes from
    browser-session sandboxes. Backend creation requests preserve that class
    in provider metadata. Managed inventory returns it when recognized and
    uses `None` for older resources that lack the metadata; adapters must not
    guess. Operations that are not valid for a class fail with a typed error
    before dispatch."
  - The doc comment of `SandboxConsumer`
    (`crates/sandbox-interface/src/consumer.rs:5-15`) says that browser
    sessions "reject snapshot capture and snapshot-sourced creation". The
    interface defines preparation only for snapshot dispatch: "Prepares one
    durably recorded platform image source for snapshot dispatch"
    (`crates/sandbox-interface/src/capability_image_preparation.rs:11`).
  - InstaBox applies the rule to every snapshot operation:
    - It refuses a snapshot-sourced create of the browser class in local
      validation (`crates/sandbox-instabox/src/backend/validation.rs:101-106`).
    - `require_snapshot_consumer` (`identity.rs:20-33`) returns
      `RuntimeConsumerRequired { resource: Snapshot, consumer: Browser }`.
      Capture and the first preparation read both call it. Preparation calls
      it before its lifetime check.
    - Review round 2 of the image-preparation branch added the preparation
      refusal on 4 December 2026 without a user decision. The class rule above
      already requires a typed error before dispatch, the interface defines
      preparation only for snapshot dispatch, and the error variant exists.
  - Boat refuses a snapshot-sourced create of the browser class
    (`crates/sandbox-boat/src/backend/validation.rs:49-55`) and capture of a
    browser-session source (`crates/sandbox-boat/src/backend/snapshots.rs:57-67`).
    Its preparation does not check the class. `require_ready`
    (`crates/sandbox-boat/src/backend/image_source.rs:14-35`) checks only the
    state and `holdsCreatorLogins`.
  - E2B checks the class in no operation. It writes the class into metadata
    at creation (`crates/sandbox-e2b/src/backend/sandbox_metadata.rs:31-32`).
    Then:
    - Capture (`crates/sandbox-e2b/src/backend/snapshots.rs:41-58`) sends the
      snapshot create with no read of the source.
    - Preparation (`prepare_source`,
      `crates/sandbox-e2b/src/backend/image_realization.rs:113-128`) first
      calls `mapping::connection`, which connects to the source.
    - A create from a snapshot (`crates/sandbox-e2b/src/backend/sandboxes.rs:58-64`)
      accepts the browser class.
    - The E2B control API has `get_sandbox`
      (`crates/sandbox-e2b/src/control/api.rs:24`), so a check can read the
      class first. That is one more provider request for each preparation and
      capture.
  - `docs/instabox-adapter.md`, section Saved Snapshots, says at line 204:
    "Capture accepts any source that InstaBox accepts." Lines 50-52 of the
    same page say that capture refuses a browser-session source before
    dispatch. The capture refusal is older than the image-preparation branch,
    which only moved the check into `require_snapshot_consumer`.
  - The Boat test `ineligible_sources_refuse_before_deadline_update_or_runtime_access`
    (`crates/sandbox-boat/tests/boat_control/image_source_tests.rs:78`) holds
    rows of a source and its `SandboxState`, and it expects
    `SandboxStateConflict` for each row. So a browser-session case does not
    fit that table.
  - The fix gets harder later. Each new adapter with snapshots can copy the
    gap, as InstaBox preparation did.
- **Problem:** Boat preparation, E2B preparation, and E2B capture accept a
  browser-session source, and an E2B create from a snapshot accepts the
  browser class, against the class rule. `docs/instabox-adapter.md:204` says
  that InstaBox capture accepts any source.
- **Impact if no action:** A caller can change a running Boat or E2B browser
  session and get a measured size, and E2B can save a snapshot of a browser
  session, although the class keeps its credential material out of
  snapshots.
- **Root question:** How does every adapter refuse the snapshot operations
  that the browser class forbids, before it changes or dispatches anything?
- **Options:**
  - **A.** Fix Boat preparation and the InstaBox doc sentence only. Effort:
    Small.
    - In `require_ready`, check the class right after `access_gate::read`
      returns the source, before the state checks. Read it from the source
      labels, as Boat capture does, and return
      `RuntimeConsumerRequired { resource: Snapshot, consumer: Browser }`.
    - Add a separate test beside the `SandboxStateConflict` table in
      `crates/sandbox-boat/tests/boat_control/image_source_tests.rs`. It
      expects `RuntimeConsumerRequired` and no deadline update or runtime
      request, as the browser row of the InstaBox test
      `image_preparation_refuses_ineligible_sources_before_runtime_access`
      (`crates/sandbox-instabox/tests/instabox_control/image_source_tests.rs:69`)
      does.
    - `docs/boat-runtime.md`, section Image Preparation, states the refusal,
      as `docs/instabox-terminals-images-and-screens.md` does.
    - `docs/instabox-adapter.md:204` says that capture accepts any source that
      InstaBox accepts, except a browser-session source.
    - E2B: unchanged. Its preparation, capture, and create from a snapshot
      keep accepting the browser class.
  - **B.** Also refuse a source with a missing or unknown class. Effort:
    Small.
    - Cost: it refuses older sources that lack the class metadata and that
      work today, against the contract sentence that adapters must not guess.
      So it needs the user.
    - E2B: E2B writes the class at every create, so only its older sources
      lack it.
  - **C.** A, and the class rule in E2B. Effort: Medium.
    - E2B preparation reads the source with `get_sandbox` before
      `mapping::connection` and refuses the browser class. E2B capture reads
      it before the snapshot create. An E2B create from a snapshot refuses the
      browser class in local validation, as Boat and InstaBox do.
    - `docs/e2b-terminals-images-and-screens.md`, section Image Preparation,
      and `docs/e2b-adapter.md`, section Transport And Reconciliation, state
      the refusals.
    - Cost: one more provider read before each E2B preparation and capture,
      and E2B tests for the three refusals.
  - **D.** C, with one shared class check that every adapter calls. Effort:
    Medium.
    - For example, a method of `SandboxConsumer` that returns
      `RuntimeConsumerRequired { resource: Snapshot, consumer: Browser }` for
      the browser class. Boat, E2B, and InstaBox call it for preparation,
      capture, and a create from a snapshot.
    - Cost: a new public function of the interface crate.
    - E2B: as in C.
  - **E.** Accept only dedicated image sources, as option C of
    `plans/follow-ups/image-source-accepts-calls-until-capture.md` describes.
    Effort: Large.
    - Cost: the costs of that option. It reopens the Boat decision of
      28 November 2026 on image sources, so it needs the user.
    - E2B: E2B would need the new class at creation and a check at each
      runtime entry.
- **Left out:**
  - A caller preflight read before preparation. It adds a read, and
    preparation can still accept the source.
- **Wider fix:** D. One shared check then applies the class rule in every
  adapter. The contract sentence that binds a later adapter needs the user,
  so `plans/follow-ups/image-contract-omits-source-class-rule.md` holds it.
- **Previous examples:** InstaBox preparation had the same gap until the fix
  of 4 December 2026 on the image-preparation branch. Commit `256f0a9` had
  added the InstaBox capture path with its browser-session refusal, and
  `browser_source_cannot_capture_a_snapshot`
  (`crates/sandbox-instabox/tests/instabox_control/snapshot_capture_tests.rs:205`)
  tests that refusal.
- **Related:**
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: the doc part
    of the same wider fix. This item applies the class rule in the code, and
    that item asks whether the shared contracts state it. Its sentence holds
    for every adapter only after this item lands.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: a shared
    wider fix. Its option C, a class that each image source gets at creation,
    also refuses a browser session as an image source. It is option E here.
    Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: the same
    function, `prepare_source`, and the same kind of defect: preparation
    accepts input that a later step refuses, after it has changed the source.
    This item does not wait for the error choice there, because
    `RuntimeConsumerRequired` exists.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: a weaker
    link, the same file, `crates/sandbox-instabox/src/backend/identity.rs`,
    and the same question as option B here: a missing label fails closed or
    passes. Neither item waits for the other.
  - `plans/follow-ups/e2b-capture-pauses-one-shot-source.md`: the same code,
    E2B capture in `create` of `crates/sandbox-e2b/src/backend/snapshots.rs`.
    That item adds a one-shot check that reads the source detail before
    capture, which the E2B class check here also needs. Use one read for both
    checks. Neither item waits for the other.
- **Recommendation:** D. It applies the existing class rule in every adapter
  through one check, so no adapter can miss it again.
- **Action:** fix after merge, apply D, because the existing class rule
  already requires each refusal, so no condition of the decision test holds,
  and D changes Boat, E2B, and the interface crate.
