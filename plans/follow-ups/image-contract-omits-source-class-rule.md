# Image contract omits the source class rule

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Docs or spec.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, finding 8:
  the contract sentence of the wider fix of its finding check. It was split
  from `plans/follow-ups/browser-session-image-sources-pass-preparation.md`
  the same day. Corrected the same day after a fresh check of the item.
- **Location:** `docs/sandbox-image-contract.md:59-62`, section Preparation
  Safety, `docs/sandbox-contract.md:22-26`, section Identity And Ownership,
  `crates/sandbox-interface/src/consumer.rs:5-15` (the doc comment of
  `SandboxConsumer`),
  `crates/sandbox-interface/src/capability_image_preparation.rs:11`,
  `crates/sandbox-interface/src/conformance_image.rs:13` (the image probe)
  and `:166-181` (`source_request`), and
  `crates/sandbox-interface/src/conformance.rs:271-289` (`sandbox_request`).
- **Reason:** Cal chose option C on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Consumer class:** `SandboxConsumer`, the class that each sandbox
    carries in provider metadata: `Runtime` for ordinary sandboxes, or
    `Browser` for browser sessions.
  - **Image probe:** `exercise` in
    `crates/sandbox-interface/src/conformance_image.rs`, the shared
    conformance check of image preparation, which runs today only inside the
    complete harness `exercise_backend`.
- **Background:**
  - `docs/sandbox-contract.md:22-26` says: "Operations that are not valid for
    a class fail with a typed error before dispatch." It does not say which
    operations are not valid for the browser class, or which layer checks
    the class.
  - The doc comment of `SandboxConsumer` (`consumer.rs:5-15`) says that
    browser sessions "reject snapshot capture and snapshot-sourced creation".
    It does not name image preparation, which the interface defines only for
    snapshot dispatch (`capability_image_preparation.rs:11`).
  - Section Preparation Safety of `docs/sandbox-image-contract.md` holds the
    other preparation rules. None of them says that preparation refuses a
    source that capture refuses.
  - So the adapters differ:
    - InstaBox refuses preparation, capture, and a create from a snapshot
      for the browser class.
    - Boat refuses capture and that create. Its preparation check,
      `require_ready` (`crates/sandbox-boat/src/backend/image_source.rs:15-35`),
      reads no class.
    - E2B refuses none of them.
    - `plans/follow-ups/browser-session-image-sources-pass-preparation.md`
      applies the existing rule in the code of every adapter, with no new
      requirement.
  - On 4 December 2026, review round 2 of the image-preparation branch fixed
    InstaBox preparation without a new contract sentence, because the
    existing rule already requires the refusal.
  - No conformance probe passes a browser-session source to preparation or
    capture. The shared request builders set `SandboxConsumer::Runtime`
    without a choice: `sandbox_request` (`conformance.rs:282`) and the image
    probe's `source_request` (`conformance_image.rs:175`). The image probe is
    `pub(crate)` (`conformance_image.rs:13`), and only `exercise_backend`
    calls it (`conformance.rs:261-268`).
  - The gap gets harder later. Each new adapter reads the shared contracts
    and can miss a rule that they only imply.
- **Problem:** The shared contracts do not say which snapshot operations the
  browser class forbids, that preparation refuses what capture refuses, or
  which layer checks the class. An adapter builder must infer these rules
  from three places.
- **Impact if no action:** A new adapter can repeat the gap that Boat and E2B
  have, and a reviewer must infer the rule each time.
- **Root question:** How do the shared contracts tell every adapter which
  snapshot operations the browser class forbids, and that preparation refuses
  every source that capture refuses?
- **Options:**
  - **A.** Change nothing. The class rule, the `SandboxConsumer` doc comment,
    and the preparation doc comment imply the rule. Effort: Small.
    - Cost: each adapter builder must infer it.
  - **B.** One sentence in Preparation Safety of
    `docs/sandbox-image-contract.md`: preparation refuses, before its first
    change, every source that capture refuses for a reason that the source
    read shows. Effort: Small.
    - Boat and E2B break the sentence until the code fix of
      `plans/follow-ups/browser-session-image-sources-pass-preparation.md`
      lands, because Boat preparation reads no class and E2B checks none.
    - Cost: a new shared requirement, so it needs the user.
  - **C.** B, and one sentence in Identity And Ownership of
    `docs/sandbox-contract.md`: each adapter checks the class before
    dispatch, and the browser class forbids snapshot capture, a create from a
    snapshot, and image preparation. Add image preparation to the doc
    comment of `SandboxConsumer`. Effort: Small.
    - Boat and E2B break the rule until that code fix lands.
    - Cost: new shared requirements, so it needs the user.
  - **D.** C, and a shared conformance case for the browser class. Effort:
    Medium.
    - The case goes in the image probe, which already takes lifecycle,
      snapshots, and image preparation.
    - `source_request` gets a consumer argument. The probe creates a second
      source with `SandboxConsumer::Browser`, passes it to `prepare_image`
      and to `create_snapshot`, and expects `RuntimeConsumerRequired` from
      both, with no snapshot to clean up. Then it destroys that source.
    - Today an adapter reaches the case only through the complete harness.
      Option A of `plans/follow-ups/image-probe-needs-unrelated-capabilities.md`
      exports the probe.
    - Cost: it is a test for the class, so it needs the user. Boat and E2B
      fail it until the code fix lands. It adds one sandbox to each run of
      the probe, and a live run can cost money.
- **Left out:**
  - State the rule only in each adapter doc. It fails the goal, because a new
    adapter reads the shared contracts.
- **Wider fix:** D. The contract states the rule, and the conformance case
  catches an adapter that skips it.
- **Previous examples:**
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: Preparation
    Safety requires the early check for staged files only
    (`docs/sandbox-image-contract.md:61`), and it leaves the same check for
    image commands unstated. Boat checks the size of every image command
    before provider access, and E2B checks only the staged files.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: no doc stated
    the scrub file rules of E2B, and the first Boat port of the scrub
    drifted from them in three details. Commit `3004710` of 28 November 2026
    fixed them.
- **Related:**
  - `plans/follow-ups/browser-session-image-sources-pass-preparation.md`: the
    code part of the same wider fix. The sentences here hold for every
    adapter only after that item lands, so land that item first or in the
    same branch.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: its
    option C adds a third consumer class for image sources. A sentence here
    that lists the operations of each class must then cover that class too.
    Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: the same
    section, Preparation Safety, and the same image probe. Its option D adds
    the rule that every image command passes validation before provider
    access, and a NUL case to the image probe. Option B here adds a sentence
    to that section, and option D here adds a case to that probe. Make the
    doc changes of both items in one branch. Neither item waits for the
    other.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`: the same
    section, Preparation Safety. Its option C adds the rule of image commands
    there, and option B here adds a sentence there. Make the doc changes of
    both items in one branch. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-file-steps-undocumented.md`: the same
    section, Preparation Safety. Its option B states the scrub file rules
    there, and option B here adds a sentence there. Make the doc changes of
    both items in one branch. Neither item waits for the other.
  - `plans/follow-ups/image-probe-needs-unrelated-capabilities.md`: a weaker
    link, the same image probe. Option D here adds a case to the probe that
    option A there exports. Neither item waits for the other.
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: a weaker
    link, the same harness flow. Option D here adds a case to the image probe
    that `exercise_backend` calls, and option C there regroups that call.
    Whichever change lands second keeps the case. Neither item waits for the
    other.
  - `plans/follow-ups/e2b-capture-pauses-one-shot-source.md`: a weaker link.
    That item applies a lifetime rule to E2B capture, and this item asks which
    snapshot operations the browser class forbids. Neither item waits for the
    other.
- **Recommendation:** C. It states every part of the rule where adapter
  builders read it, at a small cost. D best protects the codebase, because
  its conformance case also catches an adapter that skips the rule.
- **Decision:** Cal decided on 5 December 2026 to apply option C, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply C, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
