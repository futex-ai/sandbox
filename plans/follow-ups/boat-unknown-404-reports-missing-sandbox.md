# A 404 without a resource reports a sandbox

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #19. It
  holds the wider fix D of review finding 4. It also holds the problem
  outside the scope that the finding check of finding 4 found at
  `crates/sandbox-boat/src/backend/capacity.rs:12`.
- **Location:** `crates/sandbox-boat/src/backend/mapping.rs:35-58`,
  `crates/sandbox-boat/src/backend/capacity.rs:11-37`,
  `crates/sandbox-boat/src/backend/configured.rs:31-35`,
  `crates/sandbox-boat/src/control/client.rs:114-132`,
  `crates/sandbox-boat/src/control/acknowledgment.rs:27-41`.
- **Reason:** The review fixed the stop-record case directly, and this wider
  fix changes 20 calls in 10 files for a rare provider reply.

- **Terms:**
  - **`control_result`:** the helper at
    `crates/sandbox-boat/src/backend/mapping.rs:35-58`. It maps a Boat
    control result to the shared `sandbox_interface::Error`.
  - **`ResourceKind`:** the shared enum that `Error::NotFound` carries:
    `Sandbox`, `Snapshot`, `Terminal`, `Action`, or `File`. It is at
    `crates/sandbox-interface/src/error_kinds.rs:8-19`.
  - **Stop record:** Boat's status for one stop request. The adapter reads it
    with `GET /sandboxes/{id}/stops/{stopId}`.
- **Background:**
  - The Boat control client maps each HTTP 404 of a read to
    `BoatAdapterError::NotFound`, through `read_status` at
    `control/acknowledgment.rs:27-34`. The error does not say which route
    answered.
  - Mutations map a 404 to `NotFound` too, through `mutation_status` at
    `control/acknowledgment.rs:36-41`. Its callers are these:
    - Resume and `PATCH` at `control/lifecycle.rs:49` and `:88`.
    - Stop at `control/stop.rs:91`, and port hosting at `control/host.rs:91`.
    - The snapshot save at `control/snapshots.rs:94`.
  - `control_result` takes `resource: Option<ResourceKind>`. It maps
    `NotFound` to `Error::NotFound`, and it uses `Sandbox` when the caller
    passes `None`, at `mapping.rs:42-44`. The same default is on
    `origin/main`.
  - The helper has 20 calls under `crates/sandbox-boat/src/backend/`:
    - `snapshots.rs` lines 25, 49, 69, 93, and 180.
    - `configured.rs` line 31, and `capacity.rs` lines 12 and 24.
    - `ingress.rs` line 79, `resumable_stop.rs` lines 50 and 84, and
      `resumable.rs` line 70.
    - `access_gate.rs` lines 76 and 180, and `lifecycle.rs` lines 47 and 88.
    - `capabilities.rs` lines 32, 39, and 75.
    - `mapping.rs` line 25, inside `create_result`.
  - Three calls pass `None`: `capacity.rs:12-16`, `capacity.rs:24-28`, and
    `configured.rs:31-35`. The construction call makes no provider request.
    The second capacity call carries `UnknownMachineType`, which maps to an
    internal error.
  - `SandboxAccountCapacity::account_capacity` calls `capacity::offers`, at
    `capabilities.rs:84-87`. `offers` reads `GET /limits` through
    `control/client.rs:114-132`.
  - The review found the same default at the stop-record route. There, a 404
    means "no record yet", but pause reported a missing sandbox. The direct
    fix now handles that 404 before `control_result`, at
    `resumable_stop.rs:81-88`.
  - In pause, a 404 now gives `NotFound { resource: Sandbox }` only from a
    sandbox route: the sandbox read, or the stop request at
    `resumable_stop.rs:50-57`.
  - The adapter maps an outcome that it cannot confirm to
    `BackendUnavailable`, through `backend_unavailable` at
    `mapping.rs:60-65`.
- **Problem:** A call that passes no resource reports a missing sandbox for
  each 404. A 404 from the account `/limits` route makes `account_capacity`
  return `NotFound { resource: Sandbox }`, although the call involves no
  sandbox. A new call that leaves out its resource gets the same wrong
  meaning.
- **Impact if no action:** A caller can treat a capacity failure as a
  missing sandbox. A caller that drops its record on a missing-sandbox error
  can lose track of a sandbox that still exists, as the stop-record case
  showed.
- **Root question:** How does each Boat call report a missing resource only
  when a 404 proves that this resource is missing?
- **Options:**
  - **A.** Map a 404 from `/limits` to `BackendUnavailable` in
    `capacity.rs`, before it calls `control_result`. Keep the default for
    the other calls. Effort: Small.
  - **B.** Remove the default. Effort: Medium.
    - `control_result` takes a required value that states what a 404
      proves: a named `ResourceKind`, or nothing. "Nothing" maps a 404 to
      `BackendUnavailable`.
    - Update the 20 calls. The capacity and construction calls pass
      "nothing".
    - Decide the meaning of each other route again, for reads and for
      mutations. Boat's OpenAPI file, read on 2026-11-28, gives every 404 the
      same shared response, "Resource not found.", with no field that names
      the resource. Only one 404 has a documented code: a create from a wrong
      or revoked share code returns `404 snapshot_not_found`. It lists no 404
      for `GET /limits` or `GET /sandboxes`.
    - The 17 calls that pass a resource, with their routes:
      - The path names only the sandbox: `snapshots.rs:49`,
        `access_gate.rs:180`, and `capabilities.rs:32` (`GET /sandboxes/{id}`),
        `access_gate.rs:76` (`PATCH`), `capabilities.rs:39` (`DELETE`),
        `resumable_stop.rs:50` (`POST /stop`), `resumable.rs:70`
        (`POST /resume`), and `ingress.rs:79` (`POST /host`). They pass
        `Sandbox`, which fits the path.
      - The request names another resource than the call passes:
        `snapshots.rs:93`, the save `POST /saved-snapshots`, passes
        `Snapshot`, but its request names a source sandbox.
      - Boat documents no 404: `lifecycle.rs:47` and `lifecycle.rs:88`, the
        label lists `GET /sandboxes`. They pass `Sandbox`, so they would pass
        "nothing" under B. `snapshots.rs:25`, the saved-snapshot list
        `GET /saved-snapshots?namePrefix=` of inventory, passes `Snapshot`, so
        it would pass "nothing" under B too.
      - The call sees no 404: `snapshots.rs:69` maps a local
        `SnapshotCaptureDisabled`. `snapshots.rs:180` and
        `resumable_stop.rs:84` handle the 404 before the call. `mapping.rs:25`
        serves the create, which turns every reply that is not 202 into a
        typed refusal or `DeliveryAmbiguous`
        (`crates/sandbox-boat/src/control/sandboxes.rs:41-46`).
      - `capabilities.rs:75`, `DELETE /saved-snapshots/{name}`, passes
        `Snapshot`, which fits.
    - Add a fake-server test in which `GET /api/v1/limits` answers 404 and
      `account_capacity` returns `BackendUnavailable`. The fake server takes
      such a reply through `state.overrides`, as
      `crates/sandbox-boat/tests/boat_control/idle_create_tests.rs:58-80`
      does.
    - Limit: a caller can still state a wrong meaning.
  - **C.** The control client returns a not-found error that names its
    route, so that the backend never chooses the meaning. It changes the
    public `BoatAdapterError::NotFound` variant and the results of the
    public `BoatControlApi`, which are on `origin/main`. So it needs the
    user. Effort: Large.
- **Left out:**
  - A new shared error kind for a missing stop record or a missing account
    route. The caller holds no stop handle and no account handle, so it
    cannot act on such a kind. `BackendUnavailable` already covers an
    outcome that the adapter cannot confirm.
  - The same change in E2B. `crates/sandbox-e2b/src/backend/mapping.rs:21-23`
    has the same default. Its only call without a resource is construction,
    at `crates/sandbox-e2b/src/backend/configured.rs:25-38`, which makes no
    provider request. So no E2B result reaches the default today.
  - Change nothing. Capacity keeps reporting a missing sandbox.
- **Wider fix:** B. Each call must state what a 404 proves, so no call can
  inherit the `Sandbox` meaning by default. C prevents the class fully, but
  it changes a public API.
- **Previous examples:** The stop-record route of pause reported
  `NotFound { resource: Sandbox }` for a sandbox that existed. Commit
  `58a6a3a` of 2026-11-28 fixed it at the call site. Commit `037fbd7` of
  2026-11-17 tied each deletion confirmation to its exact sandbox target.
- **Related:**
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: the other half
    of the same rule. That item proposes that a proven sandbox absence
    returns `NotFound { resource: Sandbox }`, and this item keeps an answer
    that proves nothing from claiming it. Neither item waits for the other.
  - `plans/follow-ups/boat-create-identity-uses-current-config.md`: both
    change `crates/sandbox-boat/src/backend/lifecycle.rs`. The changes do not
    conflict.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: option
    B here maps a 404 that proves nothing to `BackendUnavailable`. The doc
    comment of that variant names only a control-plane outage. Option A of
    that item rewrites the comment to cover such uses. Its option C narrows
    the variant to outages, which conflicts with option B here.
  - `plans/follow-ups/e2b-terminal-read-reports-removed-transcript.md`: the
    same class, a 404 that names no resource and becomes a typed absence.
    That item covers the E2B process mapping, which has its own `Terminal`
    default. Neither item waits for the other.
  - `plans/follow-ups/boat-control-create-lifetime-from-labels.md`: the same
    public trait. Its option B adds a `BoatControlApi` method, and option C
    here changes the results of `BoatControlApi`. Both items also change
    `backend/lifecycle.rs`. If the user chooses both, change the trait once.
  - `plans/follow-ups/boat-open-label-hides-inherited-network-policy.md`: its
    option C adds a read of `GET /sandboxes/{id}/network` to create and
    recovery. Under option B here, that new call must state what its 404
    proves.
  - `plans/follow-ups/boat-create-confirms-unseen-settings.md`: the same file,
    `backend/lifecycle.rs`. Its option A adds a read to the create there, and
    option B here changes the `control_result` calls of that file. The
    changes do not conflict.
  - `plans/follow-ups/boat-clock-ahead-shortens-reservations.md`,
    `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`, and
    `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    files. Option B here changes the calls at `access_gate.rs:76`,
    `access_gate.rs:180`, and `resumable.rs:70`, which those items also
    change. The changes do not conflict.
  - `plans/follow-ups/snapshot-inventory-drops-earlier-names.md`: its option
    B adds a Boat read of the earlier snapshot name to inventory, in
    `backend/snapshots.rs`. Under option B here, that new read must state
    what its 404 proves: no snapshot under the earlier name.
  - `plans/follow-ups/boat-snapshot-list-skips-row-checks.md`: the same
    files. Its option D changes `acknowledgment::snapshot` in
    `control/acknowledgment.rs` and the decode of the snapshot replies,
    and option B here changes the other functions of that file and the
    inventory list call. The changes do not conflict.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    risk on InstaBox, a 404 read as a missing sandbox. Its option E gives
    `NotFound` for the sandbox for every confirmed exec refusal with a 404,
    whatever its error code, in every InstaBox runtime call. The exec path
    `/v1/machines/{id}/exec` names only the machine, as the Boat routes do
    that keep `Sandbox` under option B here. The adapters have separate
    mappings, so the fixes are separate. Neither item waits for the other.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: a weaker
    link, the same runtime transport function, `runtime_response`
    (`crates/sandbox-boat/src/transport/runtime.rs:66-71`), under option C
    here. Option C changes the public `BoatAdapterError::NotFound` variant,
    which that function returns for a 404. Options A and B there change the
    same function, and they read a runtime `NotFound` as a missing sandbox.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
  - `plans/follow-ups/shared-deletion-proof-rule.md`: its option A makes a
    provider not-found answer complete a deletion. A fix here that decides
    what a Boat delete 404 proves must keep that rule. Neither item waits
    for the other.
- **Recommendation:** B. It removes the default that caused the stop-record
  defect and the capacity defect, with no public API change. C protects the
  codebase best, but it needs the user.
- **Action:** fix after merge, apply B, because it changes 20 calls in 10
  files for a rare provider reply, and the stop-record case is already fixed.
