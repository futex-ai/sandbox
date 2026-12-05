# InstaBox port publish has no precondition

- **Severity:** High. **Likelihood:** Rare. **Effort:** Large. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, review round 1, finding 7. The
  working agent raised it from the blocked wider fix of findings 2 and 3:
  option C of finding 2 and option E of the check of finding 3. Updated
  2026-12-04 from the re-check of finding 2 in review round 2.
- **Location:** `crates/sandbox-instabox/src/control/ports.rs:85-92`
  (`PublishBody`) and `:121-151` (`publish`),
  `crates/sandbox-instabox/src/backend/ingress/publication.rs:17-67`
  (`publish_or_rotate` and `publish`), the fake publish route
  `crates/sandbox-instabox/tests/instabox_control/support/port_routes.rs:71-113`,
  the publish body in the port-ingress bullet of
  `crates/sandbox-instabox/README.md:231-232`, and the `PublishPortRequest`
  schema of the InstaBox OpenAPI document
  (`https://instabox.sh/docs/api-reference/openapi.yaml`).
- **Reason:** Cal chose option A on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Publication ID:** the InstaBox ID of one version of a published port.
    InstaBox gives a new one after an unpublish, an access change, or a token
    rotation.
  - **Rotation:** a publish with `"rotateToken":true`. It replaces the
    private-port token and closes the connections that used the old token.
  - **Lease:** the 30-second permission in the root-owned token record of a
    port that lets one port-ingress call publish or rotate the port.
  - **Conditional publish:** a publish that InstaBox applies only when the
    port still has an expected publication ID, or has no publication.
- **Background:**
  - Port ingress returns an HTTPS upstream and a cookie credential with the
    `ibp_` token of one private port. The adapter publishes or rotates the
    port with `POST /v1/machines/{id}/ports` and the body
    `{"port":N,"access":"private"}`. A rotation adds `"rotateToken":true`.
  - The `PublishPortRequest` schema of the OpenAPI document, as read on
    4 December 2026, has the fields `port`, `name`, `protocol`, `access`,
    and `rotateToken`. It has no field for an expected publication ID. So
    InstaBox applies each publish and rotation without a condition.
  - The `publishPort` text of the same document says: "Publishing a
    published port again keeps its URL and sets its name when given;
    `access` changes who can reach it and `rotateToken` (private ports)
    replaces the token, both closing the connections that used the old
    access, like an unpublish." So a late publish without `rotateToken` of a
    port that is already private changes nothing. Only a late rotation
    revokes a token.
  - A root-owned token record in the sandbox keeps the token and the
    publication ID of each port.
  - Every fence of the adapter lives in the sandbox or in the adapter, and
    InstaBox sees none of them:
    - the 30-second lease in the token record, on the monotonic clock of the
      machine with its boot ID
    - the port listing under the lease before a publish
    - the port listing after a read of the record before a call returns a
      stored token
  - One HTTP request can run for up to 60 seconds
    (`crates/sandbox-instabox/src/transport/settings.rs:9`), and a lease
    lasts 30 seconds.
  - The review of port ingress on 4 December 2026 found two cases of this
    class. A rotation can land after its lease ended, which
    `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`
    records. A change of the wall clock of the machine could end a lease
    early, which its fix closed with the monotonic clock and the boot ID.
- **Problem:** A rotation that reaches InstaBox after its lease ended can
  revoke a newer token that another call already returned. No fence in the
  adapter or in the sandbox can stop a request that InstaBox already
  received.
- **Impact if no action:** In rare timing, a caller gets a token that a late
  rotation revokes, and the connections of that token close. Each fence in
  the adapter only narrows the window.
- **Root question:** How does the adapter stop InstaBox from applying any
  stale publish or rotation of a port, for every caller?
- **Options:**
  - **A.** Ask InstaBox for a conditional publish. InstaBox then applies a
    publish or rotation only when the port still has an expected publication
    ID, or has no publication. The adapter sends the listed publication ID
    with each publish. It needs a change to the InstaBox API and a request to
    InstaBox. The same request can also ask InstaBox to support an
    `Idempotency-Key` on `publishPort`. Option E of
    `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`
    needs that support when its live probe shows no replay of a repeated key.
    Effort: Large.
  - **B.** Keep only the fixes in the adapter and the sandbox, such as the
    bounded lease hold, the pending marker, or the `Idempotency-Key` replay
    of `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`,
    its options D, A, and E. A rotation that lands after a hold ends can
    still revoke a token. The marker can block a port until an operator acts.
    E depends on a replay that InstaBox does not document for this route.
    Effort: Medium.
- **Left out:** Each design that sends no rotation:
  - A trusted proxy behind a public port. The proxy checks its own
    credential, so InstaBox holds no token to rotate. The user rejected it on
    3 December 2026, when the user chose the root-owned token store. The reason recorded for that choice: the
    store keeps the call-local contract and needs no sandbox egress. The
    section Port Ingress of `docs/instabox-runtime.md` lists the proxy as a
    rejected choice.
  - A public port with no credential. It fails the goal, because anyone with
    the URL then reaches the app. That section keeps each port private,
    "because a public port has no token".
  - No rotation after the first publish. It fails the goal. InstaBox returns
    a token only in the publish that creates or rotates it, so a call that
    finds the record missing or damaged could never get the token again.
  - The item has only two options, because each of these designs fails the
    goal or breaks a user decision in force. Option B covers every fence in
    the adapter and the sandbox, and
    `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`
    gives the choices among those fences.
- **Wider fix:** A. Only InstaBox sees every write for a port, so only
  InstaBox can refuse a stale rotation for every caller.
- **Previous examples:** `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`:
  on Boat, an earlier deadline write that Boat applies after a later write
  shortens a reservation. Its wider fix is also a rule at the provider: Boat
  applies an atomic maximum.
- **Related:**
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`:
    this item is its wider fix, option C there. That item holds the choice of
    the fix in the adapter and the sandbox. This item holds the question for
    the whole class at InstaBox. The fix in the adapter there does not wait
    for this item.
  - `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`: the
    same class on Boat, with a wider fix at the provider too. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`: the
    same function, `publish` in `crates/sandbox-instabox/src/control/ports.rs`.
    Option A here adds a provider refusal for a failed condition, and that
    item states the result of each publish status. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-ingress-publish-window-not-carried.md`: a
    weaker link, the same function, `publish_or_rotate`. Option A here sends
    the listed publication ID with each publish, and option C there changes
    what `publish_or_rotate` takes from the claim. Neither item waits for the
    other.
- **Recommendation:** A. Only the provider can order a write that it already
  received.
- **Decision:** Cal decided on 5 December 2026 to apply option A, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply A, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
