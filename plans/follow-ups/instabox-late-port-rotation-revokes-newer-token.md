# A late rotation can revoke a newer token

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, review round 1, finding 2, with
  the option D of its finding check. Updated 2026-12-04 from the re-check of
  review round 2, which added option E. Updated 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 1, finding 3:
  the release bound is 5 seconds since a design call of that day.
- **Location:** `crates/sandbox-instabox/src/backend/ingress/publication.rs:38-67`
  (`publish`, with the lease check before dispatch at `:45-47`),
  `crates/sandbox-instabox/src/backend/ingress/mod.rs:60-69` (the call
  budget and the release after an error),
  `crates/sandbox-instabox/src/backend/ingress/lease.rs:52-99` (`resolve`
  and `release`), `crates/sandbox-instabox/src/control/ports.rs:121-151`
  (`publish`, which sends no `Idempotency-Key` at `:141`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:159-166`
  (`release`, with its 5-second bound),
  `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py:202-246`
  (`evaluate_lease`, `claim`, and `apply`), `:19-24` (`LEASE_SECONDS` and the
  three actions), and `:144-160` (`valid_lease` and `valid_record`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:90-97`
  (`Action`), `crates/sandbox-instabox/src/backend/ingress/lease.rs:16`
  (`LEASE_DURATION`), `crates/sandbox-instabox/src/transport/settings.rs:9`
  and `:33` (the 60-second request bound), the TLS fake of the token store,
  `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs`,
  and the real-helper fixture with a fixed clock,
  `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`, the
  fake publish route
  `crates/sandbox-instabox/tests/instabox_control/support/port_routes.rs:80`
  (which asserts that a publish sends no `Idempotency-Key`),
  `crates/sandbox-instabox/src/control/acknowledgment.rs:24-34`
  (`confirmed_mutation_rejection`), `docs/instabox-runtime.md`, section Port
  Ingress, and the port-ingress bullets of `crates/sandbox-instabox/README.md`.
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
    the lease within a separate 5-second bound. It does this also after a
    publish that lost its reply. A cancelled call leaves its lease to expire.
  - Today `publish` (`crates/sandbox-instabox/src/control/ports.rs:144-150`)
    reads `200` and `201` as a reply. It maps `400` to a port refusal, `401`
    and `403` to `Unauthorized`, and `404` to `NotFound`. It maps every other
    status, such as a `429` or a `5xx`, to `Unavailable`. Port ingress then
    gives the same retryable `BackendUnavailable` as for a lost reply.
  - The adapter's rule for a definitive refusal of a mutation is
    `confirmed_mutation_rejection`
    (`crates/sandbox-instabox/src/control/acknowledgment.rs:24-34`): a status
    from `400` to `404`, `409 machine_not_running`, or
    `429 quota_exceeded`. `publish` does not use that rule. So options D and
    E must say which publish replies count as definitive.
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
  - Options A to D assume that a later call cannot learn from InstaBox what
    happened to an earlier rotation. The adapter sends no `Idempotency-Key`
    with a publish. A design call of 4 December 2026 chose that, because a
    live check showed that a publish needs no key, and `publishPort` lists no
    key. That reason covers the sending of a key, not its use for recovery.
  - The section Idempotency of the same OpenAPI document says that mutating
    POST and DELETE requests take an `Idempotency-Key` header. It also says:
    "Same key with the same method, path and body hash returns the original
    response (status and body) without performing the request again."
    InstaBox keeps these records for 7 days. No evidence shows whether
    `publishPort` honours a key. Option E drops the assumption.
- **Problem:** A rotation request can still wait at InstaBox when its lease
  ends, because a request can run for 60 seconds and the lease lasts 30
  seconds. After a lost reply, the error path also releases the lease at once.
  A later call can then take the lease, rotate, store, and return its token
  before InstaBox applies the earlier rotation.
- **Impact if no action:** The earlier rotation then revokes the token that
  the later call returned, and it closes the connections of that token. The
  caller has a credential that the endpoint refuses until it calls port
  ingress again.
- **Root question:** How does a credential that ingress returned stay valid
  when InstaBox applies an earlier rotation of the same port late?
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
      hold. So must the restart branch (`port_tokens.py:209-212`), which gives
      another call's lease from before a restart only `LEASE_SECONDS`.
    - Each new write of the record needs its own two-actor case in the
      real-helper tests.
    - The helper cannot extend a lease today. It has three actions,
      `claim`, `store`, and `release` (`port_tokens.py:20-24`, and `Action`
      in `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:90-97`).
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
  - **E.** Use an `Idempotency-Key` to learn what happened to a rotation.
    Effort: Medium.
    - Under the lease, before a rotation, the helper writes a fresh key into
      the token record, and the rotation sends that key. A plain publish
      gets no key.
    - A later call that finds a key with no stored token sends the same
      request with the same key. InstaBox then returns the first reply, or it
      performs the request once.
    - The call stores the token and clears the key. A definitive refusal
      clears the key too. The 30-second lease stays.
    - First, a one-time live probe with an InstaBox API key in
      `INSTABOX_API_KEY`, which the live tests read, must show that
      `publishPort` replays a repeated key. A live test needs the
      `live-instabox` feature and `#[ignore]`, and it can cost money.
    - `valid_lease` and `valid_record` must accept the key field, or
      `read_record` drops it. The new write needs its own two-actor case.
    - Cost: a key field and a write in the helper, a replay path, both fakes
      of the token store, the fake publish route, which asserts that no
      `Idempotency-Key` is sent (`support/port_routes.rs:80`), the docs,
      redaction of the key, and a reversal of the design call that a publish
      sends no key.
    - Risk: InstaBox does not document the replay for this route, and the
      result of a repeat while the first request still runs is unknown.
- **Left out:**
  - A shorter client timeout. InstaBox can still apply a request that it
    already received.
  - One port listing after the failure. It can finish before the earlier
    request takes effect.
  - Keep the lease after a failed rotation, with no extension. It fails the
    goal alone, and D includes it.
  - A documented limit for this rare case. It fails the goal.
  - Rotate at once, then wait until the earlier rotation can no longer land,
    and list the ports again before the call returns. D is better on every
    point.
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
  - `plans/follow-ups/instabox-ingress-publish-window-not-carried.md`: work
    that waits for the answer here. Its option C carries the publish window
    in the claim result, and that window type must also carry the extended
    window of option D here. Choose the two changes together.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    same fakes. Options D and E here change the token helper and both fakes
    of the token store, and option C there makes the change in the TLS fake
    smaller. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-token-store-name-defined-twice.md`: the
    same helper, its TLS fake, and its real-helper fixture. Options D and E
    here change `port_tokens.py` and both test fixtures. Option D there,
    which includes its option A, passes the store name to every entry of
    `port_tokens.py`, adds a remove entry, and changes both fixtures.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    lease. Option D here holds a lease past 30 seconds, but the scrub wait of
    option A there assumes a lease of at most 30 seconds. Whichever change
    lands second makes the scrub wait cover the hold, within the scrub
    budget. Neither item waits for the other.
- **Recommendation:** D. When the one-time live probe shows that InstaBox
  replays a repeated `Idempotency-Key` on `publishPort`, E replaces D,
  because E keeps the 30-second lease and needs no hold. Every hold of D
  ends without an operator. A can block a port until an operator acts, and
  the helper has no action that clears such a block. No evidence shows yet
  that InstaBox supports E, so the probe is part of the question. C best
  protects the codebase, because InstaBox can then enforce the condition
  where it applies the write.
- **Decision:** Cal decided on 5 December 2026 to apply option D, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because option D keeps later publications blocked
  beyond the 30-second lease that `docs/instabox-runtime.md` states, so it
  changes a requirement.
