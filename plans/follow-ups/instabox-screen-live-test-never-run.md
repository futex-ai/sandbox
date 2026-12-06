# InstaBox screen live test never run

- **Severity:** Medium. **Effort:** Large. **Confidence:** High. **Harder later:** No.
- **Kind:** Post-merge task.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, the live run of the InstaBox
  adapter.
- **Location:** `crates/sandbox-instabox/tests/live_instabox/screen_tests.rs:9-35`
  (`live_instabox_saved_screen_snapshot_starts_and_resizes`),
  `crates/sandbox-instabox/README.md:473-496`, and
  `docs/instabox-terminals-images-and-screens.md:91-118`, section Screens,
  and `crates/sandbox-instabox/src/backend/screens.rs`.
- **Reason:** The test needs a saved InstaBox snapshot with a screen stack,
  and making one needs a screen template build that the live run of 4
  December 2026 did not do.

- **Terms:**
  - **Screen template:** a machine image with an X server, port bridges,
    and a screen helper at `/usr/local/bin/sandbox-screen` by default.
  - **Saved screen snapshot:** an InstaBox snapshot of a machine that runs a
    screen template, named by `INSTABOX_SCREEN_SNAPSHOT`.
  - **Live run:** a run of the ignored `live-instabox` tests against the real
    InstaBox API, which can cost money.
  - **Built-in desktop:** the InstaBox desktop on display `:1`, whose VNC
    server has no password and runs as the controller.
- **Background:**
  - The InstaBox adapter offers screens. `ensure_screen_stack` runs the
    `ensure` and `capabilities` actions of the screen helper as the workload
    account. `resize_screen_stack` runs the helper under a trusted supervisor
    and accepts only the three proven outcomes of the E2B screen contract
    (`docs/e2b-terminals-images-and-screens.md`, section Screens). The code
    is `crates/sandbox-instabox/src/backend/screens.rs`. A separate
    template release project, outside this repository, builds the E2B screen
    template. No InstaBox screen template exists.
  - The helper interface, from `backend/screens.rs:26-31` and `:61-88` and
    `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs`.
    The adapter runs `<helper> ensure` with 300 seconds and
    `<helper> capabilities` with 15 seconds, as the workload. Each must exit
    0 with at most 4,096 bytes of stdout. A resize runs
    `<helper> resize <width> <height>` under the supervisor, with 12 seconds
    for the helper when the call has no deadline. Dynamic resize needs this
    exact capabilities reply:
    `{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}`.
    Any other reply, or a failed `capabilities` call, gives a ready screen
    stack without dynamic resize (`backend/screens.rs:44-49`). A resize must
    print exactly `{"version":1,"width":<width>,"height":<height>}` and exit
    0.
  - The default tests check screens only on the local fake server
    (`crates/sandbox-instabox/tests/instabox_control/screen_*.rs`).
  - The live test creates an `IdleAutoPause` machine from the snapshot in
    `INSTABOX_SCREEN_SNAPSHOT` with no size. It runs the shared screen probe
    `exercise_screens` (`crates/sandbox-interface/src/conformance_screens.rs`):
    two `ensure` calls that must give the same ready result, then a resize to
    1280 by 800. Without the variable, the test panics with
    `INSTABOX_SCREEN_SNAPSHOT is required for the live screen test` before
    any InstaBox call. The general live command skips it by name.
  - The screen command, from `crates/sandbox-instabox/README.md:473-479`:
    `INSTABOX_API_KEY=... INSTABOX_SCREEN_SNAPSHOT=... cargo test --locked -p sandbox-instabox --features live-instabox --test live_instabox live_instabox_saved_screen_snapshot_starts_and_resizes -- --ignored --nocapture`.
  - The template rules. `docs/instabox-terminals-images-and-screens.md:104-111`
    says: no use of X display `:1`, because each runtime call holds that
    display with root-owned X lock files; no server that triggers the
    refusal of the built-in desktop; bridges on ports 1024 to 65535, except
    5901 and 6768, on a non-loopback address. `:115-118` of the same page
    requires the shared viewport range for dynamic resize.
    `docs/instabox-runtime.md:47-48` refuses runtime work while a VNC server
    listens on loopback. The boundary helper
    (`crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py:50-63`
    and `:76-106`) refuses work when display `:1` has an X socket, when a
    server listens on port 5901 on a loopback or wildcard address, or when a
    `tigervncserver@` unit is active, and it masks those units. So the
    template must not run its VNC server as a `tigervncserver@` unit.
  - On 4 December 2026 the live run passed every other test of the suite.
    No saved screen snapshot existed, so the screen test did not run.
- **Task:** Build an InstaBox screen template that meets the rules above,
  with a helper that implements the interface above. InstaBox documents
  templates and snapshots at `https://instabox.sh/docs/machines/snapshots.md`
  and its API reference. Start a machine from the template, save a
  snapshot, and run the screen command with that snapshot ID. Also check
  that `ensure` reports dynamic resize, because the shared probe accepts a
  ready stack without it. Record the pass or the failure, and the time of
  the whole test, in the plan or the pull request of that work. Fix each
  adapter or doc defect that the run finds. Delete the machine and the
  snapshot after the run, unless the snapshot stays as the shared screen
  snapshot of later runs.
- **Impact if no action:** InstaBox screens stay proven only against the
  fake server. A real template can fail on a rule that only InstaBox
  enforces, for example the display lock, the desktop refusal, or the
  exec latency of each helper call, and consumers find it first.
- **Needs:** A key in `INSTABOX_API_KEY` with the scopes of every
  capability, a screen template build, and the cost of one machine and one
  snapshot.
- **Done when:** The screen command passes against a saved InstaBox screen
  snapshot whose `ensure` reports dynamic resize, and each defect that the
  run finds is fixed or recorded as a follow-up item.
- **Related:**
  - `plans/follow-ups/instabox-desktop-listener-rule.md`: it decides which
    VNC listeners the boundary helper refuses. Its answer also decides which
    VNC servers a screen template may run, so build the template after that
    decision or check the template against it.
  - `plans/follow-ups/e2b-live-command-needs-screen-template.md`: the same
    need for a screen template in the E2B live tests.
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: its fix
    prints the time of each call, which this run can then record.
  - `plans/follow-ups/screen-discovery-fallback-not-shared.md` and
    `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md`: they can
    change the capability discovery and the reply forms that the helper must
    give.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: one form
    of its fix stops workload processes when a call ends, which would stop
    the screen bridges after `ensure`.
  - `plans/follow-ups/live-setups-default-unreadable-settings.md`: it
    changes the variable reads of the live screen test.
