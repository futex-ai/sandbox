# Boat initializes terminal storage twice

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Performance.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 59
  and its finding check. The check moved the finding outside the scope,
  because Boat made the same two calls on `main`.
- **Location:** `crates/sandbox-boat/src/backend/terminals.rs:99` (create)
  and `:151` (recovery), `:172-182` (`initialize`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:166-168`
  (`terminal_init`) and `:180-183` (`terminal_identity`),
  `crates/sandbox-boat/tests/boat_control/terminal_lifecycle_tests.rs:20-31`
  and `:34-114`.
- **Reason:** The duplicate call is on `main`, and the fix changes the Boat
  terminal tests and the shared helper tests.

- **Terms:**
  - **Terminal storage:** the root-owned `terminals` directory under the
    root state of the trusted runtime. It holds the terminal records and
    transcripts. `terminal_storage(create=True)` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py`
    checks its parents and creates it.
  - **`terminal-init`:** the trusted helper action that only opens terminal
    storage with `create=True` and exits.
  - **`terminal-identity`:** the trusted helper action that opens terminal
    storage with `create=True`, then reads and reports one terminal record.
- **Background:**
  - Boat and InstaBox run the same shared terminal helpers from
    `crates/sandbox-runtime-assets`. Each helper call is one provider exec
    with its own trusted attempt.
  - `terminal_identity` already prepares and checks terminal storage before
    it reads a record (`terminal_control.py:180-183`). `terminal_init` does
    the same storage step and nothing else (`:166-168`).
  - Boat terminal create and recovery first run `terminal-init` through
    `initialize` (`terminals.rs:99` and `:151`, `:172-182`). They then run
    `terminal-identity` through `terminal_record::read`. Create also runs
    `terminal-supervise` and more identity reads when no record exists.
  - Boat create and recovery have a 30-second `COMMAND_BUDGET`
    (`terminals.rs:31`). The record poll after a launch has the 10-second
    `IDENTITY_READ_LIMIT`
    (`crates/sandbox-boat/src/backend/terminal_record.rs:15`).
  - PR #40, merge commit `472813d`, removed the separate initialization
    from InstaBox create and recovery. It tested identity reads on fresh
    storage, and it added real-helper refusal cases for a symlinked storage
    directory and an unsafe root state on the identity path.
  - The branch that found this problem changed only the form of the Boat
    call. It removed the `storage` field from `Manifest::TerminalInit` and
    moved the helper into `sandbox-runtime-assets`. Boat makes the same
    calls in the same order as on `main`.
  - Tests that pin the Boat order:
    `terminal_create_refuses_unsafe_storage_before_identity_or_launch`
    (`terminal_lifecycle_tests.rs:20-31`) expects the actions
    `terminal-init` and `clean` after a refused storage step.
    `terminal_create_waits_for_the_record_and_reuses_it` (`:34-114`) expects
    `terminal-init` before the first `terminal-identity`.
  - Shared helper tests run `terminal-init` directly, for example
    `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_controller_storage_tests.rs:109-177`.
  - Agent37 runs its own copy of the helpers, and its terminal create and
    recovery also run `terminal-init` before `terminal-identity`
    (`crates/sandbox-agent37/src/backend/terminals.rs:41`, `:61`, and
    `:147-157`). That copy is in `crates/sandbox-agent37/src/trusted_runtime/`
    and does not use the shared action.
  - So Boat is the only production caller of the shared `terminal-init`
    action. After option A, only tests run it, and the action is dead code.
    Option B deletes that dead action.
- **Problem:** Boat runs a separate `terminal-init` before the first
  identity read of each create and each recovery. The identity helper then
  repeats the same storage step.
- **Impact if no action:** Boat spends one extra provider exec and part of
  the terminal budget on each create and recovery. The extra exec leaves
  less of the 30-second budget for a slow provider.
- **Root question:** How can Boat prepare trusted terminal storage once
  before it looks up a terminal?
- **Options:**
  - **A.** Remove the two Boat `initialize` calls, and let the identity
    helper do the storage step. Keep the standalone `terminal-init` action
    for the existing helper tests. Effort: Small.
  - **B.** A, and remove the `terminal-init` action from the shared
    helpers. Move its safety tests to the identity and supervise paths.
    Keep tests for refused storage and absent records. Effort: Medium.
  - **C.** Share the create and recovery sequence between Boat and
    InstaBox, and keep their provider transports apart. This changes more of
    the terminal call path. Effort: Large.
- **Left out:** A longer Boat time budget. It keeps the duplicate exec and
  its provider traffic.
- **Wider fix:** B. With no standalone action, no caller can bring the
  duplicate step back.
- **Previous examples:** PR #40, merge commit `472813d`, removed the same
  separate initialization from InstaBox.
- **Related:**
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    helper, `terminal_storage(create=True)`, and the same three actions that
    create terminal storage. B removes one of them. Neither item waits for
    the other.
  - `plans/follow-ups/terminal-supervise-storage-refusals-untested.md`: the
    same tests. Its refusal cases create the storage with `terminal-init`.
    B must move them to another action. Neither item waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: a weaker link.
    It records that InstaBox no longer runs `terminal-init`, and that Boat
    still does. Neither item waits for the other.
  - `plans/follow-ups/boat-terminal-read-splits-identity-and-transcript.md`:
    the same helper, `terminal_identity` in `terminal_control.py`, which
    that item changes and which A and B make the only storage step. Neither
    item waits for the other.
  - `plans/follow-ups/boat-terminal-harness-uses-wall-time.md`: a weaker
    link, the same test file, `terminal_lifecycle_tests.rs`, and the same
    terminal budgets. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same test file. It cites `terminal_lifecycle_tests.rs:72`.
    Update that line number if A or B moves it. Neither item waits for the
    other.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: a
    weaker link, the same `terminal_storage`, and the removal of the
    `terminal-init` step from InstaBox. Neither item waits for the other.
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: Agent37 runs its
    own copy of the helpers, with the same duplicate call. When that item
    moves Agent37 to the shared helpers, B also removes the Agent37 call.
    Neither item waits for the other.
- **Recommendation:** B. It removes the duplicate route and keeps the
  storage safety covered by calls that production uses.
- **Action:** fix after merge, apply B, because it changes the Boat terminal
  tests and the shared helper tests. B deletes only an action that no
  production path runs after A.
