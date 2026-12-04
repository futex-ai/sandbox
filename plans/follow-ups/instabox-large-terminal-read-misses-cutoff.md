# Large InstaBox terminal reads miss their cutoff

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 2: a problem
  outside the scope that the check of finding 8 found. The options keep the
  letters that the fix round of that review gave them, so they are not in
  effort order.
- **Location:** `crates/sandbox-instabox/src/terminal/output.rs`
  (`READ_ALLOWANCE`, `HELPER_RETURN_RESERVE`, and `read`),
  `crates/sandbox-instabox/src/terminal/transcript.rs` (`read`,
  `read_range`, and `download`),
  `crates/sandbox-instabox/src/terminal/attempt.rs` (`execution_cutoff` and
  `bounded`), `crates/sandbox-instabox/src/files/validation.rs:6-27`
  (`validate`), `crates/sandbox-runtime-assets/src/trusted_runtime/staged.rs:9`
  (`CHUNK_BYTES`), `crates/sandbox-interface/src/constants.rs:26`
  (`FILE_TRANSFER_MAX_BYTES`),
  `crates/sandbox-interface/src/backend_terminal.rs:37-54`
  (`BackendOutputRequest`), `docs/sandbox-terminal-screen-contract.md`, and
  the Terminals section of `docs/instabox-terminals-images-and-screens.md`.
- **Reason:** The base branch had the same fixed allowance with less time,
  and the recommended option adds a behaviour at the boundary that the user
  must review.

- **Terms:**
  - **Chunk:** one staged file of at most 4 MiB (`CHUNK_BYTES`). The read
    helper exports the selected range into chunks, and the adapter
    downloads each chunk with one request.
  - **Completion deadline and execution cutoff:** the completion deadline is
    the time by which a terminal call returns. The execution cutoff is
    6 seconds earlier (`TERMINATION_RESERVE`). A helper reply or a chunk
    download that is not complete at the cutoff fails the read with
    `BackendUnavailable`.
  - **Read allowance:** `READ_ALLOWANCE`, 20 seconds, the time of an output
    read after its wait. Less the 100 milliseconds of
    `HELPER_RETURN_RESERVE`, the completion deadline is the wait end plus
    19.9 seconds.
- **Background:**
  - A terminal read (`BackendOutputRequest`) names an offset and
    `max_bytes`. The interface documents `max_bytes` as "Maximum bytes to
    ingest in this call"
    (`crates/sandbox-interface/src/backend_terminal.rs:48-49`). InstaBox
    accepts up to `FILE_TRANSFER_MAX_BYTES`, 256 MiB
    (`validation::validate`, called from `output::read`). A transcript can
    also hold up to 256 MiB.
  - In one helper exec, the read checks the terminal record and exports the
    selected range into chunks. The adapter then downloads the chunks one
    after the other (`download` in
    `crates/sandbox-instabox/src/terminal/transcript.rs`). Each download runs
    under `bounded(cutoff, ...)`. A range of 256 MiB has 64 chunks.
  - The execution cutoff of a read is the wait end plus 13.9 seconds:
    19.9 seconds less the 6-second `TERMINATION_RESERVE`. The helper reply
    and every chunk download must be complete before it.
  - A design call of 5 December 2026, on branch
    `calummoore/instabox-terminal-budgets-8jhk`, sized the read allowance
    (the comment above `READ_ALLOWANCE` in
    `crates/sandbox-instabox/src/terminal/output.rs`):
    - 6 seconds for the bootstrap exec, 3 seconds for the read helper,
      6 seconds for the cleanup reserve, and 5 seconds for chunk downloads
      and margin.
    - So a read without a wait leaves its downloads about 5 seconds.
    - With a wait of 6 seconds or more, the bootstrap exec runs inside the
      wait. Its helper reply comes about 3 seconds after the wait end, so
      the downloads have about 10.9 seconds.
  - The export of a large range also takes time inside the helper exec,
    before the reply.
  - Before that design call, the base branch had the same fixed allowance
    with less time: `READ_ALLOWANCE` was 5 seconds, and the cutoff was the
    wait end plus 1.9 seconds.
  - No test reads a terminal range of more than one chunk at provider exec
    latency. `terminal_operations_succeed_at_assumed_exec_latency`
    (`crates/sandbox-instabox/tests/instabox_control/terminal_budget_tests.rs`)
    reads 6 bytes. The live terminal reads select at most one chunk of a
    short transcript. The live file test downloads a file of 5 MiB and
    17 bytes in two chunks, but the live output gives no time for each
    request. So nobody knows the time of one chunk download on InstaBox.
  - What the contract says about a shorter range:
    - `docs/sandbox-terminal-screen-contract.md` sets no rule on the size of
      the range that one read returns. It neither requires the whole range
      nor allows a shorter one. Its bounds limit the long poll to 30 seconds
      and the transcript limit to 256 MiB.
    - The interface makes `max_bytes` an upper bound. The result fields
      `next_offset` and `total_size` show the bytes that remain
      (`crates/sandbox-interface/src/backend_terminal.rs:57-71`). The shared
      conformance check accepts a `next_offset` below `total_size`
      (`crates/sandbox-interface/src/conformance_terminals.rs:99-101`).
    - The Terminals section of
      `docs/instabox-terminals-images-and-screens.md` says that one exec
      "exports the requested range". It also says that the state, the size,
      and the bytes of one read come from one check of the terminal.
- **Problem:** A read of a large range must finish up to 64 chunk downloads
  of 4 MiB before its cutoff, and a read without a wait leaves them about
  5 seconds. When they do not fit, the read fails with `BackendUnavailable`,
  and a retry of the same request meets the same window.
- **Impact if no action:** A caller that reads a large backlog of terminal
  output with a large `max_bytes` cannot read it at all, although the bytes
  are ready. The caller must guess a smaller `max_bytes`.
- **Root question:** How does a terminal read with a large `max_bytes` return
  ready bytes, whatever time InstaBox takes for each chunk download?
- **Options:**
  - **A.** Size the read allowance by the requested range, with a cap.
    Effort: Medium.
    - Add a download time for each chunk of `max_bytes` to the completion
      deadline: the chunk count times a measured download time, up to a cap.
    - It needs a measured chunk download time from a paid live run, for
      example with option A of
      `plans/follow-ups/instabox-live-harness-lacks-request-times.md`.
    - It changes the read budget that the Terminals section of
      `docs/instabox-terminals-images-and-screens.md` states: "an output
      read has the wait plus 20 seconds".
    - Cost: a large read holds the caller longer, and a read above the cap
      still fails.
  - **B.** Return a shorter range that fits the window. Effort: Medium.
    - The adapter asks the helper for fewer bytes than `max_bytes`: at most
      the chunks that it can download before the cutoff, from the time left
      and a download allowance for each chunk, and at least one chunk. The
      read returns that range, with `next_offset` after its last byte and the
      `total_size` of the same check. The caller reads the rest with its
      next call.
    - A simpler variant caps each read at a fixed number of chunks. Both
      forms need a measured download time to size the allowance or the cap.
    - Do not return only the chunks that arrived before the cutoff. The
      present export format cannot do that: `ReadResult::finish` accepts only
      the whole selected length with one SHA-256 digest of the whole range
      (`crates/sandbox-runtime-assets/src/trusted_runtime/staged.rs:103-112`).
      That form needs a digest for each chunk. It changes an export header
      that Boat and the file reads share, which makes it Large.
    - The shared contract text needs no change. The InstaBox Terminals
      section needs a sentence on the shorter range, because it says that
      one exec exports the requested range.
    - Cost: a new behaviour at the boundary: a read can return fewer bytes
      than are ready. A caller that expects the whole range must read again
      from `next_offset`, which the cursor fields already allow. A read
      still fails when one chunk does not fit in the window.
  - **C.** Measure first, then choose A or B. Effort: Small.
    - Add an ignored live test with the `live-instabox` feature that writes
      several MiB of terminal output and reads it in one call. Time its
      chunk downloads, for example with option A of
      `plans/follow-ups/instabox-live-harness-lacks-request-times.md`.
    - If 64 downloads fit in the window, change nothing.
    - Cost: it needs `INSTABOX_API_KEY` and a paid run, and it fixes nothing
      by itself.
- **Left out:**
  - Download the chunks in parallel. It shortens the downloads, but it
    bounds nothing: a large enough range still misses the cutoff. Each
    parallel download also takes a slot of the shared exec pool, which holds
    32 requests on the Free plan.
  - A lower InstaBox limit for `max_bytes`, with a rejection above it. It
    adds a new rejection, and it fails a request that the shared 256 MiB
    ceiling accepts. B serves the same request with a shorter range.
  - Stream the range over a streamed exec, with no chunks, as option F of
    `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
    proposes. It removes the request of each chunk, but not the bound:
    256 MiB must still arrive before the cutoff. It is also Large.
  - Change nothing. C covers it, when its measurement shows that the
    downloads fit.
- **Wider fix:** B. It keeps every read inside its budget, and each call
  makes progress through `next_offset` while one chunk fits the window.
- **Previous examples:**
  - The InstaBox base branch had the same shape with a 5-second allowance.
  - Boat downloads every chunk of a terminal read within the time left of
    its attempt (`read_verified_chunks`,
    `crates/sandbox-boat/src/trusted_runtime/staged.rs:19-40`, called from
    `crates/sandbox-boat/src/runtime/configured/terminals/transcript.rs:67`).
    The Boat read allowance is 5 seconds
    (`crates/sandbox-boat/src/backend/terminal_output.rs:20`).
- **Related:**
  - `plans/follow-ups/instabox-exec-reply-cut-at-execution-cutoff.md`: the
    same read window. Option B there moves the chunk downloads from the
    execution cutoff to a later reply limit, which gives them more time, but
    still a fixed time. B here returns a shorter range when that limit ends,
    whichever limit applies. Neither item waits for the other.
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: the
    measurement that each option here needs. Option A there prints the time
    of each chunk download. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: the same read
    window. Its option B moves the completion deadline of a call on a
    suspended machine later. If both items land, the two extensions add up
    for a large read on a suspended machine. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-terminal-read-waits-on-missing-transcript.md`:
    a weaker link, the same helper function, `terminal_identity`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:180-204`).
    That item changes how the wait of a read judges a missing transcript,
    and B here bounds the export of the same function. The changes do not
    conflict. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    a weaker link, a shared approach. Option F there streams verified bytes
    with no chunks, which would also remove the chunk downloads of a
    terminal read. The race of that item does not reach an InstaBox terminal
    read, because that read publishes no `finished` marker. Left out here
    says why F alone does not bound a large read. Neither item waits for the
    other.
- **Recommendation:** B. It keeps the read budget, and each call returns the
  bytes that fit, so a retry makes progress while one chunk fits the window.
  A lengthens every large read and still fails above its cap, and C fixes
  nothing by itself.
- **Action:** ask the user, because B adds a behaviour at the boundary that
  no protocol doc states: a read that returns fewer bytes than are ready.
  `docs/sandbox-terminal-screen-contract.md` neither requires the whole
  range nor allows a shorter one, and the InstaBox Terminals section says
  that one exec exports the requested range.
