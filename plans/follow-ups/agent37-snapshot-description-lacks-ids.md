# Agent37 snapshot templates omit snapshot and operation IDs

- **Severity:** Low. **Effort:** Small. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The review of the resumable
  and snapshot lane, `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`,
  proposed this wider fix for its finding that a template read with another
  name counted as absence. The lane fixed that finding directly: such a read
  is now retryable `BackendUnavailable`.
- **Location:** `crates/sandbox-agent37/src/backend/snapshot_identity.rs:41-42`,
  `crates/sandbox-agent37/src/backend/snapshot_identity.rs:50-68`,
  `crates/sandbox-interface/src/backend.rs:88-99`,
  `docs/agent37-adapter.md:604-610`.
- **Reason:** The change alters a documented format and decision 12 of the
  Agent37 adapter plan, which the lane could not change.

- **Terms:**
  - **Snapshot template:** the Agent37 workspace template that holds one
    saved snapshot. Its provider reference is `<name>@1`.
  - **Correlation name:** an opaque name that the shared service derives from
    the operation ID of a snapshot create.
- **Background:**
  - Decision 12 of the Agent37 adapter plan, of 2 December 2026: the template
    name is a fixed prefix plus a digest of the deployment, the source
    instance, and the correlation name. The description holds the source and
    the correlation.
  - `docs/agent37-adapter.md:604-610` states the format: "The `description`
    is exactly `source=<instance ID> correlation=<correlation name>`". The
    digest uses the backend ID, because snapshot requests carry no deployment
    ID.
  - `snapshot_identity` builds that description (`snapshot_identity.rs:41-42`).
    `proves_snapshot_identity` parses it back and derives the name again before
    a deletion (`:50-68`).
  - `BackendCreateSnapshotRequest` also carries the consumer `snapshot_id` and
    the `operation_id` (`crates/sandbox-interface/src/backend.rs:88-99`).
    Recovery gets that whole request. Inventory and inspection get only the
    source and the correlation.
  - An Agent37 sandbox create stores the operation, sandbox, and correlation
    values in its metadata, so recovery checks the full identity of the
    request. A snapshot template proves only the source-and-correlation pair.
- **Problem:** A snapshot template does not record the snapshot ID and the
  operation ID of its capture. Recovery cannot check them, and a template
  read cannot show which consumer snapshot made the template.
- **Impact if no action:** Recovery adopts any template with the same source
  and correlation, also from another operation that reused the correlation
  name. Today that needs a service fault, because the service derives the
  correlation from the operation ID.
- **Root question:** How does a snapshot template prove the full identity of
  the capture that made it?
- **Options:**
  - **A.** Add the snapshot ID and the operation ID to the description, and
    let recovery check them against the original request. Effort: Small.
    - Inventory and inspection keep the check of the source and the
      correlation, because their requests carry no IDs.
    - Templates of the old format no longer prove their identity, so their
      deletion returns `SnapshotReconciliationRequired`. Before production, no
      such templates exist.
    - Update the doc format and decision 12.
  - **B.** Keep the description, and add the IDs to the name digest. Effort:
    Small. The name then changes for each operation, and a template still does
    not show its IDs.
  - **C.** Change nothing. Effort: Small.
- **Left out:** Template metadata: the Agent37 snapshot request takes only a
  `name` and a `description`, so no other field can hold the IDs.
- **Wider fix:** A. The template then holds every identity field that
  recovery receives.
- **Previous examples:** The Agent37 sandbox create already stores the
  operation, sandbox, and correlation values in its metadata.
- **Related:**
  - `plans/follow-ups/shared-create-identity-builder.md`: the same question
    for sandbox creates, which request values recovery can check. Neither
    item waits for the other.
  - `plans/follow-ups/agent37-live-suite-first-run.md`: its fact 9, that a
    template `description` comes back exactly, decides whether option A
    here can work.
- **Recommendation:** A. It makes the template self-describing with one
  small change, while no old templates exist.
- **Action:** ask the user, because A changes the documented description
  format and decision 12 of 2 December 2026, and no recorded user decision
  covers that change.
