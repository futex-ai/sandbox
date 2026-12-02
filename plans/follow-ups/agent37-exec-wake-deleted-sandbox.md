# Agent37 wake check hides a deleting sandbox

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, found it in the shared exec
  transport, which it could not change.
- **Location:** `crates/sandbox-agent37/src/transport/exec.rs:204-257`,
  `crates/sandbox-agent37/src/transport/exec_wire.rs:104-112`,
  `crates/sandbox-agent37/src/backend/files.rs:175-185`,
  `crates/sandbox-agent37/src/backend/terminal_access.rs:126-165`,
  `crates/sandbox-agent37/src/process/reader.rs:242-249`.
- **Reason:** The case needs a delete between the access read of a call and
  its exec, and the caller recovers on its next call.

- **Terms:**
  - **Wake check:** `ExecClient::wait_for_wake`, which reads the instance
    after an exec answers `400 invalid_request`, and resends only after it
    sees a wake.
- **Background:**
  - Agent37 says that exec answers `400 invalid_request` for an instance that
    is already `waking`, "as does any other status that is not `running` or
    `sleeping`". A deleted instance answers `404 not_found`.
  - The exec client treats `400 invalid_request` as a possible wake
    (`exec_wire.rs:104-112`) and runs the wake check (`exec.rs:204-215`).
  - The wake check maps `waking`, `running` after a wake, `sleeping`,
    `stopping`, `stopped`, and `failed`. Every other case, `deleting` and
    `deleted` included, returns `Error::InvalidRequest` (`exec.rs:219-257`,
    the arm at `:251`). A `404` on the read returns `NotFound`.
  - Each runtime call reads the instance before its first exec, and that
    read maps `deleting` to `SandboxStateConflict { state: Destroying }`. So
    the case needs a delete after that read.
  - `InvalidRequest` then gives a different result in each capability:
    - A file call returns an internal error (`files.rs:175-185` and the shared
      mapping).
    - A terminal call returns `BackendUnavailable`
      (`terminal_access.rs:126-165`).
    - A process run ends as `TransportFailure` (`reader.rs:242-249`).
- **Problem:** A call that meets a sandbox in `deleting` or `deleted` during a
  wake check loses that state and returns an internal error, an unavailable
  backend, or a transport failure.
- **Impact if no action:** The caller treats a sandbox that is going away as
  a retryable or unknown fault. Its next call reads the state and gets the
  right result.
- **Root question:** How does the wake check report a sandbox that is being
  deleted?
- **Options:**
  - **A.** Map `deleting` to `RuntimeStateConflict { state: Destroying }`
    and `deleted` to `NotFound` in the wake check. Keep `InvalidRequest` for
    the create states. Effort: Small.
    - The process reader maps `Destroying` to a deadline outcome, because
      that state means an expired one-shot deadline there (`reader.rs:244-247`).
      So the process path needs its own mapping for a deleted sandbox.
  - **B.** Change nothing. Effort: Small.
  - **C.** After a `400`, run the full runtime access read again, which
    already maps every state. Effort: Medium. It adds the lifetime and
    deadline checks of that read to each retry.
- **Left out:** A retry until the status changes: a deleting instance never
  becomes runnable, so the retry only spends the call budget.
- **Wider fix:** C. One state map for the access read and the wake check
  stops the two from drifting.
- **Previous examples:** None found.
- **Related:** `plans/follow-ups/contract-sandbox-absence-not-found.md`: it
  proposes the shared rule that a proven absence returns
  `NotFound { resource: Sandbox }`. Option A here applies that rule to the
  `deleted` state. Neither item waits for the other.
- **Recommendation:** A. It keeps the typed state with a change in one match,
  plus the process mapping.
- **Action:** fix after merge, apply A, because the case needs a delete in a
  short window, and the next call recovers.
