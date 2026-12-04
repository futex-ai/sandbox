# Image probe needs unrelated capability stand-ins

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 2, finding 11,
  and its finding check. Options B and C come from that check. Rewritten the
  same day after a fresh check of the item. The wider fix moved to
  `plans/follow-ups/conformance-harness-holds-private-checks.md`.
- **Location:** `crates/sandbox-interface/src/conformance_image.rs:13-33`
  (`exercise`), `crates/sandbox-interface/src/conformance.rs:19-23` and
  `:261-268`, `crates/sandbox-interface/src/lib.rs:86-87`,
  `crates/sandbox-interface/README.md:218-228`, and
  `docs/sandbox-conformance.md:25-30`.
- **Reason:** The fix adds a public function to the shared interface crate,
  and no adapter in this repository needs it, because each one runs the image
  probe in the complete harness with its own capabilities.

- **Terms:**
  - **Conformance probe:** a shared test in `sandbox-interface` that checks
    one capability of an adapter against the sandbox contract.
  - **Complete harness:** `exercise_backend` in
    `crates/sandbox-interface/src/conformance.rs`, which runs every probe and
    takes every capability in `BackendConformance`.
  - **Image probe:** `exercise` in
    `crates/sandbox-interface/src/conformance_image.rs`, which needs
    lifecycle, snapshots, and image preparation.
- **Background:**
  - `docs/sandbox-conformance.md:25-27` says: "Image, process, file, ingress,
    terminal, and screen probes require only their own capability
    dependencies."
  - The image probe is `pub(crate)` (`conformance_image.rs:13`). It also runs
    the failed-preparation check. Only the complete harness calls it
    (`conformance.rs:261-268`), and the complete harness needs terminals and
    port ingress too.
  - The interface exports other independent probes: `exercise_files`,
    `exercise_lifecycle`, `exercise_snapshots`, `exercise_processes`,
    `exercise_resumable_lifecycle`, and `exercise_terminals`
    (`conformance.rs:19-23`), and `exercise_port_ingress` and
    `exercise_screens` (`crates/sandbox-interface/src/lib.rs:86-87`).
  - On 4 December 2026, the screens milestone of the InstaBox adapter applied
    option B. The InstaBox test
    `instabox_adapter_satisfies_the_shared_conformance_harness`
    (`crates/sandbox-instabox/tests/instabox_control/complete_conformance_tests.rs:11`)
    runs the complete harness with the InstaBox backend for every capability.
    No stand-in remains. `crates/sandbox-instabox/README.md:405-407` and
    `:491` say this.
  - Boat
    (`crates/sandbox-boat/tests/boat_control/complete_conformance_tests.rs:26`)
    and E2B
    (`crates/sandbox-e2b/src/backend/_tests_/backend_conformance/harness_tests.rs:196`)
    also run the complete harness with their own capabilities. So no adapter
    in this repository needs stand-ins today. Option A serves a later adapter
    that prepares images without terminals or port ingress.
  - The complete harness also runs the restore checks, which no public probe
    exposes: two independent restores of one snapshot, each with
    `clean_restored_terminals` (`conformance.rs:174-208`). Its terminal checks
    (`:210-259`) repeat the operations of the public `exercise_terminals`
    (`crates/sandbox-interface/src/conformance_terminals.rs:21`). An adapter
    that runs the image probe alone does not run the restore checks.
  - The agent37 adapter branch, `calummoore/agent37-sandbox-provider-jnf8`,
    had the same stand-in run in commit `bf0ef1b` of 2 December 2026. Commit
    `b1b9035` of the same day replaced it with the complete harness on the
    real backend.
  - `conformance.rs` has 293 lines, and `cargo xtask rust-file-length-lint`
    allows 300. So a public image probe belongs in `conformance_image.rs`,
    with one `pub use` line.
  - The crate exports probes in two places: the `conformance` module
    (`conformance.rs:19-23`, with `exercise_snapshots`) and the crate root
    (`crates/sandbox-interface/src/lib.rs:86-88`, with
    `exercise_port_ingress`, `exercise_screens`, and `exercise_terminals`).
  - `crates/sandbox-interface/README.md:218-221` lists the probes for
    providers without every capability: `exercise_lifecycle`,
    `exercise_one_shot_lifetime`, `exercise_processes`, and `exercise_files`.
    The same paragraph then names `exercise_snapshots` and
    `exercise_network_allowlist`. It leaves out the public resumable,
    terminal, port ingress, and screen probes.
  - The harm is small: no adapter in this repository needs stand-ins today,
    and the fix costs the same later.
- **Problem:** The image probe has no public entry point. So an adapter that
  prepares images without terminals or port ingress must run the complete
  harness with stand-ins for capabilities that the image probe does not use,
  against `docs/sandbox-conformance.md:25-27`.
- **Impact if no action:** Each such adapter keeps scripted stand-ins only to
  reach the image probe. The interface README also hides four public probes
  from adapter builders.
- **Root question:** How can an adapter run the shared image probe with only
  the capabilities that the probe uses?
- **Options:**
  - **A.** Export the image probe. Effort: Small.
    - Make `exercise` in `conformance_image.rs` public under a clear name,
      for example `exercise_image_preparation`. Export it with one `pub use`
      line in `conformance.rs:19-23`, beside `exercise_snapshots`, which
      also needs snapshots.
    - Add it and the four left-out probes to the list in
      `crates/sandbox-interface/README.md`, and say that the restore checks
      run only in the complete harness.
    - Add image preparation to the independent probes that
      `docs/sandbox-conformance.md:29-31` lists: "Port ingress, resumable
      lifecycle, terminals, and screens each have an independent probe."
    - A needs no change of the InstaBox test, because option B already keeps
      that test on the complete harness.
    - Cost: one new public function in the interface crate.
  - **B.** Pass the InstaBox backend for terminals and port ingress in the
    InstaBox image conformance test, delete the stand-ins, and update
    `crates/sandbox-instabox/README.md`. Effort: Small.
    - Applied on 4 December 2026 by the screens milestone of the InstaBox
      adapter. The test file is now `complete_conformance_tests.rs`.
    - Cost: it helps InstaBox only. Another adapter without terminals or
      port ingress still needs stand-ins.
  - **C.** Make every capability of `BackendConformance` optional except
    lifecycle, snapshots, and image preparation. Effort: Medium.
    - Cost: a breaking change of a public type.
  - **D.** Build the complete harness from public probes, so each probe and
    each check of the harness can also run alone. Effort: Large.
    - Cost: it changes how the shared harness groups its other checks.
- **Left out:**
  - Copy the image probe into the InstaBox tests. It makes a second copy of
    the recovery and cleanup assertions of the shared probe.
- **Wider fix:** D. Every probe and check can then run alone, so no adapter
  needs stand-ins. D adds no refusal and changes no requirement, so it is
  not blocked. It regroups every check of the shared harness, far beyond the
  image probe, so the work splits:
  `plans/follow-ups/conformance-harness-holds-private-checks.md` records D,
  and this item applies A.
- **Previous examples:** The agent37 adapter branch replaced the same
  stand-in run with the complete harness in commit `b1b9035` of 2 December
  2026.
- **Related:**
  - `plans/follow-ups/conformance-harness-holds-private-checks.md`: the
    wider fix D of this item. Neither item waits for the other.
  - `plans/follow-ups/boat-image-command-nul-reaches-provider.md`: the same
    function. Its option D adds a conformance case with a NUL byte in the
    last verification command to the image probe that option A here exports.
    Neither item waits for the other.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: a weaker
    link, the same file. That item cites the earlier inventory read of the
    image probe (`conformance_image.rs:87-90`), which option A here exports
    unchanged. Neither item waits for the other.
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: a weaker
    link, the same image probe. Option D there adds a browser-session case to
    the probe that option A here exports. Neither item waits for the other.
- **Recommendation:** A. It gives every adapter the image probe alone with
  the smallest shared change. D best protects the codebase, because every
  check of the harness can then run alone.
- **Action:** fix after merge, apply A, because it adds a public function to
  the shared interface crate, and no adapter in this repository needs it
  today.
