# Port ingress error results have no requirement

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Docs or spec.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, the open implementation item A of
  the lane orchestrator of Milestone 12, with the `429` case that the
  finding check of review round 1 finding 2 found.
- **Location:** `docs/instabox-runtime.md`, section Port Ingress, the
  port-ingress bullets of `crates/sandbox-instabox/README.md`,
  `crates/sandbox-instabox/src/backend/ingress/mod.rs:24-70`
  (`port_ingress`) and `:105-118` (`control_result`),
  `crates/sandbox-instabox/src/backend/lifecycle.rs:136-151`
  (`read_machine`), `crates/sandbox-instabox/src/backend/access_gate.rs:45-60`
  (`check_runtime`), `crates/sandbox-instabox/src/control/client.rs:46-51`
  (`read`), `crates/sandbox-instabox/src/backend/ingress/listing.rs:9-38`
  (`checked`), `crates/sandbox-instabox/src/backend/ingress/publication.rs:38-67`
  (`publish`), `crates/sandbox-instabox/src/backend/ingress/lease.rs:130-136`
  (`helper_result`), `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:62-77`
  (`TokenStoreError`) and `:198-215` (the helper error mapping of `call`),
  `crates/sandbox-instabox/src/control/ports.rs:144-150` (the status map of
  `publish`), `crates/sandbox-instabox/src/control/acknowledgment.rs:7-14`
  (`read_status`), `crates/sandbox-instabox/src/backend/mapping.rs:19-46`
  (`control_result`), and
  `crates/sandbox-instabox/tests/instabox_control/ingress_validation_tests.rs`.
- **Reason:** Cal chose option B on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **`InvalidPort`:** the shared error for a port that the adapter cannot
    serve. Its message is "port must be between 1 and 65535"
    (`crates/sandbox-interface/src/error.rs:210-212`).
  - **`BackendUnavailable`:** the shared error for a temporary provider
    failure, which the docs call retryable
    (`crates/sandbox-interface/src/error.rs:290-295`).
  - **`Internal`:** the shared error for an unexpected implementation or
    provider failure.
  - **Token helper:** the root Python helper that keeps the port-token record
    in the sandbox,
    `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py`.
  - **Raw TCP publication:** a port that InstaBox publishes with
    `protocol: tcp`. It is always public, so it cannot carry a private token.
- **Background:**
  - Port ingress returns a call-local HTTPS upstream and a cookie credential
    for one private port of an InstaBox machine. A call reads the machine,
    lists the ports with `GET /v1/machines/{id}/ports`, runs the token helper
    through exec, and publishes or rotates with
    `POST /v1/machines/{id}/ports`.
  - The section Port Ingress of `docs/instabox-runtime.md` states these
    results:
    - `InvalidPort` for port 0, ports below 1024, 5901, and 6768, before any
      provider request
    - `BackendUnavailable` for a one-shot sandbox
    - retryable `BackendUnavailable` for a call that cannot get the record
      within its budget
  - The section Suspend And Resume of the same doc gives every runtime call a
    typed state error on a manually suspended machine.
  - Before any port request, the code gives these results. The crate README
    states three of them: `Internal` for a `root` or invalid login user, and
    `BackendUnavailable` for a lifetime that is not `IdleAutoPause` and for a
    backend without a runtime transport.
    - The machine read (`lifecycle.rs:136-151`) gives `Internal` for a
      machine ID that is not valid, and `NotFound` for the sandbox for a
      `404`. It gives `Internal` for a `400`, `401`, `402`, `403`, or `409`.
      It gives retryable `BackendUnavailable` for any other status, such as
      a `5xx`, for a lost reply, and for a reply that names another machine
      (`control/client.rs:46-51`, `control/acknowledgment.rs:7-14`).
    - The access check (`access_gate.rs:45-57`) gives `SandboxStateConflict`
      with the mapped state for a machine that is not ready and has no
      suspend that wakes on use. An idle-suspended machine whose operation
      log cannot be read gives `SandboxStateConflict { Paused }`.
    - The access check gives `Internal` for a `root` or invalid login user
      (`access_gate.rs:58-60`).
    - Port ingress (`ingress/mod.rs:29-63`) gives retryable
      `BackendUnavailable` for a lifetime that is not `IdleAutoPause`, an
      unknown lifetime included. It gives the same result for a backend
      without a runtime transport, for an upstream host that fails its check,
      and for the end of the 60-second call budget.
  - At the port routes and the token helper, the code gives these other
    results:
    - `InvalidPort` for a publish that InstaBox refuses with `400`, and for a
      port that the listing shows as a raw TCP publication.
    - `NotFound` for the sandbox for a `404` of the listing or the publish.
    - `Internal` for a `401` or a `403` of the listing or the publish, and
      for a listing that InstaBox refuses with `400`, `402`, or `409`.
    - Retryable `BackendUnavailable` for `enabled: false` in the listing, for
      a listing, a publish reply, or a stored token that fails a check, for a
      `429` of the publish, and for other provider failures, such as a `5xx`
      status, a lost reply, or a transport failure.
    - `Internal` for a token helper that runs and fails, or whose reply does
      not decode. A helper exec that does not complete gives retryable
      `BackendUnavailable`. `TokenStoreError` (`port_tokens.rs:62-77`) holds
      these failures, `call` sorts them (`port_tokens.rs:198-215`), and
      `helper_result` maps them (`lease.rs:130-136`).
  - The InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`), as read on
    4 December 2026, gives one meaning for a `429` of
    `POST /v1/machines/{id}/ports`: "The sandbox already has 16 published
    ports." It also says that InstaBox reserves the desktop port 5901, its
    Orca port 6768, and a configured Orca port. Of the reserved ports, the
    adapter refuses only 5901 and 6768 before the publish.
  - The adapter never unpublishes a port. It has no call for
    `DELETE /v1/machines/{id}/ports/{port}`. So a retry clears the 16-port
    limit only when something else unpublishes a port.
  - `docs/boat-runtime.md`, section Port Ingress, says: "A registration that
    Boat refuses with HTTP 400 fails with `InvalidPort`."
  - InstaBox process and file calls give `Internal` when the trusted boundary
    helper refuses work, as the bootstrap bullet of
    `crates/sandbox-instabox/README.md` says.
- **Problem:** No requirement says which shared error a caller gets for most
  InstaBox port-ingress failures. The 16-port `429` gives retryable
  `BackendUnavailable`, but no retry of the adapter can clear it.
- **Impact if no action:** A consumer cannot tell from the contract whether
  to retry or to show a port error. A consumer that retries the 16-port limit
  retries until its own bound ends. A later change can alter the results with
  no doc change.
- **Root question:** Which shared error does each InstaBox port-ingress
  failure give the caller?
- **Options:**
  - **A.** Document the results as built in the section Port Ingress of
    `docs/instabox-runtime.md`. Cost: the doc then promises a retryable
    result for the 16-port limit, which no retry of the adapter clears.
    Effort: Small.
  - **B.** As A, but the 16-port `429` gives `InvalidPort`. Map a `429` of
    the publish to the port refusal in `crates/sandbox-instabox/src/control/ports.rs`,
    and document the result. Add a `429` case beside
    `ingress_publish_400_is_invalid_port_and_releases_the_lease` in
    `crates/sandbox-instabox/tests/instabox_control/ingress_validation_tests.rs:180-190`.
    Cost: the message of `InvalidPort` names the port range, so it does not
    describe the limit. Effort: Small.
  - **C.** Every provider failure except `404` gives `BackendUnavailable`,
    and the doc says so. Cost: a port that InstaBox refuses, such as a
    configured Orca port that InstaBox reserves, then looks retryable. The
    16-port limit stays retryable. Effort: Small.
  - **D.** Keep the code, and leave the doc silent. It changes nothing.
    Cost: a consumer still cannot tell from the contract whether to retry,
    the 16-port `429` stays retryable, and a later change can alter the
    results with no doc change. Effort: Small.
- **Left out:**
  - Error types for InstaBox only. The shared interface has none, and each
    adapter returns the shared `sandbox_interface::Error`.
  - A new shared error variant for a provider port limit. It changes
    `crates/sandbox-interface`, every adapter, and each consumer that matches
    the error. `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`
    holds the wider question of new typed variants, as its option C.
  - An unpublish of an older port to free a place. The adapter does not know
    which ports a caller still uses, so it can close live connections.
- **Wider fix:** None. The `documentation` skill already puts the behaviour
  at a boundary in the protocol doc.
- **Previous examples:**
  - `docs/boat-runtime.md`, section Port Ingress: a registration that Boat
    refuses with HTTP 400 fails with `InvalidPort`.
  - `docs/instabox-runtime.md`, section Processes And Files: a full exec pool,
    `429 quota_exceeded`, gives retryable provider unavailability. That limit
    clears when other requests end.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: InstaBox
    gives `BackendUnavailable` for a snapshot list that is larger than its
    reply limit, and no retry clears that cause either.
- **Related:**
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: it lists
    the causes of `BackendUnavailable`. Options A and C here add port-ingress
    causes to that list. Option B removes one cause that no retry clears.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`: the
    same files. Its option D adds a cause of retryable `BackendUnavailable`:
    a call that waits for a lease hold until its budget ends. The finding
    check of that item found the `429` case here. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: its option
    E adds an ingress refusal whose error no requirement states. When the
    user chooses E there, the answer here must also give that result. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-port-publish-has-no-precondition.md`: the same
    function, `publish` in `crates/sandbox-instabox/src/control/ports.rs`. Its
    option A adds a provider refusal for a failed condition, which needs a
    result too. Neither item waits for the other.
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: the
    same access check. Port ingress uses the access path that may wake a
    machine. So options B and E there change the port-ingress result for an
    idle-suspended machine whose operation log cannot be read, from
    `SandboxStateConflict { Paused }` to retryable `BackendUnavailable`. The
    results that the answer here states must follow the answer there.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: a weaker
    link, the same lifetime check. Its option C changes the port-ingress
    result for a ready machine with an unknown lifetime from retryable
    `BackendUnavailable` to `SandboxStateConflict { Failed }`. The test
    `ingress_one_shot_and_unknown_machines_never_reach_port_or_exec_routes`
    (`ingress_validation_tests.rs:34`) then changes. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: a
    weaker link. The `429` case of option B here runs on the fake token
    store, and option C there converts it with the other ingress tests.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-ingress-publish-window-not-carried.md`: a
    weaker link, the same files. The end of the publish window gives
    retryable `BackendUnavailable`, so the answer here must state that result
    too. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md`: the
    same access check. Its option B reports `Paused` for a one-shot machine
    that InstaBox suspended for `idle`. Port ingress then gives retryable
    `BackendUnavailable` for such a machine instead of
    `SandboxStateConflict { Failed }`. The results that the answer here
    states must follow the answer there. Neither item waits for the other.
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    port-ingress results. Its option A adds a new cause of retryable
    `BackendUnavailable`: a publish whose store the image scrub removed. The
    results that the answer here states must include it. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    function, `PortTokens::call`
    (`crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:198-202`).
    Its option E maps a confirmed refusal of the token-helper exec with a
    404 to `NotFound` for the sandbox, where port ingress gives
    `BackendUnavailable` today. The results that the answer here states must
    follow E if E lands first. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: a weaker
    link, the port-ingress call budget, which its option B caps at the
    one-shot deletion deadline. Neither item waits for the other.
- **Recommendation:** B. A retry cannot clear the limit, and
  `docs/boat-runtime.md` gives `InvalidPort` for a port that Boat refuses.
- **Decision:** Cal decided on 5 December 2026 to apply option B, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply B, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
