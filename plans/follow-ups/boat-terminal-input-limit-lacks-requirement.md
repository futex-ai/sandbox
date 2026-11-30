# Terminal input size limit has no requirement

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-11-30, from the lane branch
  `calummoore/boat-parity-terminals-b25n`, PR #22, review finding 14 of round
  3 and its finding check of 2026-11-29. The lane merged into
  `calummoore/boat-adapter-capability-parity-v3l7`.
- **Location:** `crates/sandbox-boat/src/runtime/configured/terminals.rs:27`,
  `crates/sandbox-boat/src/backend/terminal_operations.rs:30`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:81`,
  `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py:119`,
  `docs/boat-runtime.md:166`, `crates/sandbox-boat/README.md:236`,
  `docs/sandbox-terminal-screen-contract.md:6`.
- **Reason:** The recommended shared limit makes E2B refuse input that it
  accepts today, and the other options add a requirement, so the user must
  choose.

- **Terms:**
  - **Protected chunk:** one private native file upload of at most 4 MiB
    into the controller staging. `CHUNK` in
    `crates/sandbox-boat/src/trusted_runtime/helpers/common.py:20` and
    `CHUNK_BYTES` in `crates/sandbox-boat/src/trusted_runtime/staged.rs:12`
    set the size.
  - **Input helper:** the trusted action `terminal-input`
    (`terminal_control.py:134-157`). It verifies the staged bytes and sends
    them to the root-owned socket of the terminal supervisor.
  - **`InputTooLarge`:** the shared error `Error::InputTooLarge { limit }`
    (`crates/sandbox-interface/src/error.rs:141-146`).
- **Background:**
  - Boat terminal input travels as one protected chunk. Then the input
    helper delivers it to the supervisor. The owner's terminal decision of
    2026-11-28 chose this design: a trusted supervisor over HTTPS, not the
    same supervisor over SSH. That decision covers the transport, not a size
    limit.
  - So the adapter refuses input above 4 MiB with `InputTooLarge` before
    provider access (`terminal_operations.rs:30-34`, `TERMINAL_INPUT_MAX` at
    `runtime/configured/terminals.rs:27`). The input helper and the
    supervisor also refuse a payload above `CHUNK`
    (`terminal_control.py:81`, `:119`).
  - `BackendInputRequest` (`crates/sandbox-interface/src/backend_terminal.rs:75`)
    and the terminal contract state no bound.
  - `docs/boat-runtime.md:166-169` and `crates/sandbox-boat/README.md:236-237`
    describe 4 MiB as the current Boat limit. An orchestrator call of
    2026-11-29 keeps that text until the user decides.
  - E2B sends input of any size in one `SendInput` request
    (`crates/sandbox-e2b/src/backend/terminal_operations.rs:49-73`). Before
    the Boat terminals, no code returned `InputTooLarge`.
  - The nearest precedent is `PROCESS_RUN_MAX_ARGV_BYTES`, 128 KiB
    (`crates/sandbox-interface/src/process_run.rs:10-11`). The process
    contract states it (`docs/sandbox-process-contract.md:9`). Both adapters
    return `CommandTooLarge` from it before provider access.
  - `FILE_TRANSFER_MAX_BYTES`, 256 MiB
    (`crates/sandbox-interface/src/constants.rs:25-26`), bounds one
    regular-file transfer. The terminal contract uses it only for the
    transcript limit. `docs/boat-runtime.md:35-37` keeps the 4 MiB chunk
    internal for files.
  - A review of the plan of this work on 2026-11-28 said: "A new size limit
    is a new rejection, so it needs the owner." No owner answer exists.
  - The deliverable size is fixed. Commit `0481d53` of 2026-11-29 applied
    the socket-deadline change of the finding check.
    - After the header, both socket peers use a deadline of 1.25 seconds
      plus 1 second for each MiB, inside the attempt cutoff
      (`terminal_control.py:22-24`).
    - A real-UID test delivers 4 MiB to a reading shell and gets the
      acknowledgment.
    - Commit `49f4251` then bound both peers by one sandbox-local cutoff.
  - The review of 2026-11-29 recommended A. The finding check of the same
    day changed the recommendation to C, with D as the fallback.
- **Problem:** The adapter makes the 4 MiB transfer chunk a public limit.
  No requirement states that limit, and E2B has none. So a consumer meets a
  provider-specific rejection that the shared contract does not name.
- **Impact if no action:** A consumer that sends more than 4 MiB of terminal
  input works on E2B and fails on Boat. A later change of the chunk size
  silently changes the public limit.
- **Root question:** Which terminal input size must every adapter accept and
  deliver, and where does that bound live?
- **Options:**
  - **A.** Keep the Boat limit of 4 MiB and document it as a Boat limit.
    Effort: Small.
    - Cost: the limit differs by provider, and a change of the chunk size
      still changes the public limit.
  - **B.** Accept larger input through several verified chunks and one
    delivery. Effort: Medium.
    - The shared staged-payload verifier `verify_staged_payload`
      (`common.py:48-63`) already checks many chunks against one total size
      and one SHA-256 digest.
    - The input helper buffers the whole payload in memory. The supervisor
      bound, its socket deadline, and the 30-second command budget
      (`COMMAND_BUDGET`, `crates/sandbox-boat/src/backend/terminals.rs:29`)
      then set the real limit.
  - **C.** Add one shared terminal input constant to `sandbox-interface`.
    State it in the section "Terminal Bounds And Storage" of
    `docs/sandbox-terminal-screen-contract.md`. Both adapters check it before
    provider access, as they check `PROCESS_RUN_MAX_ARGV_BYTES`. Effort:
    Medium.
    - With the value 4 MiB, Boat's code stays the same. Boat replaces
      `TERMINAL_INPUT_MAX` with the shared constant.
    - E2B starts to refuse input above the constant. Add an E2B test and a
      sentence in `docs/e2b-adapter.md`.
    - `docs/e2b-adapter.md` has 493 lines. The `documentation` skill keeps a
      doc to about 250 lines, and a change that touches a longer doc splits
      it. `plans/follow-ups/docs-miss-decisions-in-force.md` owns that split.
      C is Small if that split lands first.
  - **D.** Add a contract rule and keep a Boat value. Effort: Medium. It is
    Small if the split of `docs/e2b-adapter.md` lands first, for the same
    reason as C.
    - Add a rule to "Terminal Bounds And Storage": an adapter may refuse
      input above its own code-owned limit with `InputTooLarge { limit }`
      before provider access. The refusal delivers nothing. A consumer splits
      larger input into separate writes.
    - State the Boat value of 4 MiB in `docs/boat-runtime.md`. State in
      `docs/e2b-adapter.md` that the E2B adapter has no limit. No code
      changes.
    - Cost: a new provider-neutral requirement. It lets limits differ by
      provider, which goes against the `CommandTooLarge` pattern.
    - D is the fallback if the user does not want E2B to start refusing
      large input.
  - **E.** Send ordered pieces. Effort: Medium.
    - Resolve the record once. Split the input into 4 MiB pieces. Run the
      existing staged input path for each piece, in order.
    - A failure before the first dispatch keeps the current typed errors. Any
      later failure returns `DeliveryUnknown`.
    - The public bound becomes a chosen value. The command budget grows with
      the number of pieces.
    - Cost: several Boat calls for each piece. A partly delivered input
      reports only `DeliveryUnknown`.
  - **F.** Add a readable limit for each backend, for example a method on
    `SandboxTerminals`, so that a consumer can split input before the call.
    Effort: Medium.
    - Cost: a trait change in the interface, the mocks, both adapters, and
      the harness.
    - The gain is small, because the refusal already reports the limit in
      `InputTooLarge { limit }`.
- **Left out:**
  - No Boat bound, to match E2B: it fails the goal. The helper buffers the
    staged payload in memory, and the supervisor, the upload, and the command
    budget each need a size.
  - Input over SSH, which needs no staging chunk: it breaks the owner's
    terminal decision of 2026-11-28, which rejected SSH.
  - A limit that only the consumer's service owns: this repository has no
    service implementation. The contract also checks bounds at the backend
    before provider access (`docs/sandbox-contract.md:201-204`).
  - The 256 MiB file bound as the input limit: 256 MiB cannot reach a PTY
    inside the command budget.
- **Wider fix:** C. One interface constant that both adapters check before
  provider access still holds when a chunk size changes. C makes E2B refuse
  input that it accepts today, so it is blocked and waits for the user.
- **Previous examples:** `PROCESS_RUN_MAX_ARGV_BYTES` with `CommandTooLarge`:
  Boat checks it at `crates/sandbox-boat/src/process/settings.rs:20-23`, and
  E2B checks it at `crates/sandbox-e2b/src/backend/process_run.rs:56` and
  `:63`.
- **Related:**
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same staged
    input path in `TerminalAccess::input`
    (`crates/sandbox-boat/src/runtime/configured/terminals.rs:131-172`), and
    the same doc paragraph, `docs/boat-runtime.md:166-174`. Options B and E
    here stage more chunks or more attempts for each input, so more bytes
    can stay behind until that item lands. Neither item waits for the other.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: it owns the split of
    `docs/e2b-adapter.md`. Options C and D here add a sentence to that doc.
    The first change that lands splits it.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same function, `TerminalAccess::input`. Each option of that item
    changes the exit mapping at `terminals.rs:164-167`, and options B and E
    here change the same function. Make the two changes in one branch, or
    rebase the second one.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: the same
    kind of wider fix. Its Background lists a shared argument rule in
    `sandbox-interface` that both adapters check before provider access, as
    option C here does for terminal input. If the user chooses both, use one
    pattern for the two shared checks.
  - `plans/follow-ups/boat-terminal-close-hides-capture-failure.md`: the same
    file, `crates/sandbox-boat/src/trusted_runtime/helpers/terminal_control.py`.
    Options B and E here change the input bounds at `terminal_control.py:81`
    and `terminal_control.py:119`. The changes do not conflict.
- **Recommendation:** C. `CommandTooLarge` already follows this pattern: one
  shared constant that the contract states and both adapters check. A
  terminal input constant then stops a transfer chunk from becoming a
  public limit.
- **Action:** ask the user, because C makes E2B refuse input that it accepts
  today. A and D add a new rejection at the terminal boundary that no
  requirement covers.
