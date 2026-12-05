# E2B capability decoder accepts array replies

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch `calummoore/instabox-screens-orzl`, the
  screens milestone of the InstaBox adapter, when it added the shared
  capability decoder. It has no finding number.
- **Location:** `crates/sandbox-e2b/src/backend/screen_stack.rs:21-40`
  (`CapabilityEnvelope`, `CapabilityFeatures`, and `CapabilityViewport`) and
  `:63-92` (`detect_capabilities`),
  `crates/sandbox-e2b/src/backend/_tests_/screen_stack/ensure_tests.rs:120`
  (`malformed_or_unknown_capabilities_fall_back_to_static_screen`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/screen_resize.rs:18-66`,
  `crates/sandbox-runtime-assets/README.md:16-17` and `:183-187`,
  `docs/e2b-terminals-images-and-screens.md:109-110`, and
  `docs/sandbox-terminal-screen-contract.md:75-84`.
- **Reason:** The move to the shared decoder makes E2B refuse a reply that it
  accepts today, and no protocol doc states the form of that reply.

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
    failed or refused reply gives no dynamic resize, and the screen stays
    usable with fixed sizes.
  - E2B decodes the reply with its own plain structs
    (`crates/sandbox-e2b/src/backend/screen_stack.rs:21-40`). It gives
    dynamic resize only for `version` 1, `features.dynamic_resize` true, and
    the exact shared viewport bounds (`:83-91`). It accepts unknown fields.
  - `serde_json` also decodes a plain struct from a JSON array. So E2B gives
    dynamic resize for the reply
    `[1,{"dynamic_resize":true},{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}]`.
    It also accepts `"features":[true]` and
    `"viewport":[320,3840,240,2160,8294400]` inside an object. The E2B test
    `malformed_or_unknown_capabilities_fall_back_to_static_screen`
    (`crates/sandbox-e2b/src/backend/_tests_/screen_stack/ensure_tests.rs:120`)
    has no array case. Of the five viewport bounds, it changes only
    `min_width` in a single-cause case (`:121`). Since 4 December 2026, the
    shared decoder tests have one case for each bound
    (`crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_capabilities_tests.rs:52-71`),
    so A, B, and C bring that cover to E2B.
  - The shared decoder takes only JSON objects at each level, and it accepts
    unknown fields. Its test `capabilities_refuse_unsupported_replies`
    (`crates/sandbox-runtime-assets/src/trusted_runtime/_tests_/screen_capabilities_tests.rs:30`)
    refuses the three array forms. InstaBox uses it since 4 December 2026.
    Boat has its own copy with the same rule, which
    `plans/follow-ups/screen-discovery-fallback-not-shared.md` moves to the
    shared decoder.
  - No protocol doc states the form of the capability reply.
    `docs/e2b-terminals-images-and-screens.md:109-110` says only: "Screen
    ensure and capability discovery invoke the configured helper with
    bounded streams." The Screens section of
    `docs/sandbox-terminal-screen-contract.md` is silent on it.
  - `crates/sandbox-runtime-assets/README.md:183-187` describes the shared
    decoder: a JSON object with `version` 1, `features.dynamic_resize` true,
    and the exact shared viewport bounds. Unknown fields pass, and "Every
    other reply, a JSON array included, gives no dynamic resize." That
    README describes the code of the shared crate. It sets no requirement
    for E2B or for the templates.
  - The E2B resize acknowledgment has the same array difference.
    `plans/follow-ups/e2b-resize-supervisor-not-shared.md` removes it without
    the user, because `docs/e2b-terminals-images-and-screens.md:110-112`
    requires the exact acknowledgment object. The capability reply has no
    such requirement, so this item stays apart from that one.
  - Every option keeps the rule on the fields: `version` 1,
    `features.dynamic_resize` true, and the exact shared viewport bounds. All
    three adapters apply it today, and
    `docs/instabox-terminals-images-and-screens.md:109-112` states the range
    part for InstaBox.
  - The screen fixtures of all three adapters send the object form:
    `crates/sandbox-e2b/src/backend/_tests_/screen_stack/support.rs:14`,
    `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:18`, and
    `crates/sandbox-instabox/tests/instabox_control/screen_support.rs:23`.
- **Problem:** E2B gives dynamic resize for a capability reply in array form,
  which Boat and InstaBox refuse. So one template reply can give different
  capabilities on E2B and on the other adapters.
- **Impact if no action:** A template that prints an array gets exact
  resizes on E2B and fixed sizes on Boat and InstaBox. The E2B copy stays a
  third rule that can drift.
- **Root question:** Which capability replies must give dynamic resize, so
  that every adapter applies one rule?
- **Options:**
  - **A.** Move E2B onto the shared decoder. Effort: Small.
    - E2B then refuses each array form and reports no dynamic resize for
      it. Add the three array forms to the E2B test at
      `ensure_tests.rs:120`.
    - Change `crates/sandbox-runtime-assets/README.md:16-17`, which says
      that `sandbox-e2b` uses only the atomic file writer and its
      reconciler.
    - Cost: a stricter validation at a boundary that no protocol doc
      states, so it needs the user.
  - **B.** Apply A, and state the reply form in the Screens section of
    `docs/sandbox-terminal-screen-contract.md`. Effort: Small.
    - The rule: a JSON object with `version`, `features.dynamic_resize`, and
      the five viewport bounds, where unknown fields pass.
    - Cost: a new shared requirement. The separate template release project
      must meet it.
  - **C.** Make the shared decoder accept the array forms, then move E2B.
    Effort: Small.
    - The shared test at `screen_capabilities_tests.rs:30` must change.
      Change `crates/sandbox-runtime-assets/README.md:16-17` as in A, and
      `:183-187`, which says that a JSON array gives no dynamic resize.
    - Cost: InstaBox then accepts a form that no fixture sends. Boat keeps
      its own decoder until
      `plans/follow-ups/screen-discovery-fallback-not-shared.md` lands. After
      that move, Boat accepts the array forms too, and the array case of the
      Boat test
      `crates/sandbox-boat/tests/boat_control/screen_stack_tests.rs:103`
      must change.
- **Left out:**
  - Change nothing. It fails the goal, because E2B keeps a second rule that
    can drift.
  - Move the decoder into `sandbox-interface`. It changes where the rule
    lives, not which replies pass, so it does not answer the root question.
- **Wider fix:** B. One written rule and the shared decoder keep E2B and the
  templates on one reply form. With
  `plans/follow-ups/screen-discovery-fallback-not-shared.md`, every adapter
  then uses that decoder.
- **Previous examples:** `plans/follow-ups/e2b-resize-supervisor-not-shared.md`
  records the same array difference for the E2B resize acknowledgment.
- **Related:**
  - `plans/follow-ups/screen-discovery-fallback-not-shared.md`: the Boat copy
    of the same rule, and the same E2B function, `detect_capabilities`. Its
    options B and E move Boat to the shared decoder with no change of any
    Boat result while the shared decoder keeps its object rule. Under C
    here, that move also makes Boat accept the array forms. Its option B
    also gives the adapters one shared discovery operation with the fallback
    inside it, and it reaches E2B only after the answer here. Neither item
    waits for the other.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: the same
    function, `detect_capabilities` in
    `crates/sandbox-e2b/src/backend/screen_stack.rs`. That item changes the
    `succeeded` check (`:121`, called at `:77`) that runs before the decode
    (`:80`), and A, B, and C here replace the decode. Whichever change lands
    second keeps the other. Neither item waits for the other.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: the same array
    difference in the other E2B screen reply, and the same kind of move. Its
    option C moves the E2B resize onto the shared module. If both items
    land, E2B uses the shared module for both replies. Neither item waits
    for the other.
- **Recommendation:** B. It moves E2B onto the decoder that InstaBox uses,
  and it states the form that every fixture already sends, so template
  builders can rely on it.
- **Decision:** Cal decided on 5 December 2026 to apply option B, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because the recommended option adds a stricter
  validation of the capability reply and a new shared requirement, and no
  recorded user decision covers either.
