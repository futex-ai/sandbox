# Complete harness holds checks that no probe exposes

- **Severity:** Low. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, finding 11:
  the wider fix of its finding check, split from
  `plans/follow-ups/image-probe-needs-unrelated-capabilities.md` the same
  day. Corrected the same day after a fresh check of the item: the terminal
  checks of the harness already have a public probe, so only the restore
  checks and the image probe have none. The choice between B and C was made
  again after that correction.
- **Location:** `crates/sandbox-interface/src/conformance.rs:52`
  (`exercise_backend`), `:109-269` (`exercise_backend_with_resources`),
  `:174-208` (the restore checks), `:210-259` (the inline terminal checks),
  and `:261-268` (the image probe call),
  `crates/sandbox-interface/src/conformance_terminals.rs:21`
  (`exercise_terminals`),
  `crates/sandbox-interface/src/conformance_image.rs:13`,
  `crates/sandbox-interface/tests/backend_conformance/conformance_tests.rs:11`,
  `:44`, `:54`, `:64`, and `:76`, `crates/sandbox-interface/README.md:218-228`,
  and `docs/sandbox-conformance.md:25-33`.
- **Reason:** The fix regroups the shared harness that Boat, E2B, InstaBox,
  and the tests of the interface crate run, outside the InstaBox
  image-preparation change.

- **Terms:**
  - **Complete harness:** `exercise_backend` in
    `crates/sandbox-interface/src/conformance.rs`, which takes every
    capability in `BackendConformance`.
  - **Public probe:** a conformance function that the interface crate exports
    and that needs only its own capabilities, such as `exercise_files`.
  - **Restore checks:** the two creates from one snapshot in the complete
    harness, each followed by `clean_restored_terminals`.
- **Background:**
  - `docs/sandbox-conformance.md:25-27` says that the image, process, file,
    ingress, terminal, and screen probes "require only their own capability
    dependencies". `:29-31` says that port ingress, resumable lifecycle,
    terminals, and screens each have an independent probe that runs without
    the complete harness.
  - `exercise_backend_with_resources` (`conformance.rs:109-269`) runs one flow
    on one source sandbox. Each part of the flow has a public probe, except
    two:
    - The managed list, the pause and resume, the ingress check, and the
      snapshot create and inspect are inline copies of checks of public
      probes: `exercise_lifecycle`, `exercise_resumable_lifecycle`,
      `exercise_port_ingress`, and `exercise_snapshots`. The harness calls
      `exercise_files` and `exercise_processes` directly.
    - The terminal checks (`:210-259`) create, recover, inspect, write, and
      read a terminal on the resumed source. The public `exercise_terminals`
      (`conformance_terminals.rs:21`, exported at `conformance.rs:23`) runs
      the same operations on a new sandbox, with only lifecycle and
      terminals.
    - The restore checks (`:174-208`) have no public probe. They create two
      sandboxes from one snapshot, call `clean_restored_terminals` on each,
      and require two different provider references. They need lifecycle,
      snapshots, and terminals.
    - The image probe (`:261-268`) is `pub(crate)`
      (`conformance_image.rs:13`).
      `plans/follow-ups/image-probe-needs-unrelated-capabilities.md` exports
      it.
  - So an adapter that lacks one capability of `BackendConformance` cannot
    run the restore checks, and it reaches the image probe only with
    stand-ins.
  - These tests run the complete harness: Boat
    (`crates/sandbox-boat/tests/boat_control/complete_conformance_tests.rs:26`),
    E2B (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs:196`),
    InstaBox (`crates/sandbox-instabox/tests/instabox_control/complete_conformance_tests.rs:30`),
    and the interface crate, five times
    (`crates/sandbox-interface/tests/backend_conformance/conformance_tests.rs:11`,
    `:44`, `:54`, `:64`, and `:76`). The tests at `:60` and `:72` inject a
    cleanup failure and require a cleanup attempt for every tracked
    resource, so they depend on what the harness tracks.
  - `conformance.rs` has 293 lines, and `cargo xtask rust-file-length-lint`
    allows 300. So a new probe needs its own file.
  - Both checks without a public probe grew inline in the harness, beside
    the inline copies of other probes. Each new check that the harness runs
    inline adds to the regroup.
- **Problem:** The complete harness holds the restore checks, which no public
  probe exposes, and it runs the image probe, which is not public. An
  adapter must offer every capability, or script stand-ins, to run them.
- **Impact if no action:** An adapter without one capability cannot run the
  restore checks. Each new check that the harness runs inline can repeat the
  problem that the image probe had.
- **Root question:** How can every check of the complete harness run with
  only the capabilities that it uses?
- **Options:**
  - **A.** Keep the inline checks, and say in `docs/sandbox-conformance.md`
    and `crates/sandbox-interface/README.md` that the restore checks run only
    in the complete harness. Effort: Small.
    - Cost: a partial adapter still cannot run them.
  - **B.** Make the restore checks a public probe that takes lifecycle,
    snapshots, and terminals, in a new file with one `pub use` line. The
    harness calls the probe on its own snapshot, so the order of its provider
    calls stays the same. Effort: Medium.
    - With option A of
      `plans/follow-ups/image-probe-needs-unrelated-capabilities.md`, every
      check of the harness then has a public probe.
    - Add the new probe to the probe lists at
      `docs/sandbox-conformance.md:29-33` and
      `crates/sandbox-interface/README.md:218-228`.
    - Cost: the harness keeps its inline copies of the checks of five public
      probes, among them the terminal checks at `:210-259`. A later check can
      again grow inline with no public probe.
  - **C.** Build the complete harness from public probes. Each check of the
    harness becomes a public probe, and `exercise_backend` calls them in
    order. Effort: Large.
    - Each probe that the harness runs on the shared source gets a form that
      takes that source, so the one-source flow stays. A call of the existing
      `exercise_terminals`, which creates a new sandbox, would drop the
      terminal checks on the resumed source.
    - Add each new public probe to the probe lists at
      `docs/sandbox-conformance.md:29-33` and
      `crates/sandbox-interface/README.md:218-228`.
    - Cost: a regroup of the harness that Boat, E2B, InstaBox, and five
      interface tests run. The harness tests of each adapter are checked
      again. The two interface tests that inject a cleanup failure depend on
      what the harness tracks, so they change with it. The new probes need
      new files.
- **Left out:**
  - Copy the inline checks into the tests of each adapter. The copies can
    drift from the shared harness.
  - Make the capabilities of `BackendConformance` optional, so that the
    harness skips each check whose capability is missing, as option C of
    `plans/follow-ups/image-probe-needs-unrelated-capabilities.md` proposes.
    It breaks a public type that three adapters and five interface tests use,
    and it makes one function branch on every capability, in a file with 293
    of its 300 lines. The probes already give that result:
    `docs/sandbox-conformance.md:3-4` has each provider run the probes of its
    supported capabilities. So C reaches the same result with no type change.
- **Wider fix:** C. No check then lives only in the complete harness, and a
  new check starts as a public probe, because the harness holds only probe
  calls.
- **Previous examples:** The InstaBox image test needed stand-ins for
  terminals and port ingress for the same reason, until the screens
  milestone of the InstaBox adapter removed them on 4 December 2026, as
  `plans/follow-ups/image-probe-needs-unrelated-capabilities.md` records.
- **Related:**
  - `plans/follow-ups/image-probe-needs-unrelated-capabilities.md`: this item
    is its wider fix. That item exports the image probe first. Neither item
    waits for the other.
  - `plans/follow-ups/argv-limit-tests-use-the-constant.md`,
    `plans/follow-ups/terminal-input-limit-tests-use-the-constant.md`, and
    `plans/follow-ups/instabox-process-budget-start-untested.md`: weaker
    links, the same function, `exercise_backend`. Their options C add cases
    to it, and options B and C here regroup it. Whichever change lands second
    keeps the cases of the other. Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md` and
    `plans/follow-ups/image-contract-omits-source-class-rule.md`: weaker
    links, the same harness flow. Option D of each adds a case to the image
    probe that `exercise_backend` calls (`conformance.rs:261-268`), and
    option C here regroups that call. Whichever change lands second keeps the
    cases of the other. Neither item waits for the other.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: the same
    harness flow. That item cites the earlier inventory read of the harness
    before its capture (`conformance.rs:148-152`). Its option A adds a check
    to the shared capture step that the harness runs, and a rule to
    `docs/sandbox-conformance.md`. Options B and C here regroup that flow.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
  - `plans/follow-ups/conformance-harness-restored-cleanup-unchecked.md`: the
    same restore checks (`conformance.rs:174-208`). Its option C makes the
    alternate test backend check that the harness cleans each restored
    sandbox once, and the public probe of B or C here must keep that guard.
    Its option D, a harness that proves each cleanup, fits into the regroup
    of C here. Whichever item lands second keeps the change of the other.
    Neither item waits for the other.
- **Recommendation:** C. The correction makes B a full fix for the checks of
  today, but B keeps the inline style of the harness, in which both the
  restore checks and the copy of the terminal checks grew. C removes that
  style, so it is the structural wider fix, and no condition blocks it.
- **Action:** fix after merge, apply C, because it regroups the shared harness
  of three adapters and of the interface tests, outside the InstaBox
  image-preparation change.
