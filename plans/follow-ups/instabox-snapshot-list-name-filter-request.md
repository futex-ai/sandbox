# Ask InstaBox for a snapshot list name filter

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Post-merge task.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, when that change deleted its
  plan. The plan recorded the request as part of the user's decision of
  3 December 2026 on the snapshot list size, and nobody sent the request.
- **Location:** `crates/sandbox-instabox/src/control/snapshots.rs:158-161`
  (`list`), `crates/sandbox-instabox/src/control/api.rs:47`
  (`InstaboxControlApi::list_snapshots`, which takes no name),
  `crates/sandbox-instabox/src/control/client.rs:113` (its implementation),
  `crates/sandbox-instabox/src/transport/request.rs:62` and `:162`
  (`InstaboxRoute::Snapshots` and its path, with no query),
  `crates/sandbox-instabox/src/transport/http.rs:161-167` (the reply limit of
  that route), `crates/sandbox-instabox/src/transport/settings.rs:8` and `:25`
  (`MAX_SNAPSHOT_LIST_RESPONSE_BYTES` and `max_snapshot_list_response_bytes`),
  `crates/sandbox-instabox/src/backend/snapshots.rs:143-153`
  (`snapshots_by_name`), `docs/instabox-adapter.md:193-200` (section Saved
  Snapshots), and `crates/sandbox-instabox/README.md:337-343`.
- **Reason:** Only the user holds a contact at InstaBox, and the adapter
  works without the filter up to its reply limit.

- **Terms:**
  - **Snapshot inventory:** the snapshots of one source sandbox with one
    correlation name. A caller reads it before a capture.
  - **Snapshot recovery:** the read after a capture that finds the snapshot
    of that capture. The shared caller in
    `crates/sandbox-interface/src/conformance_resources/snapshots.rs:21-37`
    runs it after every capture result except `Refused`, `Created`
    included.
  - **Correlation name:** the opaque name that the caller records before a
    capture. The InstaBox adapter sends it as the InstaBox snapshot `name`.
- **Background:**
  - InstaBox snapshots have no labels. `GET /v1/snapshots` has no query
    parameter, no filter, and no pages. It returns every snapshot of the
    workspace in one reply, oldest first. `GET /v1/snapshots/{id}` takes
    only an ID. The snapshot `name` is unique in the workspace: a capture
    with a used name gets `409 operation_conflict`
    (`docs/instabox-adapter.md:206-207`). The InstaBox OpenAPI document of
    1 December 2026 (`https://instabox.sh/docs/api-reference/openapi.yaml`)
    lets an account have no snapshot limit (`maxSnapshots: 0`). The InstaBox
    snapshot docs are at `https://instabox.sh/docs/machines/snapshots.md`.
  - So inventory and recovery read the whole list. `snapshots_by_name`
    keeps the rows whose `name` equals the correlation name and drops the
    other rows without an error. Inventory then requires the source, a valid
    snapshot ID, and a well-formed operation marker in `description` on each
    kept row. Recovery requires the source, a valid ID, and the exact marker
    of its own operation. A row that fails these checks gives a reconciliation
    result.
  - On 3 December 2026 the user chose this rule for the list size: the list
    route gets its own validated reply limit, 8 MiB by default, every other
    control reply keeps the 1 MiB limit, and the crate README states the
    supported size. The same decision said to ask InstaBox for a `name`
    filter. The limit is built. The request is not sent.
  - A reply of 4,000 rows with only the required fields of the InstaBox
    `Snapshot` schema used 1,526,905 bytes, about 382 bytes a row. So the
    8 MiB default holds about 22,000 such rows. Longer names, descriptions,
    and optional fields lower that count. A larger list gives retryable
    `BackendUnavailable`, and no retry clears it while the list stays that
    large.
  - `docs/instabox-adapter.md`, section Saved Snapshots, says: "A streaming
    read downloads the same bytes, and only a provider `name` filter makes
    the reply size independent of the workspace."
- **Task:**
  - Send InstaBox the request: a `name` query parameter on
    `GET /v1/snapshots`, for example `GET /v1/snapshots?name=<name>`, that
    returns only the snapshots with that exact name. Pages with a stable
    order would also bound each reply, but only a filter makes the reply
    independent of the workspace size. Record the date and the channel of
    the request in this item.
  - When InstaBox ships the filter:
    - Give `InstaboxRoute::Snapshots` the name as a query, as the machine
      list route builds its query (`transport/request.rs:178-203`). Make
      `InstaboxControlApi::list_snapshots` take the name, and update its
      `unimock` mock. Both types are public, so this is a breaking change of
      the crate API. `AGENTS.md` allows it, because the project is not in
      production.
    - Keep the local name filter of `snapshots_by_name` and every identity
      check above. A provider that ignores the parameter then still gives the
      right rows.
    - Keep the separate 8 MiB limit, for the same reason. A change that
      removes it replaces the user's decision of 3 December 2026, so ask the
      user first.
    - Update the tests: `tests/instabox_control/snapshot_list_limit_tests.rs`,
      `tests/instabox_control/transport_tests.rs:145-148`, the route check in
      `routes_tests.rs:53`, and `tests/live_instabox/transport.rs:111`. The
      fake server matches scripted replies by the exact request path
      (`tests/instabox_control/support/routes.rs:16-18`), so update
      `SNAPSHOT_LIST_PATH` (`tests/instabox_control/support/snapshots.rs:12`)
      and the route at `support/routes.rs:40`. Add a test that the request
      carries the filter, and a test that a reply with rows of other names
      still gives only the rows with the name.
    - Update the Saved Snapshots section of `docs/instabox-adapter.md` and
      the crate README in the same change.
  - When InstaBox ships pages only, record that answer in this item, and ask
    the user whether a paged read replaces the single reply.
  - When InstaBox declines, or accepts with no date, record the answer and
    its date in the Saved Snapshots section of `docs/instabox-adapter.md`.
    Delete this item when it declines. Keep it open when it accepted.
- **Impact if no action:** A workspace with more snapshots than the reply
  limit holds blocks every snapshot inventory and every snapshot recovery
  with retryable `BackendUnavailable`. Through the shared caller, every
  capture then fails, also when the create reply arrived. Each read also
  downloads the whole workspace list.
- **Needs:** The user's contact at InstaBox. The repository has no InstaBox
  channel. The decision to ask is made, so the user only sends the request
  or approves its words.
- **Done when:** InstaBox has answered, and the answer is applied: the
  adapter uses the filter, with its tests and the doc and README update, or
  the doc records the refusal, or the user has chosen what to do with pages.
- **Related:**
  - `plans/follow-ups/instabox-snapshot-list-malformed-id.md`: its
    **Left out** names this filter. Its option D also changes
    `snapshots_by_name` and makes `InstaboxControlApi::list_snapshots` take
    the name. Whichever change lands second keeps the other. Neither item
    waits for the other.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: it lists
    the snapshot list over its limit as a cause of `BackendUnavailable` that
    no retry clears. The filter removes that cause. Neither item waits for
    the other.
  - `plans/follow-ups/live-snapshot-cleanup-copies-marker-check.md`: its
    options B and C use `snapshots_by_name` and the snapshot recovery, the
    same functions. The changes do not conflict.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: a weaker
    link. Its option B changes the recovered result of the same recovery
    function. The changes do not conflict.
  - Other requests to InstaBox. Send them together when their items reach
    that step. Neither item waits for another.
    - `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`, its
      option B: an exec flag that records no activity. That item still waits
      for the user's choice.
    - `plans/follow-ups/instabox-port-publish-has-no-precondition.md`, its
      option A: a conditional port publish.
    - `plans/follow-ups/instabox-inherited-size-refusal-misclassified.md`,
      its wider fix C: separate refusal reasons.
    - `plans/follow-ups/instabox-failed-resume-unchecked-live.md`: the
      request at the end of its **Task**.
