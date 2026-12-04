# Boat runtime requests inherit the control read timer

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a problem outside
  the scope that the check of finding 7 found. The checks of findings 69 and
  104 in review round 2 found it again.
- **Location:** `crates/sandbox-boat/src/transport/http.rs:63`,
  `crates/sandbox-boat/src/transport/settings.rs:24`,
  `crates/sandbox-boat/src/transport/runtime.rs:39-73` (`runtime_response`),
  `crates/sandbox-boat/src/runtime/client.rs:34-57` (`command`), and
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:133`.
- **Reason:** The Boat transport is outside the diff of the branch that found
  the cause, and the defect needs a helper that stays quiet for more than
  30 seconds.

- **Terms:**
  - **Control request:** an HTTPS request for sandbox or account state.
  - **Runtime request:** an HTTPS request that runs a helper command,
    attaches to its output, or moves a file.
  - **Read timer:** the reqwest `read_timeout`. It limits each wait for
    response bytes, and it resets after each read.
- **Background:**
  - The Boat client sets a read timeout of 30 seconds and a request timeout
    of 60 seconds by default (`settings.rs:24`), and it builds one reqwest
    client with them (`http.rs:63`).
  - Runtime requests use the same client. `runtime_response` overrides only
    the whole-request timeout, up to 3,610 seconds (`runtime.rs:39-73`).
  - reqwest 0.13.5 documents `RequestBuilder::timeout` as an override of the
    client's request timeout only. It documents `read_timeout` as a timeout
    that "applies to each read operation, and resets after a successful
    read". So each Boat runtime request keeps the 30-second read timer, also
    while it waits for the response head.
  - A Boat helper runs as `POST /commands` with `stream: false`
    (`client.rs:34-57`), so its reply comes only when the command ends. A
    trusted helper call has at most 300 seconds (`attempt.rs:133`). A file
    helper can hash or copy up to 256 MiB before it replies.
  - When the read timer ends the wait, `runtime_response` returns
    `Error::DeliveryAmbiguous`. A writer reply that the timer cuts then goes
    to `reconcile`, which can end in `FileWriteUnconfirmed`.
  - Boat attach streams send heartbeats, so the read timer can still end a
    dead attach early. No doc gives the heartbeat interval: only
    `docs/boat-runtime.md:33` and `crates/sandbox-boat/src/process/framing.rs:36`
    name heartbeats.
  - No doc in this repository says whether Boat can keep a quiet synchronous
    command alive with keepalive bytes.
  - The InstaBox adapter had the same cause. Review round 2 of branch
    `calummoore/instabox-runtime-base-ip5a` fixed it there, in commit
    `f8f7956`:
    - runtime requests use their own client, `runtime_client`, without the
      control read timer
      (`crates/sandbox-instabox/src/transport/http.rs:53` and `:87-91`)
    - each runtime request keeps its own timeout
    - a body stall limit of 35 seconds, `BODY_STALL`, still ends a dead
      stream early
      (`crates/sandbox-instabox/src/transport/runtime_response.rs:17`, used at
      `:32` and `:73`)
    - a synchronous exec asks InstaBox for keepalive bytes with the header
      `X-Instabox-Exec-Keepalive`
      (`crates/sandbox-instabox/src/transport/runtime.rs:185`), so a quiet
      helper does not trip that stall limit
    - the tests
      `quiet_runtime_exec_waits_for_reply_headers_past_the_control_read_timeout`
      and `stalled_sse_body_uses_the_runtime_stall_limit_after_receiving_data`
      (`crates/sandbox-instabox/tests/instabox_control/runtime_http_timing_tests.rs:23`
      and `:110`) cover it.
- **Problem:** Each Boat runtime request inherits the 30-second control read
  timer. A helper that works quietly for more than 30 seconds before its
  reply fails, although its 300-second budget allows it.
- **Impact if no action:** A large Boat file read or write can fail with an
  unavailable error, or end in `FileWriteUnconfirmed` when the timer cuts a
  writer reply. It also caps any Boat reconcile limit at 30 seconds.
- **Root question:** How does each Boat runtime request stay connected
  through a valid quiet period for its whole budget, while control requests
  keep their read bound?
- **Options:**
  - **A.** Build a dedicated Boat runtime client with the same HTTPS, origin,
    root, redirect, and replay rules, and with no client read timer. Bound
    each runtime request by its own timeout. Keep a body stall timer of
    30 seconds for attach streams, the read timer that they have today, so
    that attach behaviour does not change while the heartbeat interval stays
    unknown. Effort: Medium.
    - A synchronous Boat helper sends no bytes until it ends, so its reply
      gets no stall timer before the response head, only its own timeout.
    - Tests: a response head that comes after the control read limit, and a
      stalled attach body, beside
      `attach_can_outlive_the_control_whole_request_budget_with_verified_tls`
      (`crates/sandbox-boat/tests/boat_control/runtime_transport_tests.rs:22`).
      Keep the two control read-timeout tests green:
      `response_bytes_and_body_deadlines_fail_without_replaying_mutations`
      (`crates/sandbox-boat/tests/boat_control/transport_tests.rs:180`) and
      `scaffolding_timeouts_are_retryable_for_reads_and_ambiguous_for_mutations`
      (`crates/sandbox-boat/tests/boat_control/scaffolding_fault_tests.rs:84`).
    - Cost: two connection pools in the Boat transport.
  - **B.** Keep one client, and move the control read timers into the control
    transport. Effort: Medium.
    - Cost: new timer code around control headers and body chunks.
  - **C.** Run synchronous helpers as streaming commands, so that output or
    heartbeats keep bytes flowing. Effort: Large.
    - Cost: it changes the reply path of every Boat helper and of the Boat
      fake, and no doc confirms that Boat sends heartbeats on a streaming
      command that prints nothing.
- **Left out:**
  - A longer shared read timeout. The settings keep it at or under the
    request timeout of 60 seconds, so it fails the 300-second goal, and it
    weakens the control bound.
  - A retry of a helper command. A retry can run a helper twice.
  - TCP keepalive alone. It does not reset the reqwest read timer.
  - A shorter helper budget. It fails the 300-second goal.
- **Wider fix:** A. When each client owns its timing policy, no runtime
  request can inherit a control timer.
- **Previous examples:** The InstaBox fix of review round 2 of branch
  `calummoore/instabox-runtime-base-ip5a`, commit `f8f7956`
  (`crates/sandbox-instabox/src/transport/http.rs:87-91`).
- **Related:**
  - `plans/follow-ups/reconcile-limits-too-short.md`: the Boat
    read timer cuts any Boat reconcile limit above 30 seconds, so that part of
    its option B waits for this item. Neither item waits for the other
    otherwise.
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: the same
    Boat transport, `runtime_response`. That item adds typed refusals to its
    status mapping, and A here changes its client. The changes do not
    conflict.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: a weaker link,
    the same transport function, `runtime_response`
    (`crates/sandbox-boat/src/transport/runtime.rs:66-71`). Its option A adds
    typed start refusals to the status mapping, and A here changes the
    client. The changes do not conflict.
  - `plans/follow-ups/instabox-quiet-stream-needs-provider-keepalive.md`: the
    same code. That item records that the InstaBox stall limit, `BODY_STALL`,
    which this item names as the model fix, depends on provider pings for a
    quiet streamed exec. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same Boat attach path. The read timer of this item ends a Boat
    image phase that is silent for more than 30 seconds, so the silent-phase
    test of option B there needs heartbeats in the fake reply. Neither item
    waits for the other.
- **Recommendation:** A. It removes the inherited control timer from every
  Boat runtime request, as the InstaBox fix does, and it keeps early stall
  detection on attach streams.
- **Action:** fix after merge, apply A, because the Boat transport is outside
  the diff of the branch that found the cause, and the defect is a Rare bug
  of Medium severity.
