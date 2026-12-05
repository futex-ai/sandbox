# E2B docs promise a pause that E2B ends

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 57
  and its finding check. The check added options D, E, and F, changed the
  recommendation from A to D, and found the other copies of the promise.
  It also found two problems outside the scope of that branch, which this
  item holds: the consumer guide line on the paused source, and the
  failed-checkpoint kill that the docs omit.
- **Location:**
  - Docs that promise a paused source: `docs/e2b-adapter.md:175-177`,
    `docs/sandbox-image-contract.md:46-50` (step 4 of Durable Image Phases),
    `crates/sandbox-e2b/README.md:111-113`, `:116-119`, and `:281-284`,
    `docs/e2b-terminals-images-and-screens.md:84-89`,
    `docs/juno-adoption.md:106` and `:112-115`, `README.md:97-101`,
    `crates/sandbox-interface/README.md:264-267`, and the doc comment of
    `recover_snapshot_create` in
    `crates/sandbox-interface/src/capability_snapshots.rs:34-36`.
  - Docs that omit the failed-checkpoint kill: the section Transport And
    Reconciliation of `docs/e2b-adapter.md` (from `:115`), and
    `docs/sandbox-image-contract.md:54-57`.
  - Code: `crates/sandbox-e2b/src/backend/snapshots.rs:88-114`
    (`complete_snapshot` and `reconnect_source`).
  - Tests:
    `crates/sandbox-e2b/src/backend/_tests_/snapshot_completion_tests.rs:19`
    (`snapshot_create_and_recovery_keep_source_paused_for_a_reference_in_before`)
    and `:85` (`snapshot_recovery_keeps_the_source_paused_without_one_candidate`).
- **Reason:** Each option changes an E2B adapter requirement and the text
  of the shared contract, and no recorded user decision covers that change.

- **Terms:**
  - **Checkpoint:** the E2B snapshot request
    `POST /sandboxes/{id}/snapshots`, which saves a source sandbox as a
    snapshot.
  - **Earlier inventory:** the snapshot inventory that the caller read
    before it dispatched the capture, the `before` field of the request.
  - **Old alias:** the correlation name itself, which earlier versions of
    the E2B adapter used as the snapshot name. The current adapter derives
    the name from the correlation name and the operation ID, so its
    recovery never finds a capture with the old alias.
  - **Reconnect after capture:** the `connect_sandbox` call that
    `reconnect_source` sends after a completed create or an adopted
    snapshot.
- **Background:**
  - A caller builds an image in durable phases. It creates a source,
    prepares it, dispatches one snapshot create, uses only snapshot-create
    recovery after an uncertain dispatch, and then destroys the source
    (`docs/sandbox-image-contract.md`, section Durable Image Phases).
  - Step 4 of that section says: "If snapshot capture pauses the source,
    both outcomes keep it paused; only exactly one completed candidate
    permits reconnecting it." The branch that found this problem did not
    change step 4.
  - The E2B adapter page says: "The source stays paused when recovery sees
    no such snapshot, more than one, or one that the earlier inventory
    lists. Only a completed create or exactly one adopted snapshot triggers
    reconnect" (`docs/e2b-adapter.md:175-177`). The same promise is in the
    other docs of **Location**. The shared interface README and the doc
    comment of `recover_snapshot_create` state it as a rule for any provider
    that pauses the source. The consumer guide says that a capture with the
    old alias "stays in progress, and its source stays paused"
    (`docs/juno-adoption.md:114-115`). The E2B README says the same "after
    an upgrade" (`crates/sandbox-e2b/README.md:116-119`). The consumer guide tells callers that
    zero or many candidates must not "reconnect the paused source"
    (`docs/juno-adoption.md:106`). That line is on `main`.
  - The adapter code only skips or sends the reconnect after capture
    (`complete_snapshot` and `reconnect_source` in `snapshots.rs:88-114`).
    For a persistent source, that connect only resets the idle timeout. For
    a one-shot source, it only reads the sandbox detail
    (`crates/sandbox-e2b/src/control/client.rs:139-158`).
  - The two tests of **Location** carry the paused source in their names.
    They only check that the adapter sends no connect. Nothing checks a
    provider pause.
  - E2B behaviour, from the E2B infrastructure code at commit
    `fd30365b77e8b30418863fd0062af0289ee0aa83`
    (<https://github.com/e2b-dev/infra/blob/fd30365b77e8b30418863fd0062af0289ee0aa83/packages/api/internal/orchestrator/snapshot_template.go#L47-L196>)
    and its `spec/openapi.yml`:
    - `CreateSnapshotTemplate` pauses the source for the checkpoint and
      then "immediately resumes it", also when the caller disconnects.
    - The `SandboxSnapshotRequest.memory` field says: "The source sandbox
      keeps running in both cases". So a capture with or without memory
      leaves the source running.
    - After a checkpoint that fails for a reason that cannot be retried,
      E2B kills the source (`RemoveSandbox` with `StateActionKill`).
  - The E2B snapshot documentation says that a checkpoint drops the active
    command and terminal streams of the source
    (<https://e2b.dev/docs/sandbox/snapshots>). Nobody in this repository
    checked that page. The corrected text must not promise that a capture
    keeps those streams.
  - So the source runs again after every capture outcome, completed or
    uncertain, before the adapter sends anything. A failed checkpoint can
    destroy it.
  - The docs do not say that a failed checkpoint can kill the source.
    `docs/sandbox-image-contract.md:56-57` says only that "Preparation and
    recovery failures never implicitly destroy the caller-owned source".
    The same gap is on `main`.
  - Boat, InstaBox, and Agent37 do not pause the source for capture
    (`README.md:100-101`).
- **Problem:** The docs promise that the E2B source stays paused while
  recovery has no proven candidate. E2B resumes the source itself after the
  checkpoint, also after a capture whose reply the adapter lost. The docs
  also omit that a failed checkpoint can kill the source, and two test names
  carry the false promise.
- **Screenshot:** The finding marked the source-stays-paused sentence in
  the rendered E2B adapter guarantees, under Transport And Reconciliation.
- **Impact if no action:** A caller can rely on a paused source while it
  waits for recovery, but work on that source has already resumed. A
  caller can also lose a source to a failed capture with no warning in the
  docs.
- **Root question:** Which source state after each E2B capture outcome can
  the docs and the reconnect after capture promise?
- **Options:**
  - **A.** State that proof gates the reconnect after capture. Document
    the automatic resume of the provider, and limit the shared pause rule
    to captures that leave the source paused. This changes the stated
    guarantee. It edits only the shared rule and the E2B adapter page.
    Effort: Small.
  - **B.** Read the source state after proof, and reconnect only when the
    provider left the source paused. Make the same doc correction as A.
    This adds a state read that would never see a paused source, because
    E2B always resumes it. Effort: Medium.
  - **C.** Use a provider operation that keeps the source paused until the
    caller releases it, and keep the current guarantee. E2B documents that
    the source keeps running, so C has no provider route on the current
    API. Effort: Large.
  - **D.** Correct every copy of the promise that **Location** lists, and
    rename the two tests. State what E2B documents: the source keeps running
    after a capture in every outcome, and a failed checkpoint can kill it.
    Describe the reconnect after capture as an idle-timeout refresh that
    happens only after proof. Correct the consumer guide line
    `docs/juno-adoption.md:106` in the same way. Cost: doc edits and test
    renames only. Effort: Small.
    - Also correct the rule in the shared interface README and in the doc
      comment of `recover_snapshot_create`, and the sentences that repeat
      the promise in two other items:
      `plans/follow-ups/image-source-accepts-calls-until-capture.md:67-71`
      and `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md:52-53`.
  - **E.** D, and remove the reconnect after capture from create and
    recovery. The docs then say that capture does not change the source
    state that the caller sees. Cost: a persistent source loses its timeout
    refresh after a long capture. Someone must first confirm that E2B keeps
    the source deadline across a checkpoint. Effort: Small.
  - **F.** Replace the conditional pause rule in step 4 with a rule that
    each adapter states, from provider evidence, the source state after a
    capture and after a failed capture. Recovery must never change the
    source state. Then check the Boat, InstaBox, and Agent37 pages against
    this rule. Cost: a shared contract change and a review of three adapter
    pages. Effort: Medium.
- **Left out:**
  - Make the adapter wait longer. It cannot hold a pause that the provider
    owns.
  - Pause the source again in recovery. Work on the source has already
    resumed, and E2B has no pause that the caller can release later.
  - A capture with `memory: false`. The spec says that the source keeps
    running with or without memory, so it does not change the source state.
- **Wider fix:** F. No adapter page can then claim a source state that it
  does not show from provider evidence, also when the capture behaviour of a
  provider changes.
- **Previous examples:** None found. The earlier E2B contract already
  described the pause as held by recovery.
- **Related:**
  - `plans/follow-ups/e2b-capture-pauses-one-shot-source.md`: the same
    code, `crates/sandbox-e2b/src/backend/snapshots.rs`, and the same
    provider cause, the pause and resume of an E2B checkpoint. If the user
    chooses to refuse capture of a one-shot source there, the corrected text
    here must say so. Its option C asks for a capture that leaves the source
    running with its connections open and its deadline unchanged. E2B
    documents only that the source keeps running. Neither item waits for
    the other.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: the
    same test, `snapshot_create_and_recovery_keep_source_paused_for_a_reference_in_before`,
    which that item cites. That item also says that the source "stays
    paused" (`:52-53`). D and E rename the test and correct the sentence
    there in the same change. Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: it
    says that "E2B capture pauses the source and keeps it paused for
    recovery" (`:67-71`), and it builds its E2B risk window on that
    sentence. D and E correct it there. Neither item waits for the other.
- **Recommendation:** D. It corrects every copy of the promise, also the
  copies that A leaves, and it removes the wording that suggests that the
  connect resumes the source. Choose E in addition if the user agrees that
  the timeout refresh is not needed. F best protects the codebase.
- **Action:** ask the user, because D changes E2B adapter requirements and
  the shared contract text, and no recorded user decision covers that
  change.
