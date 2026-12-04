# A late deadline write can shorten a reservation

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, the rest of final review
  round 2 finding 301 after its fix in commit `35997e2`, with the options of
  its finding check. Options A, B, and C here are options D, E, and C of that
  check.
- **Location:** `crates/sandbox-boat/src/backend/access_gate.rs:66-95`,
  `crates/sandbox-boat/src/backend/resumable.rs:57-91`,
  `crates/sandbox-boat/src/backend/deadline_reservations.rs:70-106`,
  `crates/sandbox-boat/src/transport/http.rs:118-121`,
  `docs/boat-runtime.md:121-137`.
- **Reason:** Each option that closes the rest adds provider writes that no
  requirement covers or needs a change at Boat, so the user must choose.

- **Terms:**
  - **Reservation:** the time that a Boat sandbox must stay running for a
    stream, a maintenance helper, or an ordinary call.
  - **Deadline write:** a `PATCH ttlSeconds` from the access gate, or a
    `POST /resume` with `ttlSeconds`. Boat sets the stop deadline to the time
    that it applies the write plus that TTL.
  - **`archiveAfter`:** Boat's timestamp for the next scheduled stop of the
    sandbox.
  - **Per-sandbox lock:** the process-local mutex for each API base and
    sandbox (`deadline_reservations.rs:45-62`). It orders the deadline writes
    of one adapter process.
- **Background:**
  - The process contract requires: "Resumable sandboxes must stay available
    through accepted streaming deadlines." (`docs/sandbox-process-contract.md:15`).
  - Boat's write sets the deadline to its apply time plus the TTL. It has no
    form that only extends the deadline or that compares first. Boat's
    auto-stop page, <https://docs.boat.dev/long-running-tasks/auto-stop.md>,
    which `docs/boat-adapter.md:112` links, says that a new TTL gives a
    deadline of "now plus the TTL".
  - Since commit `f38453e`, each deadline write sends the largest of the
    call's reservation, the latest deadline that this process reserved, and
    the time left until `archiveAfter`, rounded up to whole seconds
    (`deadline_reservations.rs:72-94`, `docs/boat-runtime.md:123-131`).
    `reserve` records the new deadline before dispatch, in case the reply is
    lost (`deadline_reservations.rs:71`, `:89-92`).
  - Since commit `35997e2`, each write runs in an owned task that holds the
    per-sandbox lock until Boat replies or the transport fails, also when the
    caller leaves (`access_gate.rs:74-91`, `resumable.rs:63-91`). Later writes
    of this process wait for it inside their own budget, and no call is
    refused (`docs/boat-runtime.md:133-137`). This fixed the case of a caller
    that timed out after dispatch and released the lock.
  - The transport reports `DeliveryAmbiguous` when a POST or PATCH gets no
    complete reply (`http.rs:118-121`, `http.rs:157-171`). Its read bound is
    30 seconds, and its request bound is 60 seconds
    (`crates/sandbox-boat/src/transport/settings.rs:23-25`). After that
    failure, the task ends and the lock is free.
  - No Boat doc in this repository bounds when Boat applies a write whose
    reply was lost. So the adapter must assume that it can land at any later
    time.
  - Every option keeps two facts. A write that this process made earlier
    includes every reservation that it knew, so a late write can shorten only
    a reservation that a later write added. The adapter keeps a numeric TTL
    and never turns auto-stop off.
- **Problem:** When the transport gives up on a deadline write after
  dispatch, the lock is free, and a later write can reserve a longer
  deadline, for example 3,600 seconds for a stream. If Boat applies the
  earlier write after it, Boat sets the deadline to its apply time plus the
  earlier, shorter TTL.
- **Impact if no action:** Boat can stop the sandbox during a stream or a
  maintenance task that already secured a longer reservation, against
  `docs/sandbox-process-contract.md:15`.
- **Root question:** How can a reservation stay in force when an earlier
  deadline write of this process reaches Boat after it, because the
  transport lost the reply of that write?
- **Options:**
  - **A.** Repair a late write instead of waiting for it. Effort: Medium.
    - When a deadline write ends with no reply, mark it unresolved.
    - Re-read Boat at an interval shorter than the TTL of that write. Each
      time `archiveAfter` falls short of the remaining reservation, re-send
      that reservation under the lock. Each repair write only extends the
      deadline.
    - Stop when the reservations that the write can shorten end.
    - Costs: the repair reads and writes run outside every call budget. No
      requirement covers them, so the doc needs a new sentence, and the user
      must accept it. A short idle timeout makes the reads frequent.
  - **B.** Renew each long reservation through its life. Effort: Large.
    - Each stream, maintenance helper, and restored terminal cleanup holds a
      reservation handle while it runs.
    - One keeper for each sandbox extends the Boat deadline before
      `archiveAfter` minus a margin, until the last handle drops. Each of its
      writes only extends the deadline.
    - This repairs each shortening within one interval: a late write of this
      process, and an idle write of another adapter process when its TTL is
      longer than the interval.
    - It needs no provider change.
    - Costs: periodic provider writes during long streams, a new protocol
      requirement that the user must approve, and one task for each sandbox
      with a long reservation.
  - **C.** Boat applies an atomic maximum to both kinds of deadline write. A
    write then can only extend the deadline. This also covers independent
    adapter processes. Effort: Large. It needs a change at Boat.
- **Left out:**
  - One read after the transport failure. It cannot establish the order of
    a write that Boat still has pending.
  - Block later reservations until the result of the lost write is known.
    No Boat doc bounds when a lost write lands, so the block has no end, and
    one lost reply makes the sandbox unusable from this process. It also
    adds a refusal.
  - A documented limit for this rare case. It breaks
    `docs/sandbox-process-contract.md:15`, which stays.
  - Free the lock at once when a caller leaves, and re-send the largest
    remaining reservation when the reply comes after a later write. The
    finding check proposed it with option A. It fails the goal, because it
    does not close the case of a write with no reply. It also reverses the
    rule of commit `35997e2` that later writes wait for an earlier reply.
- **Wider fix:** C. Boat then enforces the rule where it applies each write,
  for every write order and every process. B is the nearest wider fix that
  needs no provider change.
- **Previous examples:**
  - Commit `b46443c` protects sandbox and terminal creation when a caller
    loses the provider reply.
  - Commit `35997e2` fixed the case of this problem where a caller leaves
    before the reply.
- **Related:**
  - `plans/follow-ups/boat-clock-ahead-shortens-reservations.md`: the same
    code, `deadline_reservations.rs`. Option B here also repairs a shortening
    by a clock difference within one interval. That item prevents the
    shortening. Neither item waits for the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    code, the reservation in `access_gate.rs`. If the user chooses option B
    here and option C there, design the two changes together.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    files. Its option B changes the `control_result` calls of the two write
    paths, at `access_gate.rs:76` and `resumable.rs:70`. The changes do not
    conflict.
  - `plans/follow-ups/boat-read-only-exec-extends-deadline.md`: a weaker link,
    the same reservation writes of the Boat access gate. Its option A sends no
    write for read-only exec. The changes do not conflict.
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md` and
    `plans/follow-ups/instabox-port-publish-has-no-precondition.md`: the same
    class on InstaBox. An earlier port rotation that InstaBox applies after a
    later rotation revokes the newer token. The wider fix there is also a
    rule at the provider, as option C here is. The adapters share no code for
    it. Neither item waits for the other.
- **Recommendation:** A. It closes the rest with work only when a write has
  no reply, so normal calls send no extra provider request. C best protects
  the codebase, because Boat then enforces the rule for every write order and
  every process.
- **Action:** ask the user, because A and B add provider writes outside every
  call budget that no requirement covers, and C needs a change at Boat.
