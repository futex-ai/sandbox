# InstaBox snapshot list can outgrow the reply limit

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 12.
- **Location:** `crates/sandbox-instabox/src/control/snapshots.rs:114-117`
  (`list`), `crates/sandbox-instabox/src/backend/snapshots.rs:142-153`
  (`snapshots_by_name`), `crates/sandbox-instabox/src/transport/settings.rs:7`,
  `:12-21`, and `:42` (`MAX_RESPONSE_BYTES`, the public
  `InstaboxHttpSettings`, and its check),
  `crates/sandbox-instabox/src/transport/http.rs:147` and `:192` (the one
  body bound of `send`, and `ResponseTooLarge`), and
  `crates/sandbox-instabox/src/backend/mapping.rs:32-38`.
- **Reason:** The supported snapshot count trades memory for workspace
  size, and no requirement names it.

- **Terms:**
  - **Snapshot inventory:** the snapshots with one correlation name that the
    caller reads before a capture, and that recovery reads after it.
  - **Correlation name:** the opaque name that the caller records before a
    capture. The adapter sends it as the InstaBox snapshot name.
  - **Reference caller:** `create_snapshot` in
    `crates/sandbox-interface/src/conformance_resources/snapshots.rs:14-71`,
    the shared caller that the conformance probes use.
- **Background:** InstaBox snapshots have no labels, and
  `GET /v1/snapshots` has no filter and no pages. It returns the snapshots
  of the workspace, oldest first. So snapshot inventory and recovery read
  the whole list and filter it by name. `GET /v1/snapshots/{id}` takes only
  an ID. The transport applies one body bound, `max_response_bytes`, to
  every route (`transport/http.rs:147`). That bound is at most 1 MiB
  (`transport/settings.rs:7`), and configuration cannot raise it (`:42`). A
  reply over the bound becomes `ResponseTooLarge`, which the backend maps to
  retryable `BackendUnavailable`. The InstaBox OpenAPI document of
  1 December 2026 (`https://instabox.sh/docs/api-reference/openapi.yaml`)
  lets an account have no snapshot limit (`maxSnapshots: 0`). The reference
  caller runs recovery after every capture result except `Refused`, also
  after `Created` (`conformance_resources/snapshots.rs:34-36`).
- **Problem:** A reply with 4,000 records that hold the required fields of
  the OpenAPI `Snapshot` schema used 1,526,905 bytes, about 382 bytes a row.
  So a workspace with about 2,700 snapshots of that size passes the bound,
  and fewer when names or descriptions are longer. Then every inventory and
  every recovery fails with `BackendUnavailable`, and each retry reads the
  same list.
- **Impact if no action:** A large workspace blocks the check before a
  capture and the recovery of a capture whose snapshot ID the caller does
  not know yet. Through the reference caller, every capture fails, also
  when its reply arrived.
- **Root question:** How many snapshots must inventory and recovery support
  when InstaBox returns the whole workspace list in one reply without pages,
  and what result does a caller get when a workspace has more?
- **Options:**
  - **A.** Give the snapshot list its own validated reply bound, with a
    default of 8 MiB, which holds about 22,000 rows of the measured size and
    more than the 10,000 rows of the machine inventory bound
    (`control/inventory.rs:17-18`). State the supported size in the crate
    README. Cost: a change of the public `InstaboxHttpSettings` or of
    `send`, so that one route gets another bound, and more memory for each
    call. Effort: Medium.
  - **B.** Read the list incrementally: keep only the rows with the
    correlation name, and bound each row and the request time. Cost: a
    streaming method in the public transport trait, and the read still stops
    at the 60-second request budget. A row whose name cannot be read must
    give retryable unavailability. Effort: Large.
  - **C.** Use a `name` filter or pages when InstaBox adds them. Cost: a
    provider change. Effort: Large.
  - **D.** Keep the code, and state the supported size in the crate README
    and in the Saved Snapshots section of `docs/instabox-adapter.md`: one
    reply of at most 1 MiB, about 2,700 snapshots of the measured size; the
    key belongs to a workspace whose snapshots the consumer deletes when it
    no longer needs them; and the result of a larger list. Cost: a larger
    workspace stays blocked, and the operator rule is a new deployment
    requirement. Effort: Small.
  - **E.** Map a list over the bound to the terminal results,
    `SnapshotReconciliationRequired` from inventory and
    `ReconciliationRequired` from recovery, in place of retryable
    `BackendUnavailable`, so that the caller stops retrying a list that only
    an operator can shrink. Cost: a single oversized reply also becomes
    terminal, and the caller resumes by hand after the operator deletes
    snapshots. Effort: Small.
- **Left out:** Stopping at the first match fails, because the new snapshot
  comes last in the list, and proof of absence needs every row. Stopping at
  the byte bound drops the newest rows, so the snapshot under recovery looks
  absent. A larger bound for every control reply is worse than A, because
  only the snapshot list has no pages. A replay of the capture POST to read
  its stored reply breaks the rule that recovery never sends a second create
  (`docs/sandbox-contract.md:189-190`). Webhook deliveries need a public
  HTTPS endpoint. Returning the ID of a pending capture does not help the
  check before a capture or a lost reply.
- **Wider fix:** C, because only a provider filter makes the reply size
  independent of the workspace size.
- **Previous examples:** E2B reads snapshots in source-scoped pages and
  checks every page (`crates/sandbox-e2b/src/control/pagination.rs:52`). The
  InstaBox machine inventory reads at most 100 pages of 100 machines
  (`crates/sandbox-instabox/src/control/inventory.rs:17-18`).
- **Related:**
  - `plans/follow-ups/instabox-snapshot-list-malformed-id.md` changes how
    the rows of the same list are checked; under B, the filter must keep its
    rules for a row with a bad ID or status.
  - `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`
    changes the recovery check that this list feeds; under A, it does not
    wait for this item. `docs/sandbox-image-contract.md` requires that check
    to prove that the operation created the snapshot. Boat and E2B now prove
    it with a provider snapshot name derived from the correlation name and
    the operation ID.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md` lists
    the causes of `BackendUnavailable`. A list over the bound is such a
    cause, one that no retry clears, and E changes that result.
  - `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md` changes the
    same file, `control/snapshots.rs`, for the other side of the
    `maxSnapshots` limit.
  - `docs/instabox-adapter.md` has 310 lines, past the 250-line target of
    the `documentation` skill, so the first change that edits its body
    splits it into linked pages. D changes that doc, and its effort grade
    leaves the split out. These items also change that doc:
    `plans/follow-ups/instabox-size-selection-unspecified.md`,
    `plans/follow-ups/instabox-restore-failure-result.md`,
    `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
    `plans/follow-ups/instabox-refusals-ignore-reason.md`,
    `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
    `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`, and
    `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`.
- **Recommendation:** A, with the supported-size sentence of D in the crate
  README, and a request to InstaBox for a `name` filter (C). A and B
  download the same bytes; B saves only memory past the bound of A and adds
  a public streaming method.
- **Action:** ask the user, because the supported snapshot count trades
  memory for workspace size, and no requirement names it.
