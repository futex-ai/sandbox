# Agent37 pause can confirm a failing sleep

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. A finding check of the review
  of the resumable and snapshot lane,
  `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`, found it as a new
  problem.
- **Location:** `crates/sandbox-agent37/src/backend/resumable.rs:89-105`,
  `crates/sandbox-agent37/src/backend/resumable.rs:129-131`,
  `crates/sandbox-agent37/src/control/power.rs:40-55`,
  `docs/agent37-adapter.md:361-363`.
- **Reason:** It needs a lost sleep answer and a failed checkpoint in the
  same pause, and the instance sleeps later on its own idle timeout.

- **Terms:**
  - **Checkpoint:** the save of memory and processes that Agent37 makes when
    an instance goes to sleep.
- **Background:**
  - Agent37 says that the instance object "reports `status: "sleeping"` from
    the moment the checkpoint starts". It also says: "If the sleep fails, it
    returns `502` and the instance keeps running."
  - Agent37 says that a sleep of an instance that is already sleeping
    "returns the same ack again". A sleep while "the instance is already
    going to sleep" returns `409 try_again`.
  - The adapter sends a sleep and reads the instance again when the answer is
    lost, `400`, or `409 try_again` (`crates/sandbox-agent37/src/control/power.rs:40-55`).
  - Pause confirms as soon as a read shows `sleeping` or `stopped`
    (`resumable.rs:129-131`, used at `:89-95`). The adapter doc states this
    rule: pause "succeeds on `sleeping` or `stopped`, also when its own sleep
    put the instance there" (`docs/agent37-adapter.md:361-363`).
  - The resumable lane decided on 2 December 2026 that pause treats `sleeping`
    and `stopped` as paused and sends nothing then.
  - A `200` sleep answer and a `502 memory_not_saved` answer both come after
    the checkpoint, so they prove the pause.
- **Problem:** After a sleep without an answer, a read during the checkpoint
  shows `sleeping`, and pause returns `Paused`. When the checkpoint then
  fails, the instance keeps running.
- **Impact if no action:** The caller holds a `Paused` sandbox that runs and
  bills compute until its idle timeout puts it to sleep. A later resume finds
  it running and succeeds, so no data is lost.
- **Root question:** How does pause confirm a sleep only after the checkpoint
  ends?
- **Options:**
  - **A.** After a sleep without a definite answer, confirm a `sleeping`
    read with one more sleep request. A `200` or `502 memory_not_saved` answer
    proves the pause. A `409 try_again` means that the checkpoint still runs,
    so wait and read again within the 300-second bound. Effort: Small.
    - Cost: one more request in the rare case, and the doc rule changes.
    - A live run must show that Agent37 answers `409 try_again` during a
      checkpoint.
  - **B.** Document the case: pause can report `Paused` for a sleep whose
    checkpoint then fails, and the instance sleeps later on its idle timeout.
    Effort: Small.
  - **C.** Change nothing. Effort: Small.
- **Left out:** A wait for a fixed time after the `sleeping` read: no
  documented time bounds the checkpoint, which can take tens of seconds on a
  large instance.
- **Wider fix:** A. Each unconfirmed pause then ends only on a proven
  checkpoint.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/agent37-resume-wait-crosses-bound.md`: the same loop in
    `resumable.rs`. Both fixes change `settle_power`, so make them in one
    branch or merge the second with care.
  - `plans/follow-ups/agent37-live-suite-first-run.md`: the first live run
    checks the `409 try_again` answer during a checkpoint that option A
    needs.
- **Recommendation:** A. It proves the pause with a request that Agent37
  documents as safe to repeat.
- **Action:** ask the user, because A changes the documented rule that pause
  succeeds on a `sleeping` read, which the lane decided on 2 December 2026,
  and no recorded user decision covers the change.
