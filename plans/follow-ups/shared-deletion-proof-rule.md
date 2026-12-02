# No shared rule says what proves a deletion

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. It holds the
  wider fix of findings 2 and 302. Those findings fixed both Agent37
  deletion routes and deferred this shared rule.
- **Location:** `docs/sandbox-transport-safety.md:24-29`,
  `docs/sandbox-contract.md:36`, `docs/sandbox-contract.md:208-210`,
  `docs/agent37-adapter.md:796-801`, `docs/boat-adapter.md:233-237`,
  `crates/sandbox-agent37/src/control/client.rs:111-132`,
  `crates/sandbox-boat/src/control/deletion.rs:21-58`,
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
    `docs/agent37-adapter.md:796-801` requires the requested `id` and
    `deleted: true` in a `200`, and accepts a `404`.
    `docs/boat-adapter.md:233-237` says that destruction "completes only
    after a confirmed completed response or terminal 404".
    `docs/e2b-adapter.md` states no deletion proof.
  - Agent37 documents a successful instance deletion as
    `200 {"id": "<requested id>", "deleted": true}`, and a repeat deletion
    as `404`. Before 2 December 2026, the Agent37 adapter accepted every
    `200` and never read its body, while its template deletion already
    checked the name and the flag. Since commit `4fafe0e` of that day, one
    control method deletes instances and templates
    (`crates/sandbox-agent37/src/control/client.rs:111-132`). Another `200`
    body is retryable `BackendUnavailable`.
  - Boat instance deletion completes on `404`, or on an answer that names
    the requested ID and reaches the status `completed`
    (`crates/sandbox-boat/src/control/deletion.rs:21-58`). Boat snapshot
    deletion needs the type `snapshot.saved.deleted`, the requested name,
    and the status `deleted`
    (`crates/sandbox-boat/src/control/snapshots.rs:75-100`).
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
- **Problem:** No shared rule says which answer proves a deletion. The
  Agent37 instance route accepted a success status alone until a review
  found it, and a new adapter has no shared rule to meet.
- **Impact if no action:** A new adapter or a new deletion route can accept
  a success status alone. A caller then drops the reference of a resource
  that still exists and bills.
- **Root question:** Which provider answer proves that a requested resource
  is deleted, and where does every adapter read that rule?
- **Options:**
  - **A.** Add one provider-neutral rule to
    `docs/sandbox-transport-safety.md`, next to the identity rules at lines
    24-29. A deletion completes only on the provider's not-found answer, or
    on a success answer that names the requested resource and confirms the
    deletion. A documented success answer without a body, such as the E2B
    `204`, completes by its status. Every other answer is an error, never a
    completed deletion. No adapter code changes, because Agent37, Boat, and
    E2B already meet the rule. Effort: Small.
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
  `200`, and commit `4fafe0e` of 2 December 2026 fixed it.
- **Related:**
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
- **Recommendation:** A. One shared sentence sets the proof for every
  adapter, and no code changes.
- **Action:** ask the user, because A adds a requirement to the shared
  protocol doc `docs/sandbox-transport-safety.md`.
