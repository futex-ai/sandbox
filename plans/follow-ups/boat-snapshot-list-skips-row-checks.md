# Boat snapshot list skips row identity checks

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 2
  finding 56.
- **Location:** `crates/sandbox-boat/src/control/snapshots.rs:19-48` (the
  list envelope and `list`), `crates/sandbox-boat/src/control/types.rs:213-223`
  (`BoatSavedSnapshot`), `crates/sandbox-boat/src/control/acknowledgment.rs:17-25`
  (`snapshot`), and `crates/sandbox-boat/src/backend/snapshots.rs:18-38`
  (`inventory`).
- **Reason:** The case needs a malformed provider reply, and exact-name
  recovery still works.

- **Terms:**
  - **Saved-snapshot list:** the Boat reply of
    `GET /saved-snapshots?namePrefix=<prefix>`, which inventory reads and then
    filters to the requested source.
  - **Identity check:** the test that a returned name is a valid Boat
    snapshot name and a returned source is a valid Boat sandbox ID.
  - **`BoatSavedSnapshot`:** the public reply type of one saved snapshot, with
    the fields `name`, `status`, and `sourceSandboxId`.
- **Background:**
  - `docs/sandbox-transport-safety.md:28` says: "An invalid inventory row is
    retryable provider unavailability."
  - The exact read and the save reply call `acknowledgment::snapshot`
    (`crates/sandbox-boat/src/control/snapshots.rs:64`, `:100-101`). It
    requires the expected name, a valid snapshot name, and a valid source
    sandbox ID (`crates/sandbox-boat/src/control/acknowledgment.rs:17-25`).
  - A valid snapshot name has 1 to 63 characters, starts with a letter or a
    digit, and holds only lowercase letters, digits, and `-`
    (`crates/sandbox-boat/src/transport/request.rs:183-189`). A valid sandbox
    ID is `bx_` and eight characters of a fixed alphabet (`:167-173`).
  - The list handler checks only the envelope, `ok` and the type
    `snapshot.saved.list`, and returns the rows unchecked
    (`crates/sandbox-boat/src/control/snapshots.rs:43-47`).
  - Inventory keeps only the rows of the requested source with a name of the
    correlation (`crates/sandbox-boat/src/backend/snapshots.rs:30-37`). This
    source filter is the fix of an earlier review finding: a valid row of
    another source is skipped, not refused.
  - A reply that does not decode gives `InvalidResponse`
    (`crates/sandbox-boat/src/control/payload.rs:121-126`), which the backend
    maps to retryable `BackendUnavailable`
    (`crates/sandbox-boat/src/backend/mapping.rs:49-55`). A save reply that
    does not decode gives `DeliveryAmbiguous` (`payload.rs:128-133`).
  - `BoatControlApi` is a public trait
    (`crates/sandbox-boat/src/control/api.rs:20`, with `list_snapshots` at
    `:61`). A caller can inject its own client through `with_clients` or
    `with_trusted_runtime` (`crates/sandbox-boat/src/backend/configured.rs:50`,
    `:65`). Such a client builds `BoatSavedSnapshot` values itself, so they
    skip every decode check.
  - E2B already checks each returned ID before it filters its snapshot list
    (`crates/sandbox-e2b/src/control/pagination.rs:82-85`).
  - The fake Boat server filters the list by `namePrefix` and sorts it by
    `createdAt` (`crates/sandbox-boat/tests/boat_control/support/snapshot_routes.rs:30-42`).
- **Problem:** The list accepts rows without an identity check. A row whose
  name starts with the requested prefix and ends in `/`, or a row with a
  malformed source ID, decodes, and then the inventory filter drops it. So
  inventory returns an empty list, or a partial list when valid rows come
  with it, instead of retryable `BackendUnavailable`.
- **Impact if no action:** The caller can record an empty or partial earlier
  inventory and dispatch a capture when the provider reply needs a retry.
- **Root question:** How does each Boat saved-snapshot reply, list rows
  included, refuse a row with an unusable identity?
- **Options:**
  - **A.** Check each name and source ID in the list handler. Add a
    fake-server case that expects `BackendUnavailable` for the malformed row.
    Cost: each later envelope must call the check again, which the list
    handler failed to do. Effort: Small.
  - **B.** Use one identity validator for the list, the exact read, and the
    save reply. Keep the exact-name comparison where the request gives a
    name. Cost: it keeps the mechanism that failed, because
    `acknowledgment::snapshot` was already a shared validator, and the new
    list handler did not call it. Effort: Small.
  - **C.** Decode snapshot replies into a private type that accepts only
    valid identities, and convert the checked rows to the public type.
    Cost: a second type and one conversion for each envelope. Effort:
    Medium.
  - **D.** Add `#[serde(try_from = ...)]` to `BoatSavedSnapshot` over a
    private wire row that checks `valid_snapshot_name` and
    `valid_sandbox_id`. Every envelope that the built-in client decodes
    then refuses a malformed row: the list, the read, the save reply, and
    later envelopes. `acknowledgment::snapshot` keeps only the exact-name
    comparison. Add a fake-server case with one malformed name and one
    malformed source ID, each `BackendUnavailable`, next to the inventory
    tests in `crates/sandbox-boat/tests/boat_control/snapshot_recovery_tests.rs`,
    with list rows that the fake route returns. No call site changes. Cost:
    an injected client still gets no check, and a malformed save reply
    fails at decode, which gives `DeliveryAmbiguous` as today. Effort:
    Small.
- **Left out:**
  - Filtering malformed rows out: it keeps the false empty result.
  - Checking only the rows with the prefix or the derived name form: a
    malformed row of another form still hides a provider fault.
  - Validated wrapper types for the name and the ID: they change each user
    of the public type for the result of D.
  - A fault table over every list route: it is a test for the class, and D
    removes the wrong case at decode.
  - A source comparison in the validator: the source filter of inventory
    must skip a valid row of another source, not refuse it.
  - A check in backend inventory, which would also cover an injected client:
    each later reader of the type must then call it again, the mechanism
    that failed here. An injected client is trusted code of the caller.
- **Wider fix:** D. Every envelope that the built-in client decodes gets the
  check at decode, so a later envelope cannot skip it.
- **Previous examples:** `plans/follow-ups/instabox-snapshot-list-malformed-id.md`
  records malformed InstaBox snapshot rows that give the wrong result.
- **Related:**
  - `plans/follow-ups/snapshot-inventory-drops-earlier-names.md`: the same
    Boat inventory code. One Boat inventory change carries both fixes. The
    read of the earlier name that its option B adds gets the check of D
    through the read reply.
  - `plans/follow-ups/instabox-snapshot-list-malformed-id.md`: the same cause
    in InstaBox. The two adapters share no code for it.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    files. Its option B changes `acknowledgment.rs` and the inventory list
    call at `crates/sandbox-boat/src/backend/snapshots.rs:25`, and D changes
    `acknowledgment::snapshot` in the same file. The changes do not
    conflict.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: the same
    test file, `snapshot_recovery_tests.rs`, which its options B and C
    change at `:60` and `:158`. The changes do not conflict.
- **Recommendation:** D. It has the effort of B, keeps the read and save
  results, and removes the wrong case at decode, so that a later envelope
  cannot skip the check.
- **Action:** fix after merge, apply D, because it needs a malformed provider
  reply, and exact-name recovery still works.
