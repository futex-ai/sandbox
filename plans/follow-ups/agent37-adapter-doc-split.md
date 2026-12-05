# Agent37 adapter doc is four times too long

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Docs or spec.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. Each milestone of the Agent37
  adapter plan added to the doc, and the plan kept the split for after the
  merge.
- **Location:** `docs/agent37-adapter.md:1-964`, `README.md:69`,
  `crates/sandbox-agent37/README.md:43`,
  `crates/sandbox-agent37/README.md:63`,
  `crates/sandbox-agent37/README.md:117-118`,
  `crates/sandbox-agent37/README.md:134`,
  `crates/sandbox-agent37/README.md:184`.
- **Reason:** The doc grew in the same branch that built the adapter, and a
  split moves every section, which would have conflicted with the parallel
  branches of that work.

- **Background:**
  - The `documentation` skill sets a target of about 250 lines for a protocol
    doc. It says: "When you touch a doc that passes the target, split it into
    linked pages in the same change."
  - `docs/agent37-adapter.md` has 964 lines. These are its sections, each
    with its first line:
    - Remaining Gaps (18), Authentication And Transport (37), Profiles And
      Templates (86), Secrets And Network (219), and Sizes (252).
    - Creation And Recovery (280), Lifetimes (361), Pause, Resume, And Wakes
      (413), Processes And Files (495), and Saved Snapshots (597).
    - Image Preparation, Terminals, And Screens (677), Port Ingress (802),
      Destruction And Data Retention (868), and Conformance And Live Tests
      (890).
    - Differences From E2B And Boat (900), and Assumptions That Need A Live
      Run (924).
  - Review round 1 of the Agent37 branch on 2 December 2026 added about
    80 lines of requirements to the doc and kept it in one file. Review
    round 2 on 3 December 2026 added about 70 more lines.
  - Boat splits its contract into `docs/boat-adapter.md`, 250 lines, and
    `docs/boat-runtime.md`, 240 lines. The adapter page holds the gaps,
    authentication, creation, lifetimes, secrets, capacity, snapshots, and
    destruction. The runtime page holds processes and files, port ingress,
    stop and resume, terminals, image preparation, and screens.
  - A split in two leaves each Agent37 page near 480 lines, so the target
    needs at least four pages.
  - These links point into the doc and must follow each moved section:
    - `README.md:69` (`#remaining-gaps`).
    - `crates/sandbox-agent37/README.md:43` (`#remaining-gaps`), `:63` and
      `:134` (`#profiles-and-templates`), `:117-118` (`#sizes` and
      `#lifetimes`), and `:184` (`#image-preparation-terminals-and-screens`).
    - Links inside the doc to `#assumptions-that-need-a-live-run`, `#sizes`,
      `#remaining-gaps`, `#lifetimes`, `#pause-resume-and-wakes`,
      `#destruction-and-data-retention`, and
      `#image-preparation-terminals-and-screens`.
  - Follow-up items cite lines of this doc, for example
    `plans/follow-ups/agent37-one-shot-deadline-contract.md`. Search
    `plans/follow-ups/` for `agent37-adapter.md` and update each citation.
- **Problem:** `docs/agent37-adapter.md` has 964 lines, nearly four times
  the target of 250 lines.
- **Impact if no action:** Each reader and each agent reads the whole page for
  one rule, and each later change makes the split larger.
- **Root question:** How is the Agent37 contract divided so that each page
  stays near the target?
- **Options:**
  - **A.** Split in two pages as Boat does: an adapter page and a runtime
    page. Effort: Medium. Each page stays near 480 lines.
  - **B.** Split in four pages. Effort: Medium. The line counts come from
    the section sizes of today.
    - The adapter page, about 300 lines: the gaps, authentication, sizes,
      creation, lifetimes, destruction, conformance, and the differences
      table.
    - The template page, about 170 lines: profiles, templates, the bootstrap
      checks, secrets, and the network.
    - The runtime page, about 250 lines: pause and wakes, processes and
      files, and port ingress.
    - The capture and terminal page, about 245 lines: snapshots, image
      preparation, terminals, screens, and the live-run assumptions.
  - **C.** Before the split, test each sentence with the protocol-doc test of
    the `documentation` skill, and move mechanics into the code and the
    README. Then split as B. Effort: Large.
- **Left out:** Keeping one page: it breaks the target of the
  `documentation` skill, which stays.
- **Wider fix:** None. The `documentation` skill already holds the rule.
- **Previous examples:** The Boat contract split into
  `docs/boat-adapter.md` and `docs/boat-runtime.md`.
- **Related:**
  - `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`,
    `plans/follow-ups/agent37-live-suite-first-run.md`,
    `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`,
    `plans/follow-ups/agent37-listener-guard-fails-on-new-sockets.md`,
    `plans/follow-ups/agent37-exec-slot-limits-reset.md`,
    `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`,
    `plans/follow-ups/contract-sandbox-absence-not-found.md`,
    `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`,
    `plans/follow-ups/agent37-snapshot-delete-races-new-revision.md`,
    and `plans/follow-ups/agent37-one-shot-deadline-contract.md`: each
    edits this doc. Do the split first, or with the first of them.
  - `plans/follow-ups/agent37-capture-hides-billing-refusal.md`: options A and
    B there edit the Saved Snapshots section of this doc. Do the split first,
    or in the same change.
- **Recommendation:** B. Four pages keep each page near the target, and the
  template rules get one home.
- **Action:** fix after merge, apply B, because the split moves every
  section, and no other open work depends on it.
