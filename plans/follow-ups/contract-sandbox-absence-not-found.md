# Contract lacks one result for a missing sandbox

- **Severity:** Medium. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, fixed its review finding that
  terminal calls lost the typed sandbox absence. It deferred the wider fix, a
  contract sentence for every step.
- **Location:** `docs/sandbox-contract.md:200-213` (section "Common Failure
  Safety"), `crates/sandbox-interface/src/error.rs:57-62`,
  `crates/sandbox-agent37/src/backend/lifecycle.rs:169-188`,
  `crates/sandbox-agent37/src/backend/terminal_access.rs:126-166`,
  `crates/sandbox-agent37/src/process/reader.rs:250-255`,
  `crates/sandbox-agent37/src/backend/processes.rs:54-58`.
- **Reason:** A new contract sentence is a requirement change that the user
  must choose, and the Agent37 lanes could not edit the shared contract.

- **Terms:**
  - **Proven sandbox absence:** a provider answer that shows that the sandbox
    does not exist, such as an Agent37 `404` for the instance route.
- **Background:**
  - `Error::NotFound { resource }` means that "the requested consumer handle
    does not exist for the caller" (`crates/sandbox-interface/src/error.rs:57-62`).
  - The shared contract has no sentence on the result of a call that finds
    its sandbox gone. Each adapter and each capability chooses its own result.
  - In the Agent37 adapter:
    - The shared mapping turns an Agent37 `NotFound` into
      `NotFound { resource: Sandbox }`
      (`crates/sandbox-agent37/src/backend/lifecycle.rs:169-188`).
    - Terminal calls lost that result before commit `9e5748d` of 2026-12-02.
      They now keep it through a mapping with no wildcard arm
      (`crates/sandbox-agent37/src/backend/terminal_access.rs:126-166`).
    - Since commit `a52a943` of 2026-12-03, the read after an exec answer
      that shows that the instance is not running maps a `deleted` instance
      to `NotFound { resource: Sandbox }` and a `deleting` instance to
      `SandboxStateConflict { state: Destroying }`.
      `docs/agent37-adapter.md`, section "Pause, Resume, And Wakes", states
      that rule.
    - A process run that finds the sandbox gone after its start ends as
      `TransportFailure`, also when that read shows a `deleting` or
      `deleted` instance
      (`crates/sandbox-agent37/src/process/reader.rs:250-255`), and a
      collected run then returns `BackendUnavailable`
      (`crates/sandbox-agent37/src/backend/processes.rs:54-58`). The stream
      outcome has no variant for a missing sandbox.
  - Boat maps every `404` without a resource to a missing sandbox, also when
    the route does not prove it. `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`
    records that opposite case.
  - E2B maps a control `NotFound` to `NotFound { resource }`, with
    `Sandbox` when the call names no other resource
    (`crates/sandbox-e2b/src/backend/mapping.rs:20-23`). Option B must
    check each E2B capability against the same rule.
- **Problem:** The shared contract does not say which result a proven sandbox
  absence gives, so the adapters and the capabilities differ. For example,
  an Agent37 collected run that finds its sandbox deleted after its start
  returns `BackendUnavailable` (`processes.rs:54-58`), while an Agent37
  terminal call returns `NotFound { resource: Sandbox }`
  (`terminal_access.rs:126-166`).
- **Impact if no action:** A consumer cannot clean up a deleted sandbox at
  once. It gets `BackendUnavailable` or a transport failure from some calls,
  and retries until its own bound ends.
- **Root question:** Which result does every call return when the provider
  proves that the sandbox does not exist?
- **Options:**
  - **A.** Add the rule to the Agent37 doc only. Effort: Small once
    `plans/follow-ups/agent37-adapter-doc-split.md` has split that doc, and
    Medium with the split. The other adapters stay free to differ.
  - **B.** Add one sentence to "Common Failure Safety" in
    `docs/sandbox-contract.md`: a call that returns a `Result` returns
    `NotFound { resource: Sandbox }` when a provider answer proves that the
    sandbox does not exist. An answer that does not prove it keeps its own
    error. Then align each adapter and add a test for each capability.
    Effort: Medium.
  - **C.** Add B, and a process stream outcome for a missing sandbox. Effort:
    Large. It changes the shared stream type and each consumer of it.
- **Left out:** A conformance probe that deletes a sandbox during each call:
  it is a test for the class, and B needs only one test for each
  capability.
- **Wider fix:** B. One contract rule holds every adapter to the same result.
- **Previous examples:** Commit `9e5748d` fixed the lost absence in the
  Agent37 terminal calls. Commit `a52a943` of 2026-12-03 fixed it in the
  Agent37 exec wake check, which returned `InvalidRequest` for a deleted
  sandbox before.
- **Related:**
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the
    opposite case, a `404` that does not prove the absence. B states both
    halves of the rule, so fix that item against this rule. Neither item
    waits for the other.
  - `plans/follow-ups/shared-deletion-proof-rule.md`: the same shared
    question, what a not-found answer proves. Its option A makes a
    not-found answer complete a deletion. Give both rules the same wording
    for not-found. Neither item waits for the other.
  - `plans/follow-ups/agent37-one-shot-deadline-contract.md`: both edit
    `docs/sandbox-contract.md`. A deleting Agent37 instance and a passed
    one-shot deadline both give `SandboxStateConflict { state: Destroying }`
    before a stream starts, and only a stream tells them apart
    (`reader.rs:250-255`). Give the two rules one wording. Neither item
    waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: option A edits the doc
    that it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: the same
    Agent37 code (`reader.rs:250-255`, `terminal_access.rs:126-166`) and
    the same limit of the stream outcome type. Its option C would change
    the exhaustive match of `TerminalAccess::result` that the absence rule
    relies on. Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`: the same
    Agent37 state map after a wake refusal, and the same deleting-sandbox
    case of the Agent37 terminal lane. Its option A returns that mapped
    state before a resend, so a change of the result here changes that
    result too. Neither item waits for the other.
- **Recommendation:** B. It gives the consumer one result to act on, and it
  needs no type change.
- **Action:** ask the user, because B adds a requirement to the shared
  contract, and no recorded user decision covers it.
