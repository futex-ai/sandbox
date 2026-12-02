# Agent37 exec retries use a second state map

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, found the deleting-sandbox
  case in the shared exec transport, which it could not change. Review
  round 1 of the same day added option D of finding 104, one state map for
  the access read, the wake check, and each resend, as the wider fix.
- **Location:** `crates/sandbox-agent37/src/transport/exec.rs:154-265`,
  `crates/sandbox-agent37/src/transport/exec_wire.rs:105-123`,
  `crates/sandbox-agent37/src/backend/access.rs:80-157`,
  `crates/sandbox-agent37/src/backend/files.rs:152-162`,
  `crates/sandbox-agent37/src/backend/terminal_access.rs:126-165`,
  `crates/sandbox-agent37/src/process/reader.rs:249-257`.
- **Reason:** The deleting case needs a delete between the access read of a
  call and its exec, the next call recovers, and the adapter contract
  accepts the resend race for each exec of a call.

- **Terms:**
  - **Access read:** `read_runtime`, the instance read before the first
    exec of each runtime call (`access.rs:80-157`). It maps the Agent37
    status, the lifetime, the one-shot deadline, and settings drift to a
    state, and it decides whether the call may wake the instance.
  - **Wake check:** `ExecClient::wait_for_wake` (`exec.rs:236-265`). After
    an exec answers `400 invalid_request`, a call that may wake the instance
    reads the instance and resends only after it sees a wake.
  - **No-wake call:** a call that must not wake the instance: a read-only
    exec, image preparation, a screen resize with a caller deadline, and
    every call on a one-shot sandbox.
- **Background:**
  - Agent37 says that exec answers `400 invalid_request` for an instance
    that is already `waking`, "as does any other status that is not
    `running` or `sleeping`". A deleted instance answers `404 not_found`.
    `503 wake_failed` and `503 wake_timeout` mean that a wake failed and
    the command did not start.
  - The exec client classifies these answers (`exec_wire.rs:105-123`).
    Since commit `8afca9a` of 2 December 2026 (finding 104, option C), a
    no-wake call stops on `503 wake_failed`, `503 wake_timeout`, and
    `400 invalid_request` without a resend (`exec.rs:220-227`). After an
    earlier uncertain send, it returns `ExecAmbiguous`. Other calls keep the
    retries and the wake check.
  - The wake check maps `waking`, `running` after a wake, `sleeping`,
    `stopping`, `stopped`, and `failed`. Every other status, `deleting` and
    `deleted` included, returns `Error::InvalidRequest` (the arm at
    `exec.rs:261`). A `404` on the read returns `NotFound`.
  - The access read maps `deleting` to
    `SandboxStateConflict { state: Destroying }`. So the deleting case needs
    a delete after that read.
  - `InvalidRequest` then gives a different result in each capability:
    - A file call returns an internal error (`files.rs:152-162` and the
      shared mapping `Agent37SandboxBackend::failure`,
      `crates/sandbox-agent37/src/backend/lifecycle.rs:169-185`). That
      mapping also turns the adapter error `RuntimeStateConflict { state }`
      into the shared `SandboxStateConflict { state }` (`:182`).
    - A terminal call returns `BackendUnavailable`
      (`terminal_access.rs:126-165`).
    - A process run ends as `TransportFailure` (`reader.rs:249-257`).
  - The two maps differ in more ways. The access read lets a read-only exec
    wait through `waking` (`access.rs:125-131`), but its exec stops on
    `400 invalid_request`. The access read applies the lifetime, the
    one-shot deadline, and settings drift. The wake check applies none of
    them.
  - A resend after a lost answer or a `504 try_again` sends the same exec
    again without a read. For a no-wake call, that resend wakes an instance
    that started to sleep after the first send. `docs/agent37-adapter.md`,
    section "Pause, Resume, And Wakes", accepts this race for each exec of a
    call.
- **Problem:** The wake check judges the instance by its own small state
  map, not by the map of the access read. So a call that meets a `deleting`
  or `deleted` sandbox during a wake check loses that state, and the two
  maps can drift further. A no-wake call also resends after a lost answer
  without a state read.
- **Impact if no action:** The caller treats a sandbox that is going away as
  a retryable or unknown fault until its next call reads the state. A
  no-wake call can wake a sandbox that starts to sleep just before a
  resend.
- **Root question:** How does each exec retry of a call judge the instance
  by the same rules as the access read?
- **Options:**
  - **A.** Map `deleting` to `RuntimeStateConflict { state: Destroying }`
    and `deleted` to `NotFound` in the wake check. Keep `InvalidRequest` for
    the other statuses that the catch-all arm meets today: `provisioning`,
    `starting`, `restarting`, `updating`, and `running` before a wake was
    seen (`crates/sandbox-agent37/src/control/types.rs:111-126`). Effort:
    Small. The two maps stay apart.
    - The process reader maps `Destroying` to a deadline outcome, because
      that state means an expired one-shot deadline there
      (`reader.rs:251-254`). So the process path needs its own mapping for a
      deleted sandbox.
  - **B.** Change nothing. Effort: Small. The deleting case keeps its wrong
    result, and the two maps can drift further.
  - **C.** After a `400`, run the full access read again for a call that may
    wake. Effort: Medium. It adds the lifetime and deadline checks of that
    read to the wake check, but not to a resend after a lost answer.
  - **D.** Move the state map of `read_runtime` into one function. The
    access read, the wake check, and a read before each resend of a no-wake
    call all use it. Effort: Medium.
    - Each resend then meets the same lifetime, deadline, and wake rules as
      the first exec, and `deleting` and `deleted` get typed results.
    - Keep `ExecAmbiguous` after an uncertain send.
    - The access layer must give the check to the transport.
    - It costs one control read for each resend of a no-wake call.
  - C and D change rules that `docs/agent37-adapter.md` states: the no-wake
    rule (`:437-445`) and the retry rules (`:480-486`). That doc has 890
    lines, so the `documentation` skill of `futex-ai/skills` requires its
    split in the same change, unless
    `plans/follow-ups/agent37-adapter-doc-split.md` lands first.
- **Left out:**
  - A retry until the status changes: a deleting instance never becomes
    runnable, so the retry only spends the call budget.
  - A read before every exec of a call: it doubles the requests of a call
    for a race that the adapter contract accepts.
- **Wider fix:** D. One state map decides the first exec and each retry, so
  a new retryable code or a new instance status cannot bypass the access
  rules.
- **Previous examples:** Finding 104 of review round 1 of 2 December 2026:
  the exec client retried wake errors for no-wake calls. Commit `8afca9a`
  fixed it with option C of its check.
- **Related:**
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: it proposes
    the shared rule that a proven absence returns
    `NotFound { resource: Sandbox }`. Options A and D apply that rule to the
    `deleted` state. Neither item waits for the other.
  - `plans/follow-ups/agent37-one-shot-deadline-contract.md`: the same code
    (`access.rs:134-140`). Its option A makes
    `SandboxStateConflict { state: Destroying }` the contract result of an
    expired one-shot deadline. Option A here gives that state to a deleting
    sandbox, which the process reader reads as a deadline. Keep the two
    meanings apart. Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: options C and D edit
    the doc that it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: the same
    send loop, `ExecClient::send`. Its option B returns delivery evidence
    with every exec result. The changes do not conflict, and option D here
    keeps `ExecAmbiguous` after an uncertain send in either form.
- **Recommendation:** D. One map then judges the first exec and each retry,
  and the deleting case gets its typed result.
- **Action:** fix after merge, apply D, because the deleting case needs a
  delete in a short window, the next call recovers, and the resend race is
  accepted.
