# Image contract omits source state after capture

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 57
  and its finding check. On 5 December 2026 the user chose option D of
  that finding: correct every copy of the promise that the E2B source stays
  paused during snapshot recovery. That branch made the correction. This
  item keeps the wider fix of the finding and one problem that the finding
  check found outside the scope of that branch: the shared contract does
  not say that a failed capture can destroy the source.
- **Location:**
  - `docs/sandbox-image-contract.md:50-56` (step 4 of section Durable Image
    Phases) and `:60-63` (the paragraph after the steps).
  - The adapter pages that state the source state after a capture:
    `docs/e2b-adapter.md:175-186` (section Transport And Reconciliation),
    `docs/boat-adapter.md:163-207` (section Saved Snapshots),
    `docs/instabox-adapter.md:210-214` (section Saved Snapshots), and
    `docs/agent37-adapter.md:597-603` (section Saved Snapshots).
- **Reason:** The fix adds a requirement to the shared image contract and to
  each adapter page, and no recorded user decision adds it.

- **Terms:**
  - **Capture:** the snapshot create of one source sandbox, which the
    caller dispatches once in step 3 of the durable image phases.
  - **Failed capture:** a capture that ends with a provider failure, not
    with a snapshot or a typed capture refusal.
  - **Connect after capture:** the one connect for the source that an
    adapter may send after it proves a completed snapshot. On E2B it
    refreshes the idle timeout of a persistent source and only reads the
    detail of a one-shot source.
- **Background:**
  - A caller builds an image in durable phases: it creates a source,
    prepares it, dispatches one snapshot create, uses only snapshot-create
    recovery after an uncertain dispatch, and then destroys the source
    (`docs/sandbox-image-contract.md`, section Durable Image Phases).
  - Step 4 of that section (`docs/sandbox-image-contract.md:50-56`) says
    that recovery sends no connect for the source until it proves one
    completed snapshot, and that a provider can resume the source when its
    capture ends.
  - The E2B infrastructure code at commit
    `fd30365b77e8b30418863fd0062af0289ee0aa83` pauses the source for the
    checkpoint, then "immediately resumes it", also when the caller
    disconnects, and kills the source (`RemoveSandbox` with
    `StateActionKill`) after a checkpoint that fails for a reason that
    cannot be retried
    (<https://github.com/e2b-dev/infra/blob/fd30365b77e8b30418863fd0062af0289ee0aa83/packages/api/internal/orchestrator/snapshot_template.go#L47-L196>).
  - The `SandboxSnapshotRequest.memory` field of `spec/openapi.yml` at the
    same commit says: "The source sandbox keeps running in both cases".
  - Today `docs/e2b-adapter.md:175-186` and `README.md:97-103` state both
    E2B facts, `docs/instabox-adapter.md:210-211` and
    `docs/agent37-adapter.md:599-600` say only that capture does not pause
    the source, and `docs/boat-adapter.md`, section Saved Snapshots, says
    nothing about the source state after a capture.
- **Problem:** The shared contract states no rule for the source state
  after a capture or after a failed capture: its paragraph after the steps
  says only that "Preparation and recovery failures never implicitly
  destroy the caller-owned source" (`docs/sandbox-image-contract.md:62-63`).
  A failed E2B capture can destroy the source, and the shared contract does
  not warn the caller. The same gap is on `main`.
- **Impact if no action:** A caller that reads only the shared contract can
  lose a source to a failed capture with no warning. An adapter page can
  claim a source state that its provider does not keep, as the E2B page did,
  and no rule makes the page show provider evidence.
- **Root question:** Which source state after a capture and after a failed
  capture must the shared contract require each adapter page to state?
- **Options:**
  - **A.** Add one sentence to the paragraph after the steps: a failed
    capture can destroy the source on some providers, and the adapter page
    says when. Change no adapter page. Cost: a small shared contract change.
    Effort: Small.
  - **B.** Replace the paused-source sentence of step 4 with a rule that
    each adapter page states, from provider evidence, the source state
    after a capture and after a failed capture. Recovery must never change
    the source state. Then check the Boat, InstaBox, and Agent37 pages
    against the rule, and add the missing statements, for example the
    failed-capture state on each page and the capture state on the Boat
    page. Take each fact from the provider documentation that the page
    already cites, or from a provider test: for Boat,
    <https://docs.boat.dev/api/reference/snapshots/save-saved-snapshot.md>;
    for InstaBox, <https://instabox.sh/docs/machines/snapshots.md>; for
    Agent37, <https://www.agent37.com/docs/agents-api/instances/snapshot.md>.
    When the provider documents no failed-capture state, the page says so.
    Cost: a shared contract change and a review of three adapter pages
    against provider documentation. Effort: Medium.
- **Left out:**
  - A shared rule that the source stays paused, or stays running. Providers
    differ: E2B pauses the source for its checkpoint and can kill it after
    a failed checkpoint, and InstaBox and Agent37 do not pause it.
  - An adapter that recreates a killed source. The source is caller-owned,
    and the contract forbids hidden allocation.
- **Wider fix:** B. No adapter page can then claim a source state that it
  does not show from provider evidence, also when the capture behaviour of
  a provider changes.
- **Previous examples:** Commit `c96c308` added to `docs/e2b-adapter.md`
  the promise that the source stays paused while recovery has no proven
  candidate. E2B resumes the source after its checkpoint, so the promise was
  false. The branch `calummoore/instabox-sandbox-provider-egfl` corrected it
  on 5 December 2026.
- **Related:**
  - `plans/follow-ups/e2b-capture-pauses-one-shot-source.md`: the same
    provider cause, the pause and resume of an E2B checkpoint. If that item
    refuses capture of a one-shot source, the E2B statement of B must say
    so. Neither item waits for the other.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: the same text. Its
    entry "The backend reconnects the snapshot source itself" adds a
    decision to step 4 of Durable Image Phases, which this item's option B
    rewrites. Its text says "reconnects"; step 4 now says that the adapter
    sends one connect after proof, which does not resume the source. Make
    one edit of step 4 for both. Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: the
    same phase of image construction. Its options change which calls reach
    the source before capture, and this item states the source state after
    capture. Neither item waits for the other.
- **Recommendation:** B. It makes each adapter show the source state from
  provider evidence, which A does not.
- **Action:** ask the user, because each option adds a requirement to the
  shared image contract.
