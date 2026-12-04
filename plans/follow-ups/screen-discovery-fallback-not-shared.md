# Screen capability discovery is copied per adapter

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`,
  from two sources that were merged the same day:
  - The screens milestone of the InstaBox adapter, which added the shared
    decoder. A design call of that milestone kept the Boat copy of the
    decoder. That source has no finding number. It was the item
    `plans/follow-ups/boat-capability-decoder-not-shared.md`. Its option A
    is option E here, and its option B is under **Left out**.
  - Review round 2, finding 9 and its finding check. Fix round 2 applied
    option A for InstaBox, and the final call kept B for after the merge.
    The untested discovery error of Boat and E2B comes from the same check.
    Option E of that check, a separate InstaBox discovery function, is under
    **Left out**, because the letter E here names the decoder move.
  The two items were merged because B covers the problem of the decoder
  item. Options A to D keep the letters of finding 9 and its check, so the
  options are not in effort order.
- **Location:** `crates/sandbox-instabox/src/backend/screens.rs:44-49` (the
  discovery in `ensure_screen_stack`),
  `crates/sandbox-boat/src/backend/screens.rs:27-53` (`CapabilityEnvelope`,
  `CapabilityFeatures`, and `CapabilityViewport`) and `:78-106`
  (`detect_capabilities`, with the run error at `:82-84`),
  `crates/sandbox-e2b/src/backend/screen_stack.rs:63-92`
  (`detect_capabilities`, with the run error at `:67-76`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:18-66`
  (`capabilities` and its reply types),
  `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103`
  (`screen_capabilities_require_a_supported_envelope_and_bounded_normal_exit`),
  `crates/sandbox-e2b/src/backend/_tests_/screen_stack/ensure_tests.rs:120`,
  and `crates/sandbox-runtime-assets/README.md:9-10`, `:14-15`, and
  `:181-187`.
- **Reason:** B changes the Boat discovery path, outside the InstaBox screens
  change whose review found the gap, and a design call of 4 December 2026
  kept Boat unchanged in that milestone.

- **Terms:**
  - **Capability reply:** the JSON that the template screen helper prints for
    its `capabilities` action. The adapter reads dynamic resize from it.
  - **Discovery run:** the run of the `capabilities` action of the template
    screen helper after a successful `ensure`.
  - **Dynamic resize:** the `dynamic_resize` flag of
    `ScreenStackCapabilities`. It tells the caller that the template can
    apply exact viewport sizes.
  - **Fallback:** the rule that ensure still returns a ready stack, with no
    dynamic resize, when the discovery run fails, ends with a failed or
    overflowing exit, or gives a reply that the decoder refuses.
  - **Shared decoder:** `capabilities` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs`. It
    turns a capability reply into `ScreenStackCapabilities`.
- **Background:**
  - Each adapter runs the `capabilities` action of the screen helper after
    `ensure`, and it reads dynamic resize from the capability reply.
  - All three adapters keep the fallback, each in its own code. No protocol
    doc states it. The doc comment of `ScreenStackOutcome::Ready` calls the
    capabilities "Conservatively detected"
    (`crates/sandbox-interface/src/screen_stack.rs:126-130`).
    - InstaBox: `ensure_screen_stack` turns a failed discovery run into no
      capabilities with `.ok()`, and it uses the shared decoder
      (`crates/sandbox-instabox/src/backend/screens.rs:44-49`). The InstaBox
      screens milestone added the shared decoder on 4 December 2026. Its
      unit tests are in
      `crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_capabilities_tests.rs`.
    - Boat: `detect_capabilities` returns the default capabilities after a
      failed run (`crates/sandbox-boat/src/backend/screens.rs:82-84`) or a
      failed exit (`:85-87`). It decodes the reply with its own copy of the
      decoder: three untagged reply types (`:27-53`) and the match in
      `detect_capabilities` (`:88-105`).
    - E2B: `detect_capabilities` does the same
      (`crates/sandbox-e2b/src/backend/screen_stack.rs:67-79`), with a third
      copy of the decoder (`:80-91`) that has another rule.
  - Boat and InstaBox use the same success check, `succeeded`: a normal
    exit 0 with no overflow
    (`crates/sandbox-boat/src/backend/screens.rs:129-134`,
    `crates/sandbox-instabox/src/backend/screens.rs:83-88`). Both run the
    discovery through their own `run_helper`, which returns a
    `SandboxProcessOutput`. E2B runs it through `run`, which returns a
    `ProcessSplitOutput` (`crates/sandbox-e2b/src/backend/screen_stack.rs:94-119`).
  - The Boat copy and the shared decoder accept the same replies. Both give
    dynamic resize only for a JSON object with `version` 1,
    `features.dynamic_resize` true, and the exact shared viewport bounds.
    Both accept unknown fields, and both refuse a JSON array at each level.
    So a move of the Boat decoder changes no Boat result while the shared
    decoder keeps this rule.
  - The Boat test
    `screen_capabilities_require_a_supported_envelope_and_bounded_normal_exit`
    (`crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103`)
    checks a malformed reply, a wrong version, a wrong area, an array
    envelope, an overflow, and a nonzero exit through the Boat caller. It
    keeps its expectations after a move. Of the five viewport bounds, it
    changes only `max_pixels` in a single-cause case (`:107`). No Boat test
    narrows one width or height bound. Since 4 December 2026, the shared
    decoder tests have one case for each of those four bounds
    (`crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_capabilities_tests.rs:56-71`).
    So after a move, those cases cover the decoder that Boat calls.
  - Fix round 2 of the InstaBox screens on 4 December 2026 added a refused
    discovery run to
    `screen_capabilities_fall_back_after_refusal_failure_or_overflow`
    (`crates/sandbox-instabox/tests/instabox_control/screen_stack_tests.rs:112-146`,
    the case at `:126`). The finding check showed the gap before that case:
    with `.ok()` replaced by `?`, all 287 InstaBox control tests passed. The
    new case failed on that change with `Err(BackendUnavailable)`.
  - No Boat or E2B test makes the discovery run return an error. The Boat
    test above and the E2B test
    `malformed_or_unknown_capabilities_fall_back_to_static_screen`
    (`crates/sandbox-e2b/src/backend/_tests_/screen_stack/ensure_tests.rs:120`)
    send only replies and exits. The E2B test
    `envd_transport_failure_remains_typed` (`ensure_tests.rs:158`) fails the
    `ensure` run, not the discovery run. So the early return at
    `crates/sandbox-boat/src/backend/screens.rs:82-84` and at
    `crates/sandbox-e2b/src/backend/screen_stack.rs:67-76` has no test.
  - E2B accepts capability replies in array form, which the shared decoder
    refuses. `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md`
    holds that copy, because its move makes E2B refuse a reply that it
    accepts today, and it asks the user. So a shared discovery reaches E2B
    only after that answer.
  - `crates/sandbox-runtime-assets/README.md:9-10` says that `sandbox-boat`
    uses every part except the adapter options, the `attach` codec, and the
    screen capability decoder. `:14-15` names the screen capability decoder
    among the parts that `sandbox-instabox` uses, and `:181-187` describes
    the `screen_resize` module and its `capabilities` function.
  - `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs` has 290 of
    the 300 lines that `cargo xtask rust-file-length-lint` allows. The
    InstaBox case of a refused discovery run took 9 lines
    (`crates/sandbox-instabox/tests/instabox_control/screen_stack_tests.rs:126-134`).
    The E2B file `ensure_tests.rs` has 178 lines.
  - The user decision of 1 December 2026 moved the provider-neutral trusted
    helpers and their wire codecs into `sandbox-runtime-assets`, because
    copies drifted twice.
- **Problem:** Boat and InstaBox decode the same capability reply with two
  copies of one rule, and each adapter keeps its own copy of the discovery
  fallback. Only the InstaBox fallback has a test of a failed discovery run,
  so a change that returns the discovery error from ensure passes every Boat
  and E2B test.
- **Impact if no action:** The adapters can drift and report different
  dynamic resize for one template, and a regression can make a temporary
  exec refusal hide a usable screen stack in Boat or E2B. Each change of the
  decoder or of the fallback must be made in each copy.
- **Root question:** How do Boat and InstaBox discover screen capabilities
  through one rule, for both the decoder of the capability reply and the
  fallback after a failed discovery run, so that a test in every adapter,
  E2B included, fails when its fallback goes?
- **Options:**
  - **A.** Add a failed discovery run to the Boat and E2B tests, as the
    InstaBox case does. Effort: Small.
    - Applied on 4 December 2026 for InstaBox, in fix round 2.
    - The Boat case may need a new test file, because of the line count in
      **Background**.
    - Cost: the copies of the decoder and of the fallback stay.
  - **B.** Give the adapters one shared discovery operation that returns
    `ScreenStackCapabilities` directly, with the fallback inside it. Effort:
    Medium.
    - Put it beside the shared decoder in `screen_resize.rs`. It takes the
      result of the discovery run of Boat or InstaBox, a
      `SandboxProcessOutput` or an error. It applies the shared success
      check and the shared decoder, and it gives no dynamic resize for a run
      error, a failed or overflowing exit, or a refused reply. So no Boat or
      InstaBox result changes.
    - B includes E: Boat then uses the shared decoder, its three reply types
      go, and B makes the README change of E.
    - Boat and InstaBox call it. E2B calls it only after the user answers
      `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md`, with its
      output mapped to the same input.
    - Unit tests of the shared operation cover each fallback case once. Each
      adapter keeps one test of a failed discovery run, so that the gate
      fails when an adapter stops calling the operation. B adds the Boat and
      E2B tests of A now. E2B keeps its own fallback until the answer above,
      and its test guards that fallback in the meantime. The Boat test may
      need a new test file, because of the line count in **Background**.
    - The Boat test at
      `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103` must
      pass with no change.
    - Describe the new operation in `crates/sandbox-runtime-assets/README.md`,
      beside the `capabilities` function at `:181-187`, and update the lists
      of parts that each adapter uses at `:9-10` and `:14-15`.
    - Cost: a new public item of the shared crate, and a change of the Boat
      discovery path.
  - **C.** Return the typed error from ensure when the discovery run fails
    before the helper replies, and keep the fallback for a failed exit, an
    overflow, or a refused reply. Effort: Medium.
    - Cost: it changes a boundary behaviour that Boat and E2B share, so it
      needs the user.
  - **D.** Apply A, and state the fallback as a requirement in the Screens
    section of `docs/sandbox-terminal-screen-contract.md`. Effort: Small.
    - Cost: a new shared requirement, so it needs the user.
  - **E.** Move only the Boat decoder: call the shared decoder in
    `detect_capabilities`, and delete the three Boat reply types. Effort:
    Small.
    - Boat keeps its helper run, its success check, and its fallback to no
      dynamic resize.
    - The Boat test at
      `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103` must
      pass with no change.
    - Change `crates/sandbox-runtime-assets/README.md:9-10`, which says that
      `sandbox-boat` uses every part except the adapter options, the
      `attach` codec, and the screen capability decoder.
    - Cost: the copies of the fallback stay, and the Boat fallback stays
      untested.
- **Left out:**
  - A separate InstaBox discovery function that returns
    `ScreenStackCapabilities`, option E of the finding check. B replaces that
    function.
  - One shared table of reply cases, run against the Boat decoder and the
    shared decoder. Two copies stay, and the table catches drift only for
    the cases that it lists. It is a test for the class, so it needs the
    user. B and E remove the copy instead.
  - Move the decoder into `sandbox-interface`. B and E are better on every
    point: the shared decoder already lives in `sandbox-runtime-assets`, and
    Boat already depends on that crate.
  - Another malformed-reply case. It cannot reach a failed run.
  - A fault proxy. The test fixtures can already fail the discovery run.
  - Change nothing. It fails the goal, because a later change of one copy
    does not reach the other.
- **Wider fix:** B. Each ensure then gets a capability value from one rule,
  so no copy of the decoder can drift, and no discovery error can escape
  through ensure, in any adapter that calls it.
  `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md` holds the
  third copy, in E2B.
- **Previous examples:**
  - Commit `2a2ac83` of 1 December 2026 put the Boat discovery in a function
    that returns capabilities directly.
  - Commit `62ace00` of 1 December 2026 moved the Boat resize codec into the
    shared module.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md` records the E2B
    copy of the resize supervisor and its decoder, which already differs
    from the shared one.
- **Related:**
  - `plans/follow-ups/e2b-capability-decoder-accepts-arrays.md`: the third
    copy of the same rule, in the same E2B function, `detect_capabilities`.
    Its answer decides whether E2B also uses the shared decoder, and B here
    reaches E2B only after that answer. Its option C makes the shared decoder
    accept arrays. If C lands first, B and E here also make Boat accept the
    array forms, and the array case of the Boat test at
    `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103` must
    change. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: a weaker link,
    the same kind of copy, for the resize supervisor and its acknowledgment
    decoder. Neither item waits for the other.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: a weaker link,
    the same E2B function, `detect_capabilities`. Its option B changes the
    success check of the E2B discovery (`succeeded`,
    `crates/sandbox-e2b/src/backend/screen_stack.rs:121`), which B here moves
    into the shared operation for E2B. Whichever change lands second keeps
    the other. Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a weaker
    link, the same files, `crates/sandbox-boat/src/backend/screens.rs` and
    the shared `screen_resize.rs`. Its option B changes the resize path, and
    B and E here change the capability path. The changes do not conflict.
    Neither item waits for the other.
  - `plans/follow-ups/boat-screen-ensure-reserves-idle-only.md`: a weaker
    link, the same file, `crates/sandbox-boat/src/backend/screens.rs`. That
    item changes the deadline reservation of ensure, and B and E here change
    the discovery that ensure calls. The changes do not conflict. Neither
    item waits for the other.
- **Recommendation:** B. It removes the copy of the decoder and the copies of
  the fallback of Boat and InstaBox in one change, with one test of each
  case, and each adapter keeps a test of its call. E is the smallest step if
  B waits.
- **Action:** fix after merge, apply B, because B keeps every Boat and
  InstaBox result and changes the Boat discovery path, which a design call
  of 4 December 2026 kept out of the InstaBox screens milestone.
