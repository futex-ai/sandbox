# No shared rule says what proves a deletion

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of findings 2 and 302. Those findings fixed both Agent37
  deletion routes and deferred this shared rule. On 2026-12-03, review
  round 2 of the same branch (finding 401) added the named-field
  requirement.
- **Location:** `docs/sandbox-transport-safety.md:24-29`,
  `docs/sandbox-contract.md:36`, `docs/sandbox-contract.md:208-210`,
  `docs/agent37-adapter.md:870-875`, `docs/boat-adapter.md:233-239`,
  `crates/sandbox-agent37/src/control/client.rs:112-133`,
  `crates/sandbox-agent37/src/reply.rs:1-23`,
  `crates/sandbox-boat/src/control/deletion.rs:21-75`,
  `crates/sandbox-boat/src/control/payload.rs:105-126`,
  `crates/sandbox-boat/src/control/snapshots.rs:75-100`,
  `crates/sandbox-e2b/src/control/client.rs:176-184`,
  `crates/sandbox-e2b/src/control/client.rs:223-231`.
- **Reason:** The fix adds a requirement to a shared protocol doc, and the
  Agent37 review fixed only the Agent37 routes.

- **Terms:**
  - **Deletion proof:** the provider answer that lets an adapter report a
    deletion as complete, so that the caller drops its reference.
- **Background:**
  - `docs/sandbox-contract.md:36` requires that lifecycle can "destroy
    idempotently". `docs/sandbox-contract.md:208-210` says that "exact
    acknowledgments" follow the transport contract.
  - `docs/sandbox-transport-safety.md:24-29` states the returned-identity
    rules for creation, inventory, and snapshot inspection. No shared doc
    says which answer proves a deletion.
  - Two adapter contracts state a rule for their own provider.
    `docs/agent37-adapter.md:870-875` requires a JSON object with the
    requested `id` and `deleted: true` in a `200`, and accepts a `404`.
    `docs/boat-adapter.md:233-239` says that destruction "completes only
    after a confirmed completed response or terminal 404".
    `docs/e2b-adapter.md` states no deletion proof.
  - Agent37 documents a successful instance deletion as
    `200 {"id": "<requested id>", "deleted": true}`, and a repeat deletion
    as `404`. Before 2 December 2026, the Agent37 adapter accepted every
    `200` and never read its body, while its template deletion already
    checked the name and the flag. Since commit `4fafe0e` of that day, one
    control method deletes instances and templates
    (`crates/sandbox-agent37/src/control/client.rs:112-133`). Another `200`
    body is retryable `BackendUnavailable`.
  - A decoder that `serde` derives for a Rust struct also accepts a JSON
    array and reads the fields by position. Review round 2 on 3 December
    2026 found that the Agent37 deletion decoder accepted
    `["box0000001",null,true]` as a deletion of instance `box0000001`.
    Since commit `244d4bb` of that day, one Agent37 decoder refuses a
    control or exec answer, an error object included, whose top-level JSON
    value is not an object (`crates/sandbox-agent37/src/reply.rs:1-23`).
    The deletion answer goes through it
    (`crates/sandbox-agent37/src/control/client.rs:120`, `:163-165`). Two
    values of the copied helpers do not: the supervisor event lines and the
    image command status.
  - Boat instance deletion completes on `404`, or on an answer that names
    the requested ID and reaches the status `completed`
    (`crates/sandbox-boat/src/control/deletion.rs:21-75`). Boat snapshot
    deletion needs the type `snapshot.saved.deleted`, the requested name,
    and the status `deleted`
    (`crates/sandbox-boat/src/control/snapshots.rs:75-100`). Both Boat
    decoders are derived structs, and `payload::decode` passes the body
    straight to `serde_json::from_slice`
    (`crates/sandbox-boat/src/control/payload.rs:105-126`). So both accept a
    positional JSON array.
    `plans/follow-ups/boat-deletion-replies-accept-json-arrays.md` records
    that defect.
  - E2B deletes a sandbox and a snapshot template with documented answers
    that have no body: `204` or `404`
    (`crates/sandbox-e2b/src/control/client.rs:176-184`, `:223-231`).
  - Each adapter reports every other answer as an error, never as a
    completed deletion. Some of these errors are retryable, such as a
    server error. Others are internal errors, such as an authorization
    refusal: Agent37 `401 invalid_api_key` and `403 ip_not_allowed`, Boat
    `400`, `401`, `402`, `403`, and `409`
    (`crates/sandbox-boat/src/control/acknowledgment.rs:27-33`), and most
    other E2B statuses (`crates/sandbox-e2b/src/control/helpers.rs:19-30`).
- **Problem:** No shared rule says which answer proves a deletion:
  `docs/sandbox-transport-safety.md:24-29` covers only creation, inventory,
  and snapshot inspection. The Agent37 instance route accepted any `200`
  until commit `4fafe0e`, and its decoder accepted a positional array until
  commit `244d4bb`, so a new adapter has no shared rule to meet.
- **Impact if no action:** A new adapter or a new deletion route can accept
  a success status alone. A caller then drops the reference of a resource
  that still exists and bills.
- **Root question:** Which provider answer proves that a requested resource
  is deleted, and where does every adapter read that rule?
- **Options:**
  - **A.** Add one provider-neutral rule to
    `docs/sandbox-transport-safety.md`, next to the identity rules at lines
    24-29. A deletion completes only on the provider's not-found answer, or
    on a success answer whose body names the requested resource and
    confirms the deletion in named fields of a JSON object. A positional
    answer, such as a JSON array, proves nothing. A documented success
    answer without a body, such as the E2B `204`, completes by its status.
    Every other answer is an error, never a completed deletion. Effort:
    Small for the doc.
    - Agent37 meets the rule since commit `244d4bb`. E2B meets it, because
      its deletion answers have no body.
    - Boat does not meet it yet. Both of its deletion decoders need the fix
      of `plans/follow-ups/boat-deletion-replies-accept-json-arrays.md`, a
      small change of Boat code.
  - **B.** Do A, and also state the E2B deletion answers in
    `docs/e2b-adapter.md`, as the Agent37 and Boat pages do. Effort: Medium.
    `docs/e2b-adapter.md` has 493 lines, so the `documentation` skill of
    `futex-ai/skills` requires its split into linked pages in the same
    change.
  - **C.** Keep the rule in each adapter contract only, and add it to the
    E2B page. Effort: Medium, because the E2B page must split. A new adapter
    then has no shared rule to meet.
- **Left out:**
  - A read after each deletion: it adds a provider request to each destroy,
    and Agent37 can show a `deleting` state that proves nothing.
  - A status-only rule: a status cannot show which resource the provider
    deleted.
- **Wider fix:** A. The shared rule covers each adapter and each later
  deletion route, whatever the shape of its answer.
- **Previous examples:** None found before review round 1 of the Agent37
  branch. That review found the Agent37 instance route that accepted any
  `200`, and commit `4fafe0e` of 2 December 2026 fixed it. Review round 2
  found that the fixed decoder accepted a positional JSON array, and commit
  `244d4bb` of 3 December 2026 fixed it.
- **Related:**
  - `plans/follow-ups/boat-deletion-replies-accept-json-arrays.md`: the
    Boat fix that option A needs. Boat meets the rule only after that fix.
    Neither item waits for the other.
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the same
    class, a derived decoder that accepts a positional array, in the copied
    read header and supervisor event decoder. The rule here covers provider
    answers only. Neither item waits for the other.
  - `plans/follow-ups/docs-hold-history-and-provider-rule.md` and
    `plans/follow-ups/readme-presents-e2b-id-rule-as-shared.md`: both edit
    the same paragraph of `docs/sandbox-transport-safety.md`, lines 24-29.
    The changes do not conflict. Neither item waits for the other.
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: the same
    shared question, what a not-found answer proves. Its option B adds a
    shared rule for a missing sandbox. Give both rules the same wording for
    not-found. Neither item waits for the other.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: every
    Boat `404` is one shared answer that names no resource. A fix there
    decides what a Boat delete `404` proves, so it must keep the deletion
    rule here. Neither item waits for the other.
  - `plans/follow-ups/agent37-snapshot-delete-races-new-revision.md`: a
    weaker link, the same Agent37 delete function. Its option C, a
    conditional delete, would change the delete answer that the rule here
    covers. Neither item waits for the other.
- **Recommendation:** A. One shared sentence sets the proof for every
  adapter. Only Boat needs a code change, which its own item holds.
- **Action:** ask the user, because A adds a requirement to the shared
  protocol doc `docs/sandbox-transport-safety.md`.
