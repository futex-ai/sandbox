# Agent37 pause and resume can pass 300 seconds

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The review of the resumable
  and snapshot lane, `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`,
  deferred this Low finding and its wider fix.
- **Location:** `crates/sandbox-agent37/src/backend/resumable.rs:26-28`,
  `crates/sandbox-agent37/src/backend/resumable.rs:42-109`,
  `crates/sandbox-agent37/src/control/client.rs:39-68`,
  `crates/sandbox-agent37/src/transport/route.rs:134-142`,
  `docs/agent37-adapter.md:434-436`.
- **Reason:** The overrun is one task poll in normal use, and a
  deterministic test needs a new test double of the control API.

- **Terms:**
  - **Pause and resume:** the Agent37 calls `POST /v1/instances/{id}/sleep`
    and `POST /v1/instances/{id}/start`, which the adapter confirms with
    instance reads.
  - **`ControlApi`:** the internal trait of the Agent37 control client
    (`crates/sandbox-agent37/src/control/client.rs:39-68`). Tests replace it
    to control each reply.
- **Background:**
  - `docs/agent37-adapter.md:434-436` says: "Each sleep or start request
    times out after 120 seconds. Pause and resume read every 2 seconds and
    return `BackendUnavailable` after 300 seconds. A sleep or start sent
    before then can still take effect."
  - `change_power` wraps the whole loop in
    `tokio::time::timeout(POWER_TIMEOUT, ...)`, with `POWER_TIMEOUT` of 300
    seconds (`resumable.rs:26`, `:42-51`). The loop reads the instance, sends
    the sleep or the start, and waits 2 seconds through the pacer, at most
    150 times (`:27-28`, `:53-109`).
  - A read has a 60-second request timeout, and a sleep or a start has 120
    seconds (`crates/sandbox-agent37/src/transport/route.rs:134-142`).
  - Tokio's `Timeout` polls the inner future before its timer. When a reply
    and the timer are ready at the same poll, the reply wins. So a call can
    return a result that arrived after 300 seconds. On a busy runtime, the
    task can be polled late, and the overrun grows.
  - The loop also sends a sleep or a start without a check of the time that
    is left. The doc already states that such a request can take effect
    after the call returns.
  - The test `pause_and_resume_expire_at_300_seconds_during_a_held_wait`
    (`crates/sandbox-agent37/tests/agent37_control/resumable_guard_tests.rs:158`)
    proves the bound only while the pacer holds a wait.
- **Problem:** Pause and resume can return a result after their 300-second
  bound, because the timeout lets a ready reply win over an expired timer.
- **Impact if no action:** A caller that relies on the 300-second bound can
  wait one task poll longer, or longer on a busy runtime. The result is
  still correct.
- **Root question:** How do pause and resume end strictly at their bound?
- **Options:**
  - **A.** Change nothing, and state in the doc that the bound can pass by
    one poll. Effort: Small.
  - **B.** Carry an absolute deadline in `settle_power`. Check it before each
    request and before the adapter accepts a result, and return
    `BackendUnavailable` after it. Add a `ControlApi` test double that
    answers exactly at the deadline. Effort: Medium.
  - **C.** Give each `ControlApi` method a deadline, and let the control
    client refuse to send and to accept after it. Every caller of the
    control client then has the same strict bound. Effort: Large.
- **Left out:** A shorter inner timeout: it fails the goal, because a ready
  reply still wins over the timer.
- **Wider fix:** C. A deadline at the control request boundary bounds every
  control loop, not only this one.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/agent37-sleep-confirm-after-failed-checkpoint.md`: the
    same loop in `resumable.rs`. Both fixes change `settle_power`, so make
    them in one branch or merge the second with care.
  - `plans/follow-ups/agent37-control-timeout-untested.md`: the same request
    timeouts. A test double for B can also pin the 60-second timeout.
- **Recommendation:** B. It makes the documented bound strict with a change
  in one file and one test double. C protects best, because it bounds every
  control call.
- **Action:** fix after merge, apply B, because the overrun is one poll in
  normal use and the fix needs a new test double.
