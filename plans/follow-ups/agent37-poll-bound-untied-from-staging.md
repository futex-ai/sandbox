# Agent37 poll bound and staging queue are untied

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 1. The check of
  finding 106 found it as a new problem.
- **Location:** `docs/sandbox-process-contract.md:65-68`,
  `crates/sandbox-agent37/src/process/batch.rs:95-104`,
  `crates/sandbox-agent37/src/process/stream.rs:18-19`,
  `crates/sandbox-agent37/src/runtime/session.rs:27`,
  `crates/sandbox-agent37/src/runtime/session.rs:91-108`,
  `crates/sandbox-agent37/src/runtime/helpers/reader.py:6-7`,
  `crates/sandbox-agent37/src/runtime/helpers/reader.py:19-26`.
- **Reason:** The fault is latent, because the reader helper never sends
  more than 16 complete frames in one reply.

- **Terms:**
  - **Poll:** one exec of the reader helper that returns the next bounded
    part of the framed output of a detached process.
  - **Staging queue:** the queue of at most 32 decoded events between the
    decoder and the 16-event consumer queue.
  - **HTTPS fixture:** the local TLS fake server of
    `crates/sandbox-agent37/tests/agent37_control/`. The production HTTPS
    clients send real requests to it, and it answers each poll with a
    scripted reply.
- **Background:**
  - `docs/sandbox-process-contract.md:65-68`, section "Streaming Events And
    Completion", says: "The provider reader stages at most 32 decoded events
    separately from the 16-event consumer queue; when staging is full it
    reports `ConsumerBackpressure`, so slow consumers cannot postpone timeout
    or cleanup."
  - The Agent37 stream makes the two queues with `mpsc::channel(16)` and
    `mpsc::channel(32)` (`crates/sandbox-agent37/src/process/stream.rs:18-19`).
  - The decoder reserves a staging slot for every event of a poll before it
    sends any of them (`crates/sandbox-agent37/src/process/batch.rs:95-104`).
    When `try_reserve` fails, it reports `ConsumerBackpressure`.
  - So a poll with more than 32 events reports `ConsumerBackpressure` also
    to a consumer that keeps up.
  - Only the reader helper prevents that poll. `READ_EVENT_MAX = 16` and
    `READ_MAX = 64 * 1024`
    (`crates/sandbox-agent37/src/runtime/helpers/reader.py:6-7`) bound each
    reply to 16 complete frames and 64 KiB (`event_prefix`, `:19-26`).
  - The adapter sends the poll command with the state root, the attempt ID,
    and the offset only (`Session::poll`,
    `crates/sandbox-agent37/src/runtime/session.rs:91-108`). It checks the
    reply against `POLL_MAX = 64 * 1024` (`session.rs:27`), a Rust copy of
    `READ_MAX` that nothing ties to `reader.py:6`.
  - No check ties `READ_EVENT_MAX` in Python to the staging capacity in
    Rust. The test
    `backpressure_ends_without_waiting_for_consumer_or_killing_decoded_exit`
    (`crates/sandbox-agent37/tests/agent37_control/process_tests.rs:181`)
    expects 49 delivered events: 16 in the consumer queue, 1 in the
    forwarding task, and 32 in staging (`:238`). So a change of the staging
    capacity fails that test, but a change of `READ_EVENT_MAX` fails none.
- **Problem:** The per-poll frame bound lives only in the Python helper, and
  the staging capacity that depends on it lives only in Rust. A change of
  `READ_EVENT_MAX` above 32 makes normal output end in
  `ConsumerBackpressure`, and no test fails.
- **Impact if no action:** A later change of the reader bound can end
  ordinary process streams with backpressure, which kills the process
  best-effort and fails the run.
- **Root question:** How does the adapter keep each poll within the staging
  queue?
- **Options:**
  - **A.** Add a test that reads `READ_EVENT_MAX` from the shipped
    `reader.py` and fails when it is above the staging capacity. Effort:
    Small. The two values stay in two languages.
  - **B.** Let the adapter own the bound. Derive the per-poll frame limit
    in Rust from the staging capacity, which the process contract fixes at
    32, for example as half of it. Pass the limit and `POLL_MAX` to the
    reader helper as arguments of the poll command, and let the HTTPS
    fixture apply the limit from the request. Effort: Medium. It changes
    the arguments of the reader helper and of the poll command, and it adds
    no new build error.
- **Left out:** A decoder that stops a poll at a full staging queue and
  reads the rest later. The reader would then wait for consumer capacity,
  and the process contract requires `ConsumerBackpressure` instead, so that
  a slow consumer cannot postpone timeout or cleanup.
- **Wider fix:** B. One Rust value then sets the bound for the helper, the
  decoder, and the fixture.
- **Previous examples:** None found.
- **Related:** `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`:
  its option B makes the HTTPS fixture refuse a poll reply above the reader
  bounds. If B here lands first, that check reads the Rust value. Neither
  item waits for the other.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: the same
    stream code (`stream.rs:18-19`) and the same backpressure test
    (`process_tests.rs:181`). Neither item waits for the other.
- **Recommendation:** B. A limit that Rust derives from the staging capacity
  cannot drift from it.
- **Action:** fix after merge, apply B, because the fault is latent and the
  fix changes the poll command of every process run.
