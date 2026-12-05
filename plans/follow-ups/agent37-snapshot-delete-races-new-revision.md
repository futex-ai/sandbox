# Agent37 snapshot delete can remove a newer revision

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 1, the list of
  problems outside the scope: `crates/sandbox-agent37/src/backend/snapshots.rs:108`.
  The finding check of the Agent37 snapshot recovery finding linked it to
  option B there.
- **Location:** `crates/sandbox-agent37/src/backend/snapshots.rs:108-117`,
  `crates/sandbox-agent37/src/backend/snapshots.rs:23-35`,
  `crates/sandbox-agent37/src/snapshot_name.rs:20-42`,
  `crates/sandbox-agent37/src/transport/route.rs:113-116`,
  `crates/sandbox-agent37/src/backend/snapshot_identity.rs:51-68`,
  `crates/sandbox-agent37/src/backend/snapshot_identity.rs:103-114`,
  `crates/sandbox-agent37/src/control/client.rs:112-133`,
  `docs/agent37-adapter.md:612-655`.
- **Reason:** The Agent37 snapshot code is on `main` and outside the scope
  of the branch that found the race, and its best fix depends on the open
  choice of `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`.

- **Terms:**
  - **Snapshot template:** the Agent37 workspace template that holds one
    saved snapshot. Its provider reference is `<name>@1`.
  - **Revision:** one saved version of a template. A capture under a name
    that already exists publishes the next revision of that name.
- **Background:**
  - The template name is the configured prefix plus a digest of the backend
    ID, the source instance, and the correlation name
    (`crates/sandbox-agent37/src/snapshot_name.rs:20-42`). Inventory reads
    that one name (`snapshots.rs:23-35`). So two requests with
    the same source and correlation use the same name.
  - Agent37 has no idempotency key for a capture. Create reads the name
    first and sends no capture when a template already has that name
    (`snapshots.rs:46-51`). Two requests can still both read "absent" and
    both capture. A person or another client of the workspace can also
    capture under that name.
  - Deletion (`snapshots.rs:108-117`) reads the template, and
    `proves_snapshot_identity` (`snapshot_identity.rs:51-68`) requires that
    the description derives the same name and that revision 1 is the only
    revision (`:103-114`). Then the adapter sends
    `DELETE /v1/templates/{name}`
    (`crates/sandbox-agent37/src/control/client.rs:112-133`,
    `crates/sandbox-agent37/src/transport/route.rs:113-116`).
  - Agent37 has no delete for one revision. The delete removes every
    revision of the name.
  - `docs/agent37-adapter.md:652-655` states the race: "A revision
    published between the read and the delete can still race the delete,
    because Agent37 has no delete for one revision."
  - Recovery and inspection adopt only a template whose only revision is 1.
    So no adapter caller can adopt a later revision. A second request that
    published revision 2 gets `SnapshotReconciliationRequired`, and an
    operator must reconcile it.
- **Problem:** A revision that another request or a person publishes after
  the identity read of a deletion is deleted with revision 1. The proof of
  the read does not cover it.
- **Impact if no action:** An operator loses a revision that reconciliation
  needed, and Agent37 cannot restore it. After the delete, recovery of the
  second request finds no template and keeps reporting the capture as in
  progress.
- **Root question:** How does Agent37 snapshot deletion remove only the
  revision whose identity it proved?
- **Options:**
  - **A.** Change nothing. The doc already states the race, and no adapter
    caller can adopt a later revision. Effort: Small.
  - **B.** Derive the template name from the operation ID, as option B of
    `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`
    does. Two adapter requests then never share a name, so only a person
    who copies a name can publish a later revision. Effort: Medium. It
    changes the naming and the inventory paths, and it needs that item to
    choose B.
  - **C.** Ask Agent37 for a delete of one revision, or a conditional delete
    that fails when the revision list changed. Use it when it exists.
    Effort: Large. It needs provider support.
- **Left out:**
  - A second template read just before the delete. It narrows the window
    but cannot close it.
  - Never delete a snapshot template. It breaks the idempotent deletion of
    `docs/sandbox-image-contract.md` and leaves storage billed without end.
- **Wider fix:** C. Only a provider delete that names the revision closes
  the race for every writer, also a person.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`:
    the same code, `snapshots.rs`. Its option B is option B here. Its
    options A and E do not change this race. Answer that item first.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: options B and C edit
    `docs/agent37-adapter.md:612-655`, which the split moves. Do the split
    first, or in the same change.
  - `plans/follow-ups/shared-deletion-proof-rule.md`: a weaker link, the
    same delete function. A conditional delete of option C would change the
    delete answer that the shared rule of that item covers. Neither item
    waits for the other.
  - `plans/follow-ups/agent37-capture-hides-billing-refusal.md`: a weaker
    link, the same file, `crates/sandbox-agent37/src/backend/snapshots.rs`.
    The changes do not conflict. Neither item waits for the other.
- **Recommendation:** B. It removes the race between two adapter requests
  by construction and also proves the operation for recovery. Choose A when
  the user picks option E of the operation-proof item. C best protects the
  codebase once Agent37 offers it.
- **Action:** ask the user, because the best option depends on the open
  choice between options B and E of
  `plans/follow-ups/agent37-snapshot-recovery-lacks-operation-proof.md`.
