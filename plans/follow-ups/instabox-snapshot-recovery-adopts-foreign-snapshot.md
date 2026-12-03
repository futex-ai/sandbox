# InstaBox snapshot recovery adopts a foreign snapshot

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 1.
- **Location:** `crates/sandbox-instabox/src/backend/snapshots.rs:84-106`
  (`recover_snapshot_create`), `:142-152` (`snapshots_by_name`), `:162-164`
  (`matches_identity`), `crates/sandbox-instabox/src/control/snapshots.rs:68-112`
  (`create` and `capture_rejection`), `docs/instabox-adapter.md:179-196`
  (Saved Snapshots).
- **Reason:** Each fix adds an identity rule that the InstaBox protocol doc
  does not state, so the user chooses it.

- **Terms:**
  - **Correlation name:** the opaque name that the caller records before a
    snapshot capture. The InstaBox adapter sends it as the InstaBox snapshot
    name.
  - **`before` inventory:** the matching snapshots that the caller reads and
    stores before it dispatches the capture.
  - **Recovery:** `recover_snapshot_create`, the read-only call that finds
    the snapshot of an uncertain capture.
  - **Delivery-ambiguous:** a create result that does not prove whether the
    provider made the resource, so the caller must run recovery.
- **Background:** A capture sends one `POST /v1/machines/{id}/snapshots`
  with `{"name": <correlation name>}` and an `Idempotency-Key` equal to the
  snapshot operation ID. InstaBox snapshot names are unique in a workspace,
  and the API check of 1 December 2026 showed that a duplicate name gets
  `409 operation_conflict` with `retryable: false`. The adapter gives a
  typed error only for a reply that proves that InstaBox made no snapshot:
  `400` to `404`, `409 machine_not_running`, and `429 quota_exceeded`, each
  with an error envelope. It treats every other reply, the duplicate-name
  `409 operation_conflict` included, and every transport failure as
  delivery-ambiguous (`control/snapshots.rs:89-112`). Recovery then reads the
  full `GET /v1/snapshots` list and adopts the one snapshot with the
  correlation name and the requested `sourceMachineId`. InstaBox snapshots
  have no labels. The shared request documents the correlation name as an
  "Opaque provider correlation name derived from the operation ID"
  (`crates/sandbox-interface/src/backend.rs:96`), but the adapter cannot
  check that derivation, and a person or another caller can choose the same
  name.
- **Problem:** A same-name snapshot from the same source that appears after
  the `before` read, for example from another request or a person, makes
  the capture fail with the duplicate-name `409`, and recovery then adopts
  it. Capture and recovery refuse a nonempty `before`
  (`backend/snapshots.rs:45-47, 90-92`), so only a snapshot that appears
  after that read is adopted. The test
  `duplicate_snapshot_name_is_ambiguous_without_another_post` in
  `crates/sandbox-instabox/tests/instabox_control/snapshot_capture_tests.rs`
  starts with that snapshot and checks the result, the request list, and
  the snapshot count, but it never calls recovery.
- **Impact if no action:** A caller can restore stale disks, or delete a
  snapshot that it did not create.
- **Root question:** How can recovery prove that this capture created the
  snapshot that it returns?
- **Options:**
  - **A.** Send `description: "sandbox-operation:<snapshot operation ID>"`
    in the create body. The InstaBox OpenAPI document of 1 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) gives
    `description` to `CreateSnapshotRequest` and `Snapshot`, and
    `/v1/snapshots/{id}` has only `GET` and `DELETE`, so no route changes it
    later. Recovery requires the exact marker. Inventory and inspection get
    no operation ID (`crates/sandbox-interface/src/backend.rs:78-100`), so
    they can only require that a marker is present. A row with an unusable
    ID stays retryable unavailability, and a valid row without the marker is
    an identity conflict. Cost: the fake server must accept the field, the
    body assertion in `snapshot_capture_tests.rs` changes, and a live run
    must show that InstaBox stores and returns `description`. Effort:
    Medium.
  - **B.** Use an InstaBox lookup that links a snapshot to its operation or
    idempotency key. InstaBox has no such route today, so it needs a
    provider change. Effort: Large.
  - **C.** Derive the InstaBox snapshot name from the operation ID, as the
    machine name `sandbox-<operation ID>` does, and keep the correlation
    name as a fixed part of it. Only this operation can then hold the name.
    Inventory and inspection get no operation ID, so they must match names
    by the correlation part. Cost: the 128-character name limit needs a hash
    or a new length limit, and the name rule in `docs/instabox-adapter.md`
    changes. Effort: Medium.
  - **D.** State in `docs/sandbox-image-contract.md` that snapshot recovery
    must prove that the operation created the candidate, by a marker that
    the provider stores or by a provider name derived from the operation,
    and that absence from the `before` inventory is not proof. Apply it to
    InstaBox through A or C. Cost: a shared requirement change, and Boat and
    E2B need their own work. Effort: Large.
- **Left out:**
  - A second inventory read before dispatch: a gap stays between the read
    and the dispatch.
  - Handling only a received duplicate reply: a lost reply still reaches
    recovery, and the reference caller, `create_snapshot` in
    `crates/sandbox-interface/src/conformance_resources/snapshots.rs:14-71`,
    recovers after every create result except `Refused`.
  - Comparing `createdAt` with the time in the UUIDv7 operation ID: the gap
    comes after the ID exists, and the clocks differ.
  - A second POST with the same key during recovery: recovery must never
    send a second create (`docs/sandbox-contract.md:186-196`).
- **Wider fix:** D, because only a shared rule covers each adapter.
- **Previous examples:** Boat and E2B recovery also adopted a snapshot
  because it was absent from the `before` inventory.
  `docs/sandbox-image-contract.md` now requires recovery to prove that the
  operation created the snapshot. Boat and E2B now prove it with a provider
  snapshot name derived from the correlation name and the operation ID,
  which is the approach of option C. Their recovery reads only the name of
  its own operation (`crates/sandbox-boat/src/backend/snapshots.rs:101-118`,
  `crates/sandbox-e2b/src/backend/snapshots.rs:59-85`).
- **Related:** `plans/follow-ups/instabox-snapshot-list-malformed-id.md`
  changes the same recovery check: a row with an unusable ID is retryable,
  and a valid row that fails identity is a conflict.
  `plans/follow-ups/instabox-large-snapshot-inventory.md` changes how
  recovery reads the list; the `description` marker of A has no length
  limit in the OpenAPI document, and under the recommended option of that
  item neither item waits for the other.
  `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md` adds a typed
  capture refusal to the shared contract; it must keep the duplicate-name
  `409 operation_conflict` delivery-ambiguous until this item is answered.
  `docs/instabox-adapter.md` has 310 lines, past the 250-line target of the
  `documentation` skill, so the first change that edits its body splits it
  into linked pages. A and C change its Saved Snapshots section, and their
  effort grades leave the split out. These items also change that doc:
  `plans/follow-ups/instabox-size-selection-unspecified.md`,
  `plans/follow-ups/instabox-restore-failure-result.md`,
  `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
  `plans/follow-ups/instabox-refusals-ignore-reason.md`,
  `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
  `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`, and
  `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** A. It copies the operation fence of the machine path
  to snapshots through a field that InstaBox documents. Use C if a live run
  shows that InstaBox drops `description`.
- **Action:** ask the user, because A adds a required operation marker that
  the InstaBox protocol doc does not state.
