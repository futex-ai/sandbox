# Boat read-only exec extends the sandbox deadline

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 2, a problem outside
  the scope that the area A review found, and that the check of finding 57
  in round 1 also named.
- **Location:** `crates/sandbox-boat/src/process/execution.rs:40-47`,
  `crates/sandbox-boat/src/backend/access_gate.rs:25-32` (`ReservePolicy`),
  `:35-42` (`ReservePolicy::duration`), and `:47-96` (the gate function
  `open`), `crates/sandbox-boat/src/runtime/configured.rs:100-113`
  (`BoatTrustedRuntime::access`),
  `crates/sandbox-boat/tests/boat_control/access_gate_tests.rs:53` and
  `:89`, `docs/boat-runtime.md:121-127`,
  `crates/sandbox-interface/src/capability_processes.rs:27-28`
  (`read_only_exec`), and `crates/sandbox-interface/src/read_only.rs`
  (`SandboxReadOnly`).
- **Reason:** Cal chose option A on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Reservation:** the `PATCH ttlSeconds` that the Boat access gate sends
    before a runtime call on a running `IdleAutoPause` sandbox, so that Boat
    does not stop the sandbox during the call.
  - **`SandboxReadOnly`:** the shared trait for "lifecycle-invisible reads
    from existing sandboxes". Its implementations "must never ... extend
    provider lifetime, or mutate durable activity state"
    (`crates/sandbox-interface/src/read_only.rs:107-127`).
  - **Read-only exec:** `read_only_exec` of the backend process trait
    `SandboxProcesses`, which Boat implements. It runs one bounded command
    "without allocating a provider terminal, retaining command state, or
    changing sandbox lifecycle"
    (`crates/sandbox-interface/src/capability_processes.rs:27-28`).
- **Background:**
  - Boat selects a reservation policy by process mode
    (`execution.rs:40-47`). Streaming reserves the stream duration.
    Collected runs and read-only exec both reserve `ReservePolicy::Idle`.
  - Each runtime call reaches the gate through `BoatTrustedRuntime::access`
    (`crates/sandbox-boat/src/runtime/configured.rs:100-113`), which calls
    the gate function `open` (`access_gate.rs:47-96`). For a running
    `IdleAutoPause` sandbox, `open` sends `PATCH ttlSeconds` with at least
    the configured idle timeout, and it checks the updated sandbox. A
    one-shot sandbox gets no write.
  - `ReservePolicy::duration` makes the idle timeout the minimum for every
    policy (`access_gate.rs:35-42`).
  - `docs/boat-runtime.md:121-127` says: "Access to a running
    `IdleAutoPause` sandbox can only extend its stop deadline. Each
    `PATCH ttlSeconds` reserves at least the idle timeout, the remaining time
    reserved by this process, and the remaining time from Boat's
    `archiveAfter`, capped at Boat's maximum TTL of 30 days." That rule
    covers every process call, read-only exec included.
  - The backend `read_only_exec` that Boat implements promises no change of
    sandbox lifecycle. `SandboxReadOnly::read_only_exec` runs a command in
    "an owned, already-running sandbox without a session, persistence,
    resume, or lifetime extension" (`read_only.rs:121-123`). No type in this
    repository implements `SandboxReadOnly`: only the trait and the mock
    test `crates/sandbox-interface/tests/read_only_file_contract.rs` use it.
    A consumer that builds it on a backend has only the backend
    `read_only_exec` for it.
  - No shared protocol doc states the read-only lifecycle rule. Only the
    trait doc comments state it.
  - The test
    `running_idle_auto_pause_updates_once_per_call_and_rounds_the_stream_deadline_up`
    (`access_gate_tests.rs:89`) pins the write for read-only exec today. It
    runs each call of `runtime_calls`, `Call::Exec` included (`:162-170`),
    and it expects a `PATCH` with `ttlSeconds` 20 for each call.
  - This item covers read-only exec only. A Boat file read also reserves
    `ReservePolicy::Idle` (`crates/sandbox-boat/src/files/read.rs:29`), and
    `SandboxReadOnly::read_only_file` makes the same promise
    (`read_only.rs:125-127`). But the backend `SandboxFiles::read_file`,
    which Boat implements, states no lifecycle rule
    (`crates/sandbox-interface/src/capability_files.rs:11-12`), so the Boat
    file read breaks no promise of a trait that Boat implements.
  - E2B read-only access reads the sandbox with `GET` only and changes no
    timeout. Boat already refuses read-only exec on a stopped sandbox, as the
    test `stopped_or_stopping_sandboxes_refuse_runtime_before_exec`
    (`access_gate_tests.rs:53`) shows.
  - The reservation keeps the sandbox running during the call. Without it,
    a read-only exec near the stop deadline can lose its sandbox mid-call,
    and the call then fails.
  - Every read-only exec on a running `IdleAutoPause` sandbox meets the gap,
    so normal use meets it.
- **Problem:** Boat read-only exec extends the stop deadline of the sandbox
  by at least the idle timeout, although the backend `read_only_exec`
  promises no change of sandbox lifecycle, and `SandboxReadOnly` promises no
  lifetime extension.
- **Impact if no action:** A consumer that inspects Boat sandboxes on a
  schedule keeps idle sandboxes running, and it pays for their compute. The
  consumer cannot see that the promise does not hold.
- **Root question:** How does Boat read-only exec run without extending the
  stop deadline of the sandbox, as the backend `read_only_exec` and
  `SandboxReadOnly` promise?
- **Options:**
  - **A.** Give read-only exec a policy with no reservation, so that the gate
    sends no `PATCH ttlSeconds` for it. Change `docs/boat-runtime.md:121-127`
    so that the rule names read-only exec as the exception. Change the test
    above to expect no `PATCH` for `Call::Exec`. Effort: Small.
    - Cost: a read-only exec near the stop deadline can lose its sandbox and
      fail.
  - **B.** Reserve only the time left until the deadline of the read-only
    call, not the idle timeout. Effort: Small.
    - B must also remove the idle minimum of `ReservePolicy::duration` for
      that policy, and change the rule of `docs/boat-runtime.md:124-125`
      that each `PATCH ttlSeconds` reserves at least the idle timeout, as A
      does.
    - Cost: it still extends the deadline when the stop deadline comes before
      the end of the call, so it keeps the promise only in part.
  - **C.** Refuse read-only exec when the stop deadline comes before the end
    of the call, and send no write in every case. Change the test above to
    expect no `PATCH` for `Call::Exec`. Effort: Small.
    - Cost: a new refusal, and a valid call near the deadline fails before it
      starts.
- **Left out:**
  - A change of the shared promise for Boat. It weakens a requirement that
    every consumer relies on, and A keeps the promise at a small cost.
  - A suspend or a deadline reset after the call. It adds a lifecycle change
    that the read-only trait forbids, and it can cut the time of another
    caller.
  - Change nothing. It fails the goal.
- **Wider fix:** A. A policy for each process mode with no reservation by
  default for read-only work keeps every later read-only path from a
  lifetime extension.
- **Previous examples:** Review round 2 of branch
  `calummoore/instabox-runtime-base-ip5a` gave InstaBox read-only exec its
  own ready-only access policy in commit `f8f7956`: `AccessPolicy::ReadyOnly`
  (`crates/sandbox-instabox/src/backend/access_gate.rs:17-23`), which
  `read_only` in `crates/sandbox-instabox/src/process/collected.rs:102-105`
  chooses for read-only exec. E2B uses a separate read-only access path.
- **Related:**
  - `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`: the
    same class in InstaBox, where the provider counts each exec as activity.
    Neither item waits for the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    policy choice in `execution.rs:40-47`. That item changes the reservation
    of screen ensure, and A changes the one of read-only exec. Whichever item
    lands second keeps the change of the other. Neither item waits for the
    other.
  - `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md` and
    `plans/follow-ups/boat-clock-ahead-shortens-reservations.md`: weaker
    links, the same reservation writes of the Boat access gate. A sends fewer
    writes, and the changes do not conflict.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: a weaker
    link, the same function, `execution::stream`
    (`crates/sandbox-boat/src/process/execution.rs:30-82`). Its option A adds
    a second entry beside that function for the private stream of a resize,
    and each option here changes the reservation that the function chooses
    for read-only exec (`:40-47`). The new entry must keep that reservation.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
- **Recommendation:** A. It keeps the promise with one policy value and one
  doc sentence, and the cost is a failed call in a rare timing.
- **Decision:** Cal decided on 5 December 2026 to apply option A, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply A, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
