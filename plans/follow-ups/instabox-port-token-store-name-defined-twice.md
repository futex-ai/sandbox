# Port-token store name is defined twice

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, after its merge of the
  port-ingress work of pull request #35. The orchestrator of the primary
  branch decided on 4 December 2026 to keep the constant and to record this
  fix as an item. Corrected the same day after a fresh check of the item.
  That branch merged in commit `0033763`, pull request #36.
  Option D added on 2026-12-04 from the review of branch
  `calummoore/instabox-live-tests-7gkj`, round 1, finding 4. The same review
  changed the recommendation from A to D.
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
  `crates/sandbox-instabox/src/backend/_tests_/image_scrub_support.rs:33-47`
  (`STEPS`),
  `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs:69`,
  `crates/sandbox-instabox/tests/instabox_control/support/image_routes.rs:23`,
  `:63`, and `:94`,
  `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py:34` and
  `:38`, `crates/sandbox-instabox/tests/runtime_image/fixture.py:34-52`, and
  `crates/sandbox-instabox/README.md:12-17`, `:617`, and `:619`.
- **Reason:** Option D changes the image scrub, the port-token helper, and
  their tests, and the branch that found D,
  `calummoore/instabox-live-tests-7gkj`, changes none of them.

- **Terms:**
  - **Port-token store:** the root-owned directory
    `/data/.sandbox-instabox/ports`, where port ingress keeps one token record
    for each published port.
  - **Helper source:** the Python text that one root command carries, which
    `image::root_command` sends with the name of the entry function to run.
  - **Real-helper fixtures:** the port-token fixture
    `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py` and the
    image fixture `crates/sandbox-instabox/tests/runtime_image/fixture.py`,
    which run the real helpers as root on the local host.
  - **TLS fake:** the local TLS fake server of the `instabox_control` test
    target, which answers the InstaBox routes and the helper execs of the
    production client.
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
    - The port-token fixture builds the store path with its own literal
      (`crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py:34`)
      and passes three arguments (`:38`).
    - The image fixture builds the store path with `'ports'` and passes
      `'ports'` to `image_port_tokens_entry`
      (`crates/sandbox-instabox/tests/runtime_image/fixture.py:34-52`).
    - The unit test
      `image_scrub_uses_gate_controller_and_configured_arguments_in_order`
      pins the step arguments `["/data/.sandbox-instabox", "ports"]`
      (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`).
  - The ignored live test `live_instabox_prepared_image_restores_file`
    (`crates/sandbox-instabox/tests/live_instabox/image_tests.rs`) publishes
    port 49152 on the image source. A second port-ingress call before the
    preparation must return the same credential, so a token record exists.
    After the capture, InstaBox must still list the same private publication
    for the port, and a port-ingress call must return a new credential. So
    no record named that publication, and the scrub removed the record. That
    test runs only by hand, with an InstaBox key, so it does not guard the
    gate against a drift.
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
      The port-token fixture passes it (`runtime_port_tokens/fixture.py:38`)
      and builds its store path from it (`:34`).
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
  - **D.** Give the store one owner. Effort: Medium.
    - Add a remove entry to `port_tokens.py`. It opens the state directory
      and the store without creating them, takes `store_lock`, and removes
      the store.
    - Add `port_tokens.py` to the image helper `EXTENSION`
      (`image_scrub.rs:27-30`), and make the port-token scrub step call the
      new entry with `PORT_TOKEN_STORE`. Pass `PORT_TOKEN_STORE` to every
      entry of `port_tokens.py`, so the constant stays the only name.
    - D includes every change of A, because `port_token_entry` also takes
      the store name.
    - `image_ports.py` then keeps only the port-agent check, and no second
      module knows the store layout.
    - Size: the base64 image helper source grows from about 32,000 to about
      43,000 bytes. The command limit is 65,536 bytes
      (`crates/sandbox-instabox/src/transport/runtime.rs:28`). No top-level
      Python name of the two sources collides.
    - Cost: it changes these places in one commit:
      - the image helper source that `image::helper_source` builds, through
        `EXTENSION`
      - the port-token scrub step (`image_scrub.rs:81`) and its pinned
        arguments (`image_scrub_tests.rs:39`)
      - the entry list `STEPS` of the scrub unit tests, which names
        `image_port_tokens_entry`
        (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_support.rs:33-47`)
      - the two real-helper fixtures
      - the image routes of the TLS fake
        (`crates/sandbox-instabox/tests/instabox_control/support/image_routes.rs`),
        which accept only entries that start with `image_` (`:63`) and name
        `image_port_tokens_entry` (`:23`, `:94`)
      - the file list of the crate README: the paragraph that names the four
        InstaBox helpers (`crates/sandbox-instabox/README.md:12-17`) and the
        Key Code lines of `image_ports.py` (`:617`) and `port_tokens.py`
        (`:619`)
    - The Image Preparation section
      (`docs/instabox-terminals-images-and-screens.md:55`) and the Port
      Ingress section (`docs/instabox-runtime.md:141`) name no helper. Both
      stay true under D.
    - It also builds the shared store owner and lock that option A of
      `plans/follow-ups/instabox-image-scrub-races-port-publish.md` needs.
- **Left out:**
  - Change nothing. It fails the goal, because the two definitions can drift
    apart.
- **Wider fix:** D. One module then writes, locks, and removes the store, so
  a later change of the store layout cannot get past the scrub. A shares
  only the name, so the scrub keeps its own copy of the layout. Changed from
  A on 2026-12-04 by the finding check of the live-tests review.
- **Previous examples:**
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    TLS fake keeps a second copy of the token-store rules. Fix round 1 of the
    port-ingress review changed a rule of the helper, and commit `43c0361`
    had to copy the change into the fake.
- **Related:**
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    store and the same two helpers. Its option A makes the scrub take
    `store_lock`, wait for active leases, and then remove the store. D here
    does part of that work in the same way. It adds `port_tokens.py` to
    `EXTENSION`, opens the store without creating it, takes `store_lock`, and
    removes the store. So D builds the shared store owner and lock that
    option A there needs. One branch can do both, or D lands first.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    same class, a second definition of token-store facts, and the same TLS
    fake, `support/port_tokens.rs`. Options A and D here change the argument
    match of that fake (`:69`), and option C there replaces its copied rules
    with scripted replies. Whichever change lands second keeps the other.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`: the
    same helper and both fakes of the token store. Its options D and E change
    `port_tokens.py` and both fakes, and options A and D here change the
    helper signature and both fakes. Whichever change lands second keeps the
    other. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: the same
    exec, `PortTokens::call`. Its option E runs a new root entry in the same
    exec as the token helper. Options A and D here add an argument to the
    token helper in that exec. Whichever change lands second keeps the other.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-swapfile-scrub-zeroes-swap-header.md`: the
    same scrub step list in `scrub_and_measure`, the same unit test
    `image_scrub_uses_gate_controller_and_configured_arguments_in_order`, the
    same image fixture, and the same crate README. D here changes the
    port-token step (`image_scrub.rs:81`) and its pinned arguments
    (`image_scrub_tests.rs:39`). Its option C adds an argument to the
    swapfile step (`image_scrub.rs:86-89`) and to its pinned arguments
    (`image_scrub_tests.rs:45`). Its options B and C change the swapfile
    cases of the image fixture and the Image Preparation section. Its option
    B also changes the README. The changes do not conflict. Whichever change
    lands second keeps the steps and the arguments of the other. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    helper source. Its recommended option F adds a seal check as an
    InstaBox-only scrub step, for example a new entry of `EXTENSION`
    (`image_scrub.rs:27-30`). D here adds `port_tokens.py` to
    `EXTENSION`, so the base64 image helper source grows to about 43,000
    bytes. Both changes grow that source toward the command limit of 65,536
    bytes (`crates/sandbox-instabox/src/transport/runtime.rs:28`). Whichever
    change lands second checks the size against that limit. Neither item
    waits for the other.
  - `plans/follow-ups/image-cache-refusal-test-accepts-late-failure.md`: the
    same image step entries. Its option B makes each image helper source
    declare the set of its step entries, and the InstaBox set names
    `image_port_tokens_entry` today. D here puts `port_token_entry` into the
    image source and replaces `image_port_tokens_entry` with a new remove
    entry. Whichever change lands second puts the new remove entry in the
    InstaBox set and keeps `port_token_entry` out of it. Neither item waits
    for the other.
  - `plans/follow-ups/live-image-test-skips-restored-token-search.md`: the
    same store and the same live image test. Its option B searches the
    restored image for the original token in a paid run. D here gives the
    store one owner, which guards the store in the gate. Neither item waits
    for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same InstaBox step list and the same unit test
    `image_scrub_uses_gate_controller_and_configured_arguments_in_order`. The
    shared runner of its option C takes over the loop that runs the
    port-token step. Whichever change lands second keeps the steps of the
    other. Neither item waits for the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: a weaker
    link, the same function, `PortTokens::call`
    (`crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:167-216`).
    Its option E changes the exec mapping at `:198-202`, and options A and D
    here change the helper arguments at `:185-189`. Its option E also changes
    `run_helper` of the image scrub, which runs the step that D changes. The
    changes do not conflict. Neither item waits for the other.
- **Recommendation:** D. It is the structural wider fix, nothing blocks it,
  and it keeps `PORT_TOKEN_STORE`, which the decision of 4 December 2026
  kept.
- **Action:** fix after merge, apply D, because D changes the image scrub,
  the port-token helper, and their tests, which the branch that found D does
  not change.
