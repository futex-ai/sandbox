# Port-token store name is defined twice

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, after its merge of the
  port-ingress work of pull request #35. The orchestrator of the primary
  branch decided on 4 December 2026 to keep the constant and to record this
  fix as an item. Corrected the same day after a fresh check of the item.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py:249-261`
  (`port_token_entry`, with the literal `'ports'` at `:258`),
  `crates/sandbox-instabox/src/trusted_runtime/helpers/image_ports.py:6-20`
  (`image_port_tokens_entry`, with its name check at `:9`),
  `crates/sandbox-instabox/src/trusted_runtime/layout.rs:14`
  (`PORT_TOKEN_STORE`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:23` (`SOURCE`)
  and `:185-189`,
  `crates/sandbox-instabox/src/backend/image_scrub.rs:27-30` (`EXTENSION`)
  and `:81`,
  `crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`,
  `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs:69`,
  `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py:34` and
  `:38`, and `crates/sandbox-instabox/tests/runtime_image/fixture.py:34-52`.
- **Reason:** Option A changes `port_tokens.py`, `port_tokens.rs`, and the two
  port-token test supports, and the image-preparation branch changes none of
  these files against its base `5434e11`.

- **Terms:**
  - **Port-token store:** the root-owned directory
    `/data/.sandbox-instabox/ports`, where port ingress keeps one token record
    for each published port.
  - **Helper source:** the Python text that one root command carries, which
    `image::root_command` sends with the name of the entry function to run.
- **Background:**
  - Port ingress writes the store through `port_token_entry(action,
    controller, state_root)` (`port_tokens.py:249-261`). `PortTokens` passes
    `layout::STATE` as the state root (`port_tokens.rs:185-189`). The helper
    opens the child with the literal name `'ports'` (`port_tokens.py:258`).
  - The image scrub removes the store through
    `image_port_tokens_entry(state_path, store)` (`image_ports.py:6-20`). It
    refuses a store name that is empty, `.`, or `..`, or that holds `/` or a
    NUL byte (`:9`). `scrub_and_measure` passes it `STATE` and the Rust
    constant `PORT_TOKEN_STORE`, `"ports"` (`layout.rs:14`,
    `image_scrub.rs:81`).
  - The two helpers run from different helper sources. `SOURCE`
    (`port_tokens.rs:23`) is `port_tokens.py` alone. `EXTENSION`
    (`image_scrub.rs:27-30`) joins `image_ports.py` and `image_swap.py`, and
    `image::helper_source` puts the shared image helpers around it
    (`crates/sandbox-runtime-assets/src/trusted_runtime/image.rs:24-26`). So
    no Python name reaches both helpers today.
  - So the store name has two definitions. If one changes alone, the scrub
    removes a child that does not exist, and the store stays.
    `image_port_tokens_entry` reports success for an absent store, as the
    test `image_port_token_cleanup_accepts_absent_state_and_store`
    (`crates/sandbox-instabox/tests/runtime_image.rs:55`) requires. A
    prepared image would then keep its port tokens.
  - Four test places hard-code the current form:
    - The TLS fake matches the helper arguments
      `[source, "port_token_entry", action, user, state_root]`
      (`crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs:69`).
    - The real-helper fixture of port tokens builds the store path with its
      own literal (`crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py:34`)
      and passes three arguments (`:38`).
    - The real-helper fixture of the image scrub builds the store path with
      `'ports'` and passes `'ports'` to `image_port_tokens_entry`
      (`crates/sandbox-instabox/tests/runtime_image/fixture.py:34-52`).
    - The unit test
      `image_scrub_uses_gate_controller_and_configured_arguments_in_order`
      pins the step arguments `["/data/.sandbox-instabox", "ports"]`
      (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`).
  - The orchestrator of the primary branch decided on 4 December 2026 to keep
    `PORT_TOKEN_STORE` and to record this fix as a follow-up item.
- **Problem:** The store name is the literal `'ports'` in `port_tokens.py`
  and the Rust constant `PORT_TOKEN_STORE`, which only the image scrub uses.
  Nothing keeps the two equal.
- **Impact if no action:** A rename of one definition passes every test that
  uses its own name, and the scrub then leaves the token store in each
  prepared image.
- **Root question:** How do port ingress and the image scrub use one
  definition of the store name?
- **Options:**
  - **A.** Pass `PORT_TOKEN_STORE` to `port_token_entry` as a fourth
    argument. Effort: Small.
    - `PortTokens::call` adds the argument after `layout::STATE`.
    - The helper checks the name with the check of `image_port_tokens_entry`
      (`image_ports.py:9`): not empty, not `.` or `..`, and no `/` or NUL
      byte.
    - The TLS fake matches the new argument (`support/port_tokens.rs:69`).
      The port-token fixture passes it (`fixture.py:38`) and builds its store
      path from it (`:34`).
    - The image tests do not change, because the scrub already passes the
      constant.
    - Cost: the helper signature changes in one commit with its Rust caller
      and its two test supports.
  - **B.** One Python constant in a new InstaBox helper file, and no Rust
    constant. Effort: Small.
    - `SOURCE` becomes the new file joined with `port_tokens.py`, and
      `EXTENSION` adds the new file, so both helpers read one name.
    - `image_port_tokens_entry` then takes no store argument, and the scrub
      step passes only `STATE`. The unit test (`image_scrub_tests.rs:39`) and
      the image fixture (`runtime_image/fixture.py:34-52`) change with it.
    - Cost: a new helper file for one name, two source compositions that
      must both include it, and it drops the constant that the decision of
      4 December 2026 kept.
  - **C.** Keep both definitions, and add a unit test that the helper source
    holds the same name as `PORT_TOKEN_STORE`. Effort: Small.
    - Cost: the test checks source text, and it catches a drift only after
      a change, instead of making the drift impossible.
- **Left out:**
  - Change nothing. It fails the goal, because the two definitions can drift
    apart.
- **Wider fix:** A. One constant in the layout then names the store for both
  helpers, as `layout::STATE` already names the state root for both.
- **Previous examples:**
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    TLS fake keeps a second copy of the token-store rules. Fix round 1 of the
    port-ingress review changed a rule of the helper, and commit `43c0361`
    had to copy the change into the fake.
- **Related:**
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    store and the same two helpers. Option A there makes the scrub use the
    lock of `port_tokens.py`, and this item makes both helpers use one store
    name. Whichever change lands second keeps the other. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    same class, a second definition of token-store facts, and the same TLS
    fake, `support/port_tokens.rs`. Option A here changes the argument match
    of that fake (`:69`), and option C there replaces its copied rules with
    scripted replies. Whichever change lands second keeps the other. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`: the
    same helper and both fakes of the token store. Its options D and E change
    `port_tokens.py` and both fakes, and option A here changes the helper
    signature and both fakes. Whichever change lands second keeps the other.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: the same
    exec, `PortTokens::call`. Its option E runs a new root entry in the same
    exec as the token helper, and option A here adds an argument to the token
    helper in that exec. Whichever change lands second keeps the other.
    Neither item waits for the other.
- **Recommendation:** A. It keeps the constant that the decision of
  4 December 2026 kept, and it gives both helpers that one name.
- **Action:** fix after merge, apply A, because A changes only port-ingress
  files that the image-preparation branch does not change against its base
  `5434e11`.
