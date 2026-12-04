# A late rotation can revoke a newer token

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, review round 1, finding 2, with
  the option D of its finding check.
- **Location:** `crates/sandbox-instabox/src/backend/ingress/publication.rs:38-67`
  (`publish`, with the lease check before dispatch at `:45-47`),
  `crates/sandbox-instabox/src/backend/ingress/mod.rs:60-69` (the call
  budget and the release after an error),
  `crates/sandbox-instabox/src/backend/ingress/lease.rs:45-99` (`resolve`
  and `release`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:158-165`
  (`release`, with its 2-second bound),
  `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py:202-246`
  (`evaluate_lease`, `claim`, and `apply`), `:19-24` (`LEASE_SECONDS` and the
  three actions), and `:144-160` (`valid_lease` and `valid_record`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:89-96`
  (`Action`), `crates/sandbox-instabox/src/backend/ingress/lease.rs:16`
  (`LEASE_DURATION`), `crates/sandbox-instabox/src/transport/settings.rs:9`
  and `:33` (the 60-second request bound), the two fakes of the token store,
  `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs`
  and `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`,
  `docs/instabox-runtime.md`, section Port Ingress, and the port-ingress
  bullets of `crates/sandbox-instabox/README.md`.
- **Reason:** The recommended option keeps later publications blocked beyond
  the 30-second lease that `docs/instabox-runtime.md` states, so it changes a
  requirement.

- **Terms:**
  - **Token record:** the root-owned file for one port under
    `/data/.sandbox-instabox/ports` in the sandbox. It keeps the `ibp_` token,
    the publication ID, and a lease.
  - **Lease:** the 30-second permission in the token record that lets one
    port-ingress call publish or rotate the port.
  - **Publication ID:** the InstaBox ID of one version of a published port.
    InstaBox gives a new one after an unpublish, an access change, or a token
    rotation.
  - **Rotation:** a publish with `"rotateToken":true`. It replaces the
    private-port token and closes the connections that used the old token.
  - **Hold:** in option D, a lease that stays in force for a bounded time
    after a rotation whose result is unknown.
- **Background:**
  - Port ingress returns an HTTPS upstream and a cookie credential with the
    `ibp_` token of one private port. InstaBox returns that token only in the
    `POST /v1/machines/{id}/ports` that creates or rotates it. The token
    record keeps it for later calls.
  - A call takes the lease before it publishes or rotates, and then lists the
    ports again. It starts no publish or rotation more than 30 seconds after
    it asks for the lease. It stores the new token and publication ID only
    while the record still names its lease.
  - The root helper measures each lease on the monotonic clock of the
    machine, with the boot ID of the machine. A lease that another call took
    before a restart of the machine lasts 30 more seconds after the first
    call that finds it. The helper treats a lease that ends more than 31
    seconds ahead as free (`port_tokens.py:213`).
  - The HTTP client lets one request run for up to 60 seconds. When a
    publish loses its reply, the adapter cannot know whether InstaBox applied
    it. Port ingress then returns retryable `BackendUnavailable`.
  - When a call fails while it can hold the lease, `port_ingress` releases
    the lease within a separate 2-second bound. It does this also after a
    publish that lost its reply. A cancelled call leaves its lease to expire.
  - InstaBox applies each publish and rotation without a condition. The
    request body has no field for an expected publication ID.
    `plans/follow-ups/instabox-port-publish-has-no-precondition.md` records
    this.
  - The `publishPort` text of the InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`), as read on
    4 December 2026, says: "Publishing a published port again keeps its URL
    and sets its name when given; `access` changes who can reach it and
    `rotateToken` (private ports) replaces the token, both closing the
    connections that used the old access, like an unpublish."
  - So a publish without `rotateToken` of a port that is already private
    keeps its token and changes nothing. Only a late rotation revokes a
    token. The adapter rotates a port that InstaBox lists as private, and a
    port whose publish returns no token.
- **Problem:** A rotation request can still wait at InstaBox when its lease
  ends, because a request can run for 60 seconds and the lease lasts 30
  seconds. After a lost reply, the error path also releases the lease at once.
  A later call can then take the lease, rotate, store, and return its token
  before InstaBox applies the earlier rotation.
- **Impact if no action:** The earlier rotation then revokes the token that
  the later call returned, and it closes the connections of that token. The
  caller has a credential that the endpoint refuses until it calls port
  ingress again.
- **Root question:** When can a later call safely publish or rotate a port
  after an earlier request for that port has an unknown outcome?
- **Options:**
  - **A.** Record a pending publish in the token record before dispatch.
    Keep later writes blocked until the result is confirmed or an operator
    resolves it. A lost reply can need manual recovery, and the helper has
    no action that clears such a block. Effort: Medium.
  - **B.** Use a durable publisher that owns each request also after the
    caller leaves, and queues the later writes. It still needs a recovery
    rule when the result of a request stays unknown. Effort: Large.
  - **C.** Have InstaBox apply a publish or rotation only when the port
    still has an expected publication ID, or has no publication. This needs
    a change to the InstaBox API. Effort: Large.
  - **D.** Hold the lease for a bounded time after a rotation whose result is
    unknown. Effort: Medium.
    - Before a rotation, the call extends its lease to cover the 60-second
      request bound and a margin for a late apply.
    - After a timeout, a lost or unclear reply, or a cancellation, the lease
      stays until the hold ends. A definitive reply releases the lease.
    - A later call waits until the hold ends, or until a listing shows a new
      publication ID.
    - A publish without `rotateToken` changes nothing on a private port, so
      it needs no hold.
    - The hold uses the lease rules of the root helper: the monotonic clock
      and the boot ID. It blocks the read of a stored token too. The check
      that treats a lease more than 31 seconds ahead as free must accept the
      hold.
    - The helper cannot extend a lease today. It has three actions,
      `claim`, `store`, and `release` (`port_tokens.py:20-24`, and `Action`
      in `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:89-96`).
      Each lease lasts the fixed `LEASE_SECONDS` of 30 (`port_tokens.py:19`).
      The adapter measures its own window with `LEASE_DURATION`
      (`crates/sandbox-instabox/src/backend/ingress/lease.rs:16`). So D adds
      an action or a field that extends the lease.
    - `valid_lease` and `valid_record` (`port_tokens.py:144-160`) accept only
      the fields `owner`, `boot`, and `expires` in a lease. They must accept
      the fields of the hold.
    - Both fakes of the token store change with the helper: the TLS fake
      (`crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs`)
      and the real-helper fixture
      (`crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`).
    - Cost: after a lost rotation reply, calls for that port can fail with
      retryable `BackendUnavailable` until the hold ends. The 30-second lease
      rule of `docs/instabox-runtime.md` and of the README changes.
    - Risk: a rotation that InstaBox applies after the hold ends can still
      revoke a token.
- **Left out:**
  - A shorter client timeout. InstaBox can still apply a request that it
    already received.
  - One port listing after the failure. It can finish before the earlier
    request takes effect.
  - Keep the lease after a failed rotation, with no extension. It fails the
    goal alone, and D includes it.
  - A documented limit for this rare case. It fails the goal.
- **Wider fix:** C. It stops an older request from replacing a newer
  publication, for independent callers too. It needs a change to the
  InstaBox API, so it is blocked.
  `plans/follow-ups/instabox-port-publish-has-no-precondition.md` holds it.
- **Previous examples:**
  - `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`: on
    Boat, an earlier deadline write that Boat applies after a later write
    shortens a reservation.
  - The review of port ingress on 4 December 2026 also found that a change
    of the wall clock of the machine could end a lease early. Its fix moved
    the lease to the monotonic clock with the boot ID, in `evaluate_lease` of
    `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py`.
- **Related:**
  - `plans/follow-ups/instabox-port-publish-has-no-precondition.md`: the
    blocked wider fix, option C here. This item does not wait for it.
  - `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`: the
    same class on Boat, a late provider write after a later write. The two
    adapters share no code for it. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: the same
    code, the error and release path of `port_ingress` at
    `crates/sandbox-instabox/src/backend/ingress/mod.rs:64-68`. A desktop
    refusal under its option E takes no lease, so the hold of option D here
    must not treat it as a rotation with an unknown result. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`:
    the same files. Option D here adds a cause of retryable
    `BackendUnavailable`: a call that waits for a hold until its budget ends.
    The results that that item states must include it. The finding check of
    this item found the `429` case of that item. Neither item waits for the
    other.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: a weaker
    link. That item lists the causes of `BackendUnavailable`, and option D
    here adds one: a call that waits for a hold until its budget ends.
    Neither item waits for the other.
- **Recommendation:** D. Every hold of D ends without an operator. A can
  block a port until an operator acts, and the helper has no action that
  clears such a block. C best protects the codebase, because InstaBox can
  then enforce the condition where it applies the write.
- **Action:** ask the user, because option D keeps later publications blocked
  beyond the 30-second lease that `docs/instabox-runtime.md` states, so it
  changes a requirement.
