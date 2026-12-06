# Quiet InstaBox streams depend on provider pings

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, a problem
  outside the scope that the finding check of finding 9 found. Regraded the
  same day after a fresh check of the item.
- **Location:** `crates/sandbox-instabox/src/transport/runtime_response.rs:17`
  (`BODY_STALL`) and `:29-39` (`byte_stream`),
  `crates/sandbox-instabox/tests/instabox_control/support/runtime_frames.rs:130-132`,
  `crates/sandbox-instabox/tests/instabox_control/runtime_http_timing_tests.rs:110`
  (`stalled_sse_body_uses_the_runtime_stall_limit_after_receiving_data`),
  `crates/sandbox-instabox/README.md:307-309`, and `docs/instabox-runtime.md`,
  section Processes And Files.
- **Reason:** The stall limit, the fake server, and the doc are the same on
  the primary branch, and the live InstaBox tests that passed on
  4 December 2026 have no case for a quiet stream.

- **Terms:**
  - **Streamed exec:** an InstaBox exec with `Accept: text/event-stream`.
    InstaBox sends the command output as server-sent events. In the adapter,
    only `Attempt::attach` uses it.
  - **Body stall limit:** `BODY_STALL`, 35 seconds. `byte_stream` ends a
    stream with an error when no body bytes arrive for that long.
  - **SSE comment:** a server-sent events line that starts with `:`. The SSE
    parser of the adapter skips it
    (`crates/sandbox-instabox/src/process/sse.rs:48`).
- **Background:**
  - `byte_stream` (`runtime_response.rs:29-39`) waits at most 35 seconds for
    each body chunk (`:17`). After a stall it ends the stream with
    `DeliveryAmbiguous`, and the process reader then reports
    `TransportFailure`.
  - The test `stalled_sse_body_uses_the_runtime_stall_limit_after_receiving_data`
    (`runtime_http_timing_tests.rs:110`) pins the limit. A stream that gets
    one `: ping` and then nothing is still pending at 34 seconds and fails
    after 35.
  - `Attempt::attach` (`crates/sandbox-instabox/src/trusted_runtime/attempt.rs:129-144`)
    runs the attach helper as a streamed exec. The helper prints a frame
    only when the event log grows or when its window ends. So while the
    workload is silent, only InstaBox can send bytes on the stream.
  - The InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`, read on
    4 December 2026) says under the exec route that streamed output comes as
    server-sent events, with "a `: ping` comment every 15 s while the command
    is quiet". That gives two pings in each 35-second window. So the adapter
    works as long as InstaBox keeps its own document.
  - The non-streaming exec has the same 35-second stall limit. It sends
    `X-Instabox-Exec-Keepalive: 1`
    (`crates/sandbox-instabox/src/transport/runtime.rs:185`), and the same
    OpenAPI document says that InstaBox then sends a newline every 15
    seconds. Every scrub step and every trusted helper exec relies on these
    bytes.
  - `crates/sandbox-instabox/README.md:307-309` says that the runtime client
    "has no control read timeout, so a quiet helper can use its whole request
    budget. A non-streaming exec asks InstaBox for keepalive bytes while it
    waits." For a streamed exec, the first sentence holds only with the
    pings. No doc of this repository names that dependency.
  - The fake server sends no periodic ping. It sends one `: ping` only in the
    `AfterExit` fault case (`runtime_frames.rs:130-132`), and one TLS test
    sends a ping by hand. So no test covers a quiet stream of more than 35
    seconds. A test of a silent image phase therefore holds the attach reply
    before its headers (`stream_headers_hold` in
    `crates/sandbox-instabox/tests/instabox_control/support/runtime_state.rs`),
    which proves only the deadline and the idle timeout of the request.
  - `docs/sandbox-process-contract.md:62-64` says that the idle timer resets
    only on fresh stdout or stderr, "never start, keep-alive, exit, or delayed
    consumer delivery". So a ping must not count as output.
  - The live InstaBox tests in `crates/sandbox-instabox/tests/live_instabox/`
    passed on 4 December 2026. None of them runs a streamed exec that stays
    quiet for more than 35 seconds.
- **Problem:** No test covers a quiet streamed exec of more than 35 seconds,
  because the fake server never sends the documented pings. No doc records
  that quiet streams depend on those pings, and the README sentence on a
  quiet helper does not name the dependency.
- **Impact if no action:** A change that breaks quiet streams, such as a
  stall limit under 15 seconds, passes every test. A reader of the README
  cannot see that a silent process lives on provider pings.
- **Root question:** How do the tests and the docs show that a quiet InstaBox
  stream stays open for its whole budget?
- **Options:**
  - **A.** Check the pings live with a new live test. Effort: Small.
    - Add the test `live_instabox_quiet_stream_outlives_the_stall_limit` to
      `crates/sandbox-instabox/tests/live_instabox/process_file_tests.rs`.
      The `live_instabox` target compiles only with the `live-instabox`
      feature (`#![cfg(feature = "live-instabox")]` in
      `crates/sandbox-instabox/tests/live_instabox.rs`). Give the test
      `#[ignore = "requires INSTABOX_API_KEY and incurs live provider usage"]`,
      as each other test there has, and run it through `run_live`.
    - The test creates an `IdleAutoPause` sandbox and calls
      `SandboxProcesses::stream_process` with `sh -c 'sleep 40; printf done'`
      and an `idle_timeout` of 60 seconds. It requires exit code 0 and the
      stdout `done`, and it prints the elapsed time.
    - Run it with `INSTABOX_API_KEY=... cargo test --locked -p
      sandbox-instabox --features live-instabox --test live_instabox
      live_instabox_quiet_stream_outlives_the_stall_limit -- --ignored
      --nocapture`. Update the test count in
      `crates/sandbox-instabox/README.md`, which says "Each of its 13 tests
      is also ignored" and "The general command runs 12 tests".
    - Cost: it needs the `instabox` secret, and it can cost money. It shows
      the provider behaviour of one day only. The adapter hides the pings,
      so the test proves only that the stream survives, not the ping
      interval.
  - **B.** Emulate the documented pings in the fake server, and record the
    dependency. Effort: Small.
    - A quiet streaming reply of the fake server sends `: ping` every 15
      seconds.
    - A TLS test keeps a silent image phase or process quiet for more than 35
      seconds and then lets it complete.
    - `docs/instabox-runtime.md`, section Processes And Files, says that a
      streamed exec ends after 35 seconds without bytes and that the adapter
      relies on the documented ping every 15 seconds.
      `crates/sandbox-instabox/README.md:307-309` says the same for a streamed
      exec.
    - Cost: the test checks the adapter against the provider document, not
      against InstaBox. On a paused clock, it needs a clock keeper that lives
      as long as the stream, as
      `plans/follow-ups/instabox-tls-tests-read-wall-time.md` describes.
  - **C.** Send a heartbeat frame from the shared attach helper. Effort:
    Medium.
    - While the event log does not grow, `attach` in
      `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py`
      prints a heartbeat frame at least every 15 seconds. `attach::Decoder`
      in `crates/sandbox-runtime-assets/src/trusted_runtime/attach.rs` accepts
      it and gives no data, and the reader does not count it as output.
    - The frame rules in the `attach::Decoder` bullet of
      `crates/sandbox-runtime-assets/README.md`, such as "After one terminal
      frame, it accepts no more", gain the new frame.
    - Cost: a new frame kind in the shared attach wire, with its Python and
      Rust sides in one commit. It removes the dependency only for streamed
      exec. Each non-streaming exec still lives on the keepalive bytes.
- **Left out:**
  - Raise or remove the stall limit for streams. It fails the goal of ending
    a dead connection early. A lost connection would then hold a stream for
    up to its 540-second attach window.
- **Wider fix:** None. No adapter-side option removes every provider
  dependency, because each non-streaming exec, every scrub step included,
  lives on the documented keepalive bytes. B records the dependency, and A
  checks it.
- **Previous examples:** The non-streaming exec already asks InstaBox for
  keepalive bytes with `X-Instabox-Exec-Keepalive`, so that a quiet helper
  does not trip the same stall limit.
- **Related:**
  - `plans/follow-ups/instabox-tls-tests-read-wall-time.md`: a test of a quiet
    stream past 35 seconds needs virtual time with a keeper that lives as
    long as the stream. Option C there must provide that keeper, and option B
    here needs it. Neither item waits for the other.
  - `plans/follow-ups/boat-runtime-requests-inherit-control-read-timer.md`:
    the same code. That item names `BODY_STALL` and the keepalive header as
    the InstaBox fix of the same kind of timer problem in Boat. Neither item
    waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: the same dependency for
    the other exec form. An InstaBox reconcile limit above 35 seconds depends
    on the keepalive bytes of a non-streaming exec. Neither item waits for
    the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: the same
    silent InstaBox image phase and the same test,
    `image_setup_accepts_a_silent_attach_until_just_before_its_deadline`.
    That test holds the reply before its headers, so it never meets the
    35-second stall limit. A test of a phase that is silent after its headers
    needs the pings of option B here. Neither item waits for the other.
- **Recommendation:** B. It closes the test gap and the doc gap at a small
  cost. Add the live test of A too, and run it once, because only a live
  run shows that InstaBox sends the pings.
- **Action:** fix after merge, apply B, because the fake server and the docs
  are the same on the primary branch, and the code needs no change while
  InstaBox keeps its documented pings.
