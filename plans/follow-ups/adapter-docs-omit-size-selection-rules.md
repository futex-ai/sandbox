# E2B and Boat docs omit their size rules

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, the finding check of review
  finding 15.
- **Location:** `docs/e2b-adapter.md:193-196` (create validation) and
  `docs/boat-adapter.md:60-69` (the Boat create list, with "The selected
  provider size." at line 67).
- **Reason:** The two protocol docs are outside the branch that found the
  gap, and stating a refusal rule in a protocol doc makes it a requirement
  that the user reviews.

- **Terms:**
  - **Provider size:** a `SandboxSizeSelection::ProviderSize` name.
  - **Resource amounts:** a `SandboxSizeSelection::Resources` selection,
    which gives vCPU, memory, and disk amounts.
- **Background:** The shared contract lets a create select a provider size or
  request resource amounts, and keeps a typed refusal for an unsupported
  selection (`docs/sandbox-contract.md:59-63`). Each adapter decides which
  selections it accepts. The E2B adapter refuses every size selection with
  `UnsupportedSizeSelection` before provider access
  (`crates/sandbox-e2b/src/backend/sandboxes.rs:128-132`). The Boat adapter
  accepts a provider size from its machine catalogue, and for a
  resource-amount selection it picks the first catalogue machine type with
  at least the requested vCPUs, memory, and disk; with no such type, or for
  an unknown name, it returns `UnsupportedSizeSelection`
  (`crates/sandbox-boat/src/catalogue.rs:45-57`,
  `crates/sandbox-boat/src/backend/validation.rs:39`). Other docs already
  state parts of these rules: `crates/sandbox-e2b/README.md:32-34` (E2B
  refuses both kinds), `crates/sandbox-boat/README.md:105-108` (Boat picks
  the smallest published size that meets all amounts), the workspace
  `README.md:63-64` ("E2B rejects explicit sizing."), and
  `docs/boat-adapter.md:166` ("An unknown size fails explicitly.").
- **Problem:** `docs/e2b-adapter.md:193-196` lists the create validation but
  does not say that E2B refuses every size selection. `docs/boat-adapter.md`
  states the selected provider size (line 67) and the refusal of an unknown
  size (line 166), but not the result of a resource-amount selection. The
  protocol docs are the home of these requirements, and the crate READMEs
  hold them now.
- **Impact if no action:** A caller that reads only a protocol doc can send a
  size selection that the adapter refuses, or cannot tell which Boat size a
  resource request gets.
- **Root question:** Where does a caller of the E2B and Boat adapters learn
  which size selections each adapter accepts and what the others return?
- **Options:**
  - **A.** Move the rule of each adapter from its crate README to its
    protocol doc, and leave a link in the README: E2B refuses every size
    selection with `UnsupportedSizeSelection` before provider access; Boat
    picks the first catalogue machine type that meets each requested amount
    and refuses an unmet request or an unknown name. Keep the one-line
    summary of the workspace `README.md`. Cost: two protocol docs gain a
    requirement each, and `docs/e2b-adapter.md` must be split first.
    Effort: Small.
  - **B.** State in `docs/sandbox-contract.md` that each adapter protocol doc
    must name the selections that it accepts, and apply A. Cost: a new
    requirement on every adapter doc. Effort: Small.
- **Left out:** A shared table of the size rules of all adapters repeats the
  facts of each protocol doc, and the `documentation` skill gives each fact
  one home. Fewer than three approaches are real, because the rule can live
  only in each protocol doc or also in a shared rule.
- **Wider fix:** B, because a shared rule makes each new adapter doc state
  its size selections.
- **Previous examples:** `docs/instabox-adapter.md` had the same gap. Its
  Size Selection section and a Remaining Gaps row now state which selections
  an InstaBox create accepts and what each other selection returns.
- **Related:**
  - `plans/follow-ups/docs-miss-decisions-in-force.md` owns the split of
    `docs/e2b-adapter.md`, which has 493 lines, past the 250-line target of
    the `documentation` skill. The first change that lands splits it.
  - `plans/follow-ups/boat-create-confirms-unseen-settings.md` changes the
    same Boat create list (`docs/boat-adapter.md:60-69`) and records that
    the doc has 250 lines, the target. A change that makes it longer splits
    it into linked pages in the same change.
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: it makes
    `docs/boat-adapter.md` longer than its 250-line target, and it edits
    `docs/e2b-adapter.md` too. The first change that lands splits each doc.
- **Recommendation:** B. It closes the gap in the two docs and in each later
  adapter doc.
- **Action:** ask the user, because B adds a requirement to the shared
  contract, and A states refusal rules as requirements.
