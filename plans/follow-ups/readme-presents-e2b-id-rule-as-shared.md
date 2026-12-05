# README presents the E2B ID rule as shared

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Docs or spec.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope in the area C report of final review round 1.
- **Location:** `README.md:98-115`.
- **Reason:** The sentence is unchanged since commit `c96c308`, before the
  Boat adapter existed, and the branch that found it did not change it.

- **Terms:**
  - **envd:** the E2B service in the sandbox. Its host name contains the
    sandbox ID, so an E2B sandbox ID must fit one DNS label.
  - **DNS label:** one dot-separated part of a host name, with lowercase
    letters, digits, and hyphens, and at most 63 bytes.
- **Background:**
  - `README.md:100-101` says: "Sandbox creation and inventory require a
    lowercase DNS-label ID that every envd route can use." The paragraph
    describes the workspace, and this sentence names no adapter.
  - The rule belongs to E2B. `docs/sandbox-transport-safety.md:26-27` says:
    "E2B sandbox IDs must fit the lowercase DNS label used for envd."
    `docs/e2b-adapter.md:148-150` adds that returned E2B sandbox IDs must be
    lowercase DNS-label fragments of at most 57 bytes. The general rule is at
    `docs/sandbox-transport-safety.md:25-26`: "Creation and inventory reject
    returned identities that their later routes cannot use."
  - `plans/follow-ups/docs-hold-history-and-provider-rule.md` deletes the E2B
    sentence from the shared docs and keeps the rule in
    `docs/e2b-adapter.md:148-150`. It cites the sentence at its current
    place, `docs/sandbox-transport-safety.md:26-27`, and names
    `docs/sandbox-contract.md:197-198` only as the place that commit
    `9658361` moved it from.
  - Boat has no envd. A Boat sandbox ID is `bx_` and eight more characters
    (`valid_sandbox_id`, `crates/sandbox-boat/src/transport/request.rs:167-173`).
    A DNS label cannot hold the underscore, so the sentence is false for
    Boat.
  - An InstaBox machine ID is `m_` and 26 lowercase base32 characters
    (`valid_machine_id`, `crates/sandbox-instabox/src/transport/identifiers.rs:3-5`
    and `:42-46`), so the sentence is false for InstaBox too. A review
    check on the branch `calummoore/instabox-control-plane-5t45` found this
    case on
    1 December 2026.
  - `git blame` dates the sentence to commit `c96c308`, which extracted the
    interface and the E2B adapter. `origin/main` has the same sentence.
  - The same paragraph has more envd rules that name no adapter, for
    example "one-shot reconnect uses GET-only envd access"
    (`README.md:107-108`) and "Envd and private-port hosts always use the
    configured routing domain" (`README.md:113-114`). The review did not
    check these sentences.
- **Problem:** `README.md:100-101` presents the E2B rule for sandbox IDs as a
  rule of the whole workspace, and Boat and InstaBox sandbox IDs do not fit
  it.
- **Impact if no action:** A reader can think that every adapter needs
  DNS-label IDs, and can add a wrong check or a wrong doc for Boat or
  InstaBox. The cost
  is small, because the E2B adapter doc states the rule correctly.
- **Root question:** How does the workspace README state the sandbox ID rule
  of each adapter correctly?
- **Options:**
  - **A.** Name E2B in the sentence, for example: "E2B sandbox creation and
    inventory require a lowercase DNS-label ID that every envd route can
    use." Cost: the other E2B-only sentences of the paragraph stay in the
    workspace README. Effort: Small.
  - **B.** Move the E2B-only sentences of the paragraph to
    `crates/sandbox-e2b/README.md`, after a check of each one. This includes
    the sentences that do not say "envd", for example the Connect trailer
    rule at `README.md:110-113`. Keep one shared sentence in the workspace
    README: creation and inventory reject returned IDs that later routes
    cannot use, as `docs/sandbox-transport-safety.md:25-26` says. Cost: a
    check of each sentence of a long paragraph. Effort: Small.
  - **C.** Delete the sentence, because `docs/e2b-adapter.md:148-150` states
    the E2B rule, and `docs/sandbox-transport-safety.md:25-26` states the
    general rule. Cost: the workspace README then names no ID rule, and the
    other E2B-only sentences stay. Effort: Small.
- **Left out:** None.
- **Wider fix:** B. The workspace paragraph then holds only shared rules, and
  each envd rule lives in the E2B crate README.
- **Previous examples:** `plans/follow-ups/docs-hold-history-and-provider-rule.md`
  records the same class: the E2B ID sentence in the provider-neutral
  contract. On `main`, commit `c96c308` added that sentence to
  `docs/sandbox-contract.md`, and commit `9658361` moved it to
  `docs/sandbox-transport-safety.md:26-27`. That item names commit
  `c007311`, which is on another branch, not on `main`.
- **Related:**
  - `plans/follow-ups/docs-hold-history-and-provider-rule.md`: the same
    cause, the E2B DNS-label ID rule in a provider-neutral doc. Its option A
    deletes the E2B sentence, now at `docs/sandbox-transport-safety.md:26-27`.
    Options B and C here rely only on the general rule and the E2B adapter
    doc, which stay. Make both changes in one branch.
  - `plans/follow-ups/shared-deletion-proof-rule.md`: its option A adds a
    deletion rule to the same paragraph of
    `docs/sandbox-transport-safety.md`, lines 24-29. The changes do not
    conflict. Neither item waits for the other.
- **Recommendation:** B. It fixes this sentence, and it gives the other envd
  sentences of the paragraph one home in the E2B crate README.
- **Action:** fix after merge, apply B, because the sentence is unchanged from
  `origin/main` and outside the diff of the branch that found it.
