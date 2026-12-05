# E2B live command fails without a screen template

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Docs or spec.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, a problem outside the
  scope that the finding check of final review round 1 finding 204 found.
- **Location:** `crates/sandbox-e2b/README.md:361-374`,
  `crates/sandbox-e2b/tests/live_e2b.rs:75-80`.
- **Reason:** These lines are unchanged since `origin/main`, and the branch
  that found the gap fixed only the Boat README.

- **Terms:**
  - **Live test:** a test behind the `live-e2b` feature and `#[ignore]`. It
    calls the real E2B API with `E2B_API_KEY` and can cost money.
  - **Screen template:** an E2B template with a screen stack, which a
    separate template release project builds. `E2B_SCREEN_TEMPLATE_ID`
    names one for the live screen test.
- **Background:**
  - The README gives three live commands (`crates/sandbox-e2b/README.md:363-374`).
    The general command runs every ignored test of the `live_e2b` target:
    `E2B_API_KEY=... cargo test -p sandbox-e2b --features live-e2b --test live_e2b -- --ignored`.
    The third command runs `live_e2b_private_screen_bridges` with
    `E2B_SCREEN_TEMPLATE_ID` set.
  - `live_e2b_private_screen_bridges` (`live_e2b.rs:76`) panics with
    "E2B_SCREEN_TEMPLATE_ID is required" when the variable is missing
    (`live_e2b.rs:78-79`). The panic comes before any provider call.
  - The general command sets only `E2B_API_KEY`, so it selects the screen
    test without its variable, and the run fails. The README does not say
    so.
  - The Boat README had the same gap. Commit `f38453e` made the Boat screen
    test fail without `BOAT_SCREEN_SNAPSHOT`, and it added
    `--skip live_boat_saved_screen_snapshot_starts_and_resizes` to the general
    Boat command (`crates/sandbox-boat/README.md:345-351`). The Boat README
    now says that screens need the separate command
    (`crates/sandbox-boat/README.md:356`).
- **Problem:** The documented general E2B live command cannot pass without a
  screen template, because it selects the screen test, which panics without
  `E2B_SCREEN_TEMPLATE_ID`.
- **Impact if no action:** A maintainer who runs the general command without
  a screen template gets a failed run after the other paid live tests. The
  failure comes from the missing variable, not from the adapter.
- **Root question:** How does the general E2B live run pass without a screen
  template, while the screen test still cannot pass without its variable?
- **Options:**
  - **A.** Add `--skip live_e2b_private_screen_bridges` to the general
    command. Say that the screen test needs the separate command with
    `E2B_SCREEN_TEMPLATE_ID`. Effort: Small. This copies the Boat fix.
  - **B.** Say in the README that the general command also needs
    `E2B_SCREEN_TEMPLATE_ID`. Effort: Small. Cost: a maintainer without a
    screen template cannot run the general command.
  - **C.** Move the screen test to its own integration target under the same
    feature, so that `--test live_e2b` never selects it. Effort: Small. The
    new target can load the same live support modules with `#[path]`, as
    `live_e2b.rs:4-11` does, so it needs no copy. Cost: the new target uses
    only part of those modules, so Clippy with `-D warnings` then needs
    dead-code handling in that target.
- **Left out:**
  - A custom harness that reports the screen test as ignored at run time. It
    replaces the `#[ignore]` attribute that `AGENTS.md` requires on each
    live E2B test.
  - A screen test that passes without its variable. It then passes without
    its checks.
- **Wider fix:** None. The screen test already fails without its variable,
  and only the documented command is wrong.
- **Previous examples:** Commit `f38453e` fixed the same gap in the Boat
  README.
- **Related:**
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: the same file,
    `crates/sandbox-e2b/README.md`. That item adds a sentence after the
    `private_tempdir` paragraph, which is now at lines 355-359, directly
    before the live commands that option A here changes. Make both changes
    in one branch, or rebase the second one.
  - `plans/follow-ups/instabox-screen-live-test-never-run.md`: the same need
    for a screen template, in the InstaBox live tests. Neither item waits for
    the other.
- **Recommendation:** A. It matches the Boat README, keeps the general run
  usable without a screen template, and keeps the screen test strict.
- **Action:** fix after merge, apply A, because the lines are outside the
  diff of the branch that found them.
