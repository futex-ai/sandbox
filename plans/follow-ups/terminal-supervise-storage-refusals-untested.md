# Supervisor storage refusals lack real-helper cases

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 2: an older gap
  outside the scope, next to finding 6. That finding added the same cases
  for the `terminal-identity` action.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:159`
  (`terminal_supervise`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_storage.py:6-29`
  (`terminal_path_parent`) and `:59-89` (`terminal_storage`),
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_supervisor_tests.rs:172-244`
  (`terminal_storage_rejects_symlinks_before_create_or_cleanup`, with the
  supervisor case at `:230-243`), and
  `crates/sandbox-runtime-assets/tests/trusted_runtime/terminal_controller_storage_tests.rs:147-178`
  (`terminal_controller_storage_rejects_writable_foreign_and_root_state_owners`).
- **Reason:** The gap is older than the branch that found it, and that branch
  changes no supervisor code.

- **Terms:**
  - **Real-helper test:** a test under
    `crates/sandbox-runtime-assets/tests/trusted_runtime/` that runs a trusted
    helper as root through the real loader, with real accounts.
  - **Terminal storage:** the root-owned directory `terminals` below the root
    state. It holds the terminal records, transcripts, and sockets.
  - **Swapped state directory:** a case in which the test replaces the root
    state with a symlink after the helper read its bundle and before it
    walks to terminal storage.
- **Background:**
  - Three helper actions create terminal storage through
    `terminal_storage(create=True)`:
    - `terminal-init`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal_control.py:166-168`).
    - `terminal-identity` (`terminal_control.py:180-204`, the call at
      `:183`). Since 5 December 2026, InstaBox create and recovery use it
      instead of `terminal-init` to create the storage.
    - `terminal-supervise` (`terminal.py:159`), which also takes the storage
      lock exclusively.
  - `terminal_storage` walks with `terminal_path_parent`, which opens each
    parent without following a symlink and checks its owner and mode. It
    then checks that the storage directory belongs to root with mode `0700`.
    In the tests, a symlink fails with exit 46, `NOT_REGULAR`, and an unsafe
    owner or mode fails with exit 49, `FAILED`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/exit_codes.rs`).
  - `docs/sandbox-terminal-screen-contract.md:15-17` says: "Provider
    terminal storage creation and restored cleanup must traverse absolute
    paths through non-following directory descriptors. An intermediate
    symlink must fail closed without creating or removing anything through
    its target."
  - `terminal_storage_rejects_symlinks_before_create_or_cleanup`
    (`terminal_supervisor_tests.rs`) runs `terminal-init`,
    `terminal-identity`, and `terminal-restore-cleanup` against a symlinked
    storage directory and against a swapped state directory. Review finding
    6 of 5 December 2026 added `terminal-identity` to that list.
  - The same test runs `terminal-supervise` only against a symlinked log
    file (`:230-243`). It creates the storage with `terminal-init`, links the
    log name to a file outside, and expects exit 46 with the outside file
    unchanged.
  - `terminal_controller_storage_rejects_writable_foreign_and_root_state_owners`
    (`terminal_controller_storage_tests.rs`) runs `terminal-init` against
    unsafe owners and modes of the parents. Review finding 6 added one
    `terminal-identity` case. The test never runs `terminal-supervise`.
  - Today the supervisor calls the same `terminal_storage` as the tested
    actions, so it gets the same checks.
- **Problem:** No real-helper test runs `terminal-supervise` against a
  symlinked storage directory, a swapped state directory, or an unsafe owner
  or mode of a parent. A change of the supervisor's storage call would pass
  every test.
- **Impact if no action:** A later change can let the supervisor create
  terminal storage through a symlink, or below an unsafe parent, and no test
  fails. The contract requires that such a symlink fails closed.
- **Root question:** How do the real-helper tests show that every action that
  creates terminal storage refuses an unsafe path?
- **Options:**
  - **A.** Add the missing `terminal-supervise` cases. Effort: Small.
    - Start the supervisor with the test's `terminal.start`, against the
      symlinked storage directory and against the swapped state directory of
      `terminal_storage_rejects_symlinks_before_create_or_cleanup`. Expect
      exit 46 and an unchanged target.
    - Add one supervisor case with an unsafe parent mode to
      `terminal_controller_storage_rejects_writable_foreign_and_root_state_owners`.
      Expect exit 49 and no storage.
    - Cost: a few more real-helper runs.
  - **B.** Run every action that creates terminal storage through one table
    of refusal cases. Effort: Medium.
    - A new action that creates storage then gets the cases when it joins
      the table.
    - Cost: it is a test for the class, so it needs the user.
- **Left out:**
  - Change nothing. It fails the goal: the refusals hold today, but no test
    finds a change of the supervisor's storage call.
  - One directory API for every helper, as option C of
    `plans/follow-ups/trusted-helpers-lack-one-directory-api.md` proposes.
    That item holds it. It removes the separate walks, but each action's own
    storage call still needs its cases.
- **Wider fix:** B, a detection fix. It is a test for the class, so it is
  blocked until the user chooses it. Without it, A closes the one gap that
  is known today.
- **Previous examples:**
  - Review finding 6 of branch `calummoore/instabox-terminal-budgets-8jhk`,
    5 December 2026: the same gap for `terminal-identity`. That branch added
    its cases.
- **Related:**
  - `plans/follow-ups/trusted-helpers-lack-one-directory-api.md`: the same
    walk, `terminal_path_parent`, and the same class. Its option C moves the
    walks of the helpers onto one directory API. The cases of A here still
    test the supervisor's own storage call under C. Neither item waits for
    the other.
  - `plans/follow-ups/boat-terminal-storage-initialized-twice.md`: the same
    tests. Its option B removes `terminal-init`, so the refusal cases that
    create storage with it must move to another action. Neither item waits for
    the other.
- **Recommendation:** A. It closes the gap of the one action that creates
  storage without refusal cases, with fixtures that the tests already have.
- **Action:** fix after merge, apply A, because the gap is older than the
  branch that found it, and that branch changes no supervisor code.
