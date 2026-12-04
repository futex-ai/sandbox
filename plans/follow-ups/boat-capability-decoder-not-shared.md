# Boat capability decoder is not shared

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`, the
  screens milestone of the InstaBox adapter. A design call of that milestone
  kept the Boat copy. It has no finding number.
- **Location:** `crates/sandbox-boat/src/backend/screens.rs:27-53`
  (`CapabilityEnvelope`, `CapabilityFeatures`, and `CapabilityViewport`) and
  `:78-106` (`detect_capabilities`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:18-66`
  (`capabilities` and its reply types),
  `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103`
  (`screen_capabilities_require_a_supported_envelope_and_bounded_normal_exit`),
  and `crates/sandbox-runtime-assets/README.md:9-10`.
- **Reason:** A design call of 4 December 2026 kept the Boat copy, because
  the InstaBox screens milestone does not change Boat.

- **Terms:**
  - **Capability reply:** the JSON that the template screen helper prints for
    its `capabilities` action. The adapter reads dynamic resize from it.
  - **Shared decoder:** `capabilities` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs`. It
    turns the capability reply into `ScreenStackCapabilities`.
  - **Dynamic resize:** the `dynamic_resize` flag of
    `ScreenStackCapabilities`. It tells the caller that the template can
    apply exact viewport sizes.
- **Background:**
  - Each adapter runs the `capabilities` action of the screen helper after
    `ensure`, and it reads dynamic resize from the capability reply. A
    failed, overflowing, or refused reply gives no dynamic resize.
  - On 4 December 2026, the InstaBox screens milestone added the shared
    decoder, and InstaBox uses it
    (`crates/sandbox-instabox/src/backend/screens.rs:44-49`). Its unit tests
    are in
    `crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_capabilities_tests.rs`.
  - Boat keeps its own copy in `crates/sandbox-boat/src/backend/screens.rs`:
    three untagged reply types (`:27-53`) and the match in
    `detect_capabilities` (`:78-106`).
  - The two copies accept the same replies. Both give dynamic resize only
    for a JSON object with `version` 1, `features.dynamic_resize` true, and
    the exact shared viewport bounds. Both accept unknown fields, and both
    refuse a JSON array at each level. So a move changes no Boat result
    while the shared decoder keeps this rule.
  - The Boat test
    `screen_capabilities_require_a_supported_envelope_and_bounded_normal_exit`
    (`crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103`)
    checks a malformed reply, a wrong version, a wrong area, an array
    envelope, an overflow, and a nonzero exit through the Boat caller. It
    keeps its expectations after a move.
  - Of the five viewport bounds, that Boat test changes only `max_pixels`
    in a single-cause case (`screen_stack_tests.rs:107`). No Boat test
    narrows one width or height bound. Since 4 December 2026, the shared
    decoder tests have one case for each of those four bounds
    (`crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_capabilities_tests.rs:56-71`).
    So after A, those cases cover the decoder that Boat calls.
  - E2B keeps a third copy with a different rule.
    `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md` holds that
    copy, because its move makes E2B refuse a reply that it accepts today.
  - The user decision of 1 December 2026 moved the provider-neutral trusted
    helpers and their wire codecs into `sandbox-runtime-assets`, because
    copies drifted twice.
- **Problem:** Boat and InstaBox decode the same capability reply with two
  copies of one rule. A later change of one copy does not reach the other.
- **Impact if no action:** The two adapters can drift and report different
  dynamic resize for one template. Each change of the rule must be made
  twice.
- **Root question:** How do Boat and InstaBox decode the capability reply
  with one rule?
- **Options:**
  - **A.** Call the shared decoder in `detect_capabilities`, and delete the
    three Boat reply types. Effort: Small.
    - Boat keeps its helper run, its success check, and its fallback to no
      dynamic resize.
    - The Boat test at `screen_stack_tests.rs:103` must pass with no change.
    - Change `crates/sandbox-runtime-assets/README.md:9-10`, which says that
      `sandbox-boat` uses every part except the adapter options, the
      `attach` codec, and the screen capability decoder.
  - **B.** Keep both copies, and run one shared table of reply cases against
    both decoders. Effort: Small.
    - Cost: two copies stay, and the table catches drift only for the cases
      that it lists. It is a test for the class, so it needs the user.
- **Left out:**
  - Change nothing. It fails the goal, because a later change of one copy
    does not reach the other.
  - Move the decoder into `sandbox-interface`. A is better on every point:
    the shared decoder already lives in `sandbox-runtime-assets`, and Boat
    already depends on that crate.
- **Wider fix:** A. It gives Boat and InstaBox one decoder.
  `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md` holds the
  third copy, in E2B.
- **Previous examples:** Commit `62ace00` of 1 December 2026 moved the Boat
  resize codec into the shared module.
  `plans/follow-ups/e2b-resize-supervisor-not-shared.md` records the E2B
  copy of the resize supervisor and its decoder, which already differs from
  the shared one.
- **Related:**
  - `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md`: the third
    copy of the same rule. Its answer decides whether E2B also uses the
    shared decoder. Its option C makes the shared decoder accept arrays. If
    C lands first, A here also makes Boat accept arrays, and the array case
    of the Boat test at `screen_stack_tests.rs:103` must change. Neither item
    waits for the other.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: the same kind of
    copy, for the resize supervisor and its acknowledgment decoder. Neither
    item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same files, `crates/sandbox-boat/src/backend/screens.rs` and
    the shared `screen_resize.rs`. Its option B changes the resize path, and
    A here changes the capability path. The changes do not conflict. Neither
    item waits for the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: a weaker
    link, the same file, `crates/sandbox-boat/src/backend/screens.rs`. That
    item changes the deadline reservation of ensure, and A here changes the
    decoder that ensure calls. The changes do not conflict. Neither item
    waits for the other.
- **Recommendation:** A. It removes the copy and changes no Boat result.
- **Action:** fix after merge, apply A, because a design call of 4 December
  2026 kept Boat unchanged in the InstaBox screens milestone.
