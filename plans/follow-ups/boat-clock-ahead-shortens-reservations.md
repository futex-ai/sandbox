# Adapter clock ahead of Boat shortens reservations

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a new problem that the
  finding check of final review round 2 finding 302 found. Option B here is
  option E of that check, which the call of 2026-11-30 chose.
- **Location:** `crates/sandbox-boat/src/backend/deadline_reservations.rs:72-116`,
  `crates/sandbox-boat/src/backend/access_gate.rs:74-86`,
  `crates/sandbox-boat/src/backend/resumable.rs:63-87`,
  `docs/boat-runtime.md:123-131`.
- **Reason:** The shortening needs two adapter processes on one sandbox and an
  adapter clock that runs ahead of Boat's, so this Medium and Rare product bug
  waits until after the merge.

- **Terms:**
  - **`archiveAfter`:** Boat's timestamp, in Boat's clock, for the next
    scheduled stop of the sandbox.
  - **Reservation:** the time that a Boat sandbox must stay running for a
    stream, a maintenance helper, or an ordinary call. The adapter sends it
    as `ttlSeconds`.
  - **Clock difference:** how far the wall clock of the adapter host,
    `Utc::now()`, runs ahead of or behind Boat's clock.
- **Background:**
  - `docs/boat-runtime.md:123-127` says that each `PATCH ttlSeconds`
    reserves at least the idle timeout, the remaining time reserved by this
    process, and the remaining time from Boat's `archiveAfter`, capped at
    Boat's maximum TTL of 30 days. The `archiveAfter` term keeps a deadline
    that another adapter process reserved, for example for a stream.
  - `remaining_archive_time` (`deadline_reservations.rs:109-116`) subtracts
    the adapter's `Utc::now()` from `archiveAfter`. `reserve` uses the result
    as its observed term (`deadline_reservations.rs:78`). `confirm` stores it
    after a write reply (`deadline_reservations.rs:102-106`).
  - When the adapter clock runs ahead of Boat's, `remaining_archive_time`
    returns the true time left minus the clock difference.
  - Commit `35997e2` capped the result at Boat's maximum TTL of 2,592,000
    seconds (`deadline_reservations.rs:115`). That fixed the opposite
    direction, where an adapter clock behind Boat's turned a legal 30-day
    deadline into a TTL above the maximum.
  - Boat sets `archiveAfter` to its apply time plus `ttlSeconds`. Boat's
    auto-stop page, <https://docs.boat.dev/long-running-tasks/auto-stop.md>,
    which `docs/boat-adapter.md:109` links, says that a new TTL gives a
    deadline of now plus the TTL, and that each resume sets the deadline to
    the resume time plus the TTL. A live check of 2026-11-28 matched it.
    After `PATCH {"ttlSeconds":600}`, `archiveAfter` was the PATCH time plus
    600 seconds. So `archiveAfter` minus `ttlSeconds` in a PATCH or resume
    reply dates that write in Boat's clock, within one round trip.
  - The fake server already has a clock with a difference: `deadline_clock`
    (`crates/sandbox-boat/tests/boat_control/support/state.rs:35`). The cap
    test `access_caps_a_deadline_remembered_from_a_write_reply` sets it 5
    seconds ahead (`crates/sandbox-boat/tests/boat_control/access_gate_ttl_tests.rs:26-28`).
  - `BoatHttpResponse` keeps only the status, the body, and `Retry-After`
    (`crates/sandbox-boat/src/transport/http.rs:15-24`), so the adapter drops
    Boat's HTTP `Date` header today.
- **Problem:** When the adapter clock runs ahead of Boat's,
  `remaining_archive_time` returns less than the true time left. A write of
  this process can then shorten, by the clock difference, a longer deadline
  that another adapter process reserved.
- **Impact if no action:** Boat can stop the sandbox up to the clock
  difference before the end of another process's stream reservation, against
  the rule in `docs/boat-runtime.md:123-127`.
- **Root question:** How does the adapter keep a deadline that another process
  reserved when its own clock runs ahead of Boat's?
- **Options:**
  - **A.** Change nothing, and rely on the clock synchronization of the
    adapter hosts. The shortening equals the clock difference. Effort:
    Small.
  - **B.** Measure Boat's clock difference from the write replies of this
    process. `archiveAfter` minus `ttlSeconds` in a PATCH or resume reply
    dates the write in Boat's clock. Convert later `archiveAfter` values with
    that difference, and keep the cap at the maximum TTL for the error that
    stays. This also fixes the opposite direction. Effort: Medium. Costs: one
    clock difference for each API base in the reservation registry, and no
    help before the first write of the process. The tests can use the
    existing `deadline_clock` of the fake server.
  - **C.** Measure the clock difference from the HTTP `Date` header of each
    Boat reply. Effort: Medium. Costs: `BoatHttpResponse` must keep the
    header. The header has whole-second resolution, so the error is up to one
    second plus the round trip. It helps from the first reply, also before
    the first write.
  - **D.** Use a remaining duration that Boat measures. Effort: Large. It
    needs a new time-left value from Boat, and Boat reports none today.
- **Left out:**
  - Ignore `archiveAfter`. It can shorten a reservation that another adapter
    process made.
  - Add a fixed margin to the time left. Each write then reads the margin
    back from `archiveAfter` and adds it again, so the deadline grows with
    every call, and a busy sandbox outlives its idle timeout by many margins.
- **Wider fix:** D. A duration that Boat measures has no clock difference, so
  it removes the cause from every conversion. Its only error is the transit
  time of the reply, which makes the adapter reserve slightly more, not less.
  It needs a change at Boat. B is the nearest wider fix that needs no
  provider change, and it removes most of the clock difference in both
  directions.
- **Previous examples:** Commit `35997e2` fixed the opposite direction with a
  cap in the same function.
- **Related:**
  - `plans/follow-ups/boat-late-deadline-write-shortens-reservation.md`: the
    same code. Its option B, a keeper that renews long reservations, would
    repair this shortening within one interval in the process that holds the
    reservation. This item prevents the shortening. Neither item waits for
    the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: the same
    file, `crates/sandbox-boat/src/backend/access_gate.rs`, and the same
    reservation rule, `docs/boat-runtime.md:121-131`. Its option C changes
    what each gated call reserves. Option B here changes how the adapter
    reads `archiveAfter`. The fixes do not conflict.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    files. Its option B changes the `control_result` calls at
    `access_gate.rs:76` and `resumable.rs:70`, whose replies option B here
    reads. The changes do not conflict.
  - `plans/follow-ups/boat-read-only-exec-extends-deadline.md`: a weaker link,
    the same reservation writes of the Boat access gate. Its option A sends no
    write for read-only exec. The changes do not conflict.
- **Recommendation:** B. It uses data that Boat already sends, and it needs no
  provider change. D best protects the codebase, because a duration that
  Boat measures has no clock difference, but Boat must add it.
- **Action:** fix after merge, apply B, because the failure needs two adapter
  processes on one sandbox and a clock that runs ahead of Boat's.
