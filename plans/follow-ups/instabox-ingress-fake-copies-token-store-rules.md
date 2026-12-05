# The ingress test fake copies token-store rules

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, review round 2, finding 9: the
  wider fix C that the final call split off. The branch applied option A of
  that finding. Option D and the property test under Left out come from the
  check of finding 9. The options keep these letters.
- **Location:** `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs:117-176`
  (`apply`, the copied rules) and `:33-38` (`TokenState`, with the test-only
  `winner_on_store`),
  `crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:60-68`
  (the route to the fake token store),
  `crates/sandbox-instabox/tests/instabox_control/ingress_support.rs`
  (`actions` at `:44-46`, `active_lease` at `:55-68`, and `stored` at
  `:70-75`, which use the fake),
  `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py:202-246`
  (`evaluate_lease`, `claim`, and `apply`),
  `crates/sandbox-instabox/tests/runtime_port_tokens.rs`,
  `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`, and the 18
  ingress TLS tests that reach the token helper, in
  `crates/sandbox-instabox/tests/instabox_control/ingress_tests.rs`,
  `crates/sandbox-instabox/tests/instabox_control/ingress_timing_tests.rs`,
  and `crates/sandbox-instabox/tests/instabox_control/ingress_validation_tests.rs`.
- **Reason:** C rewrites the fake helper of the 18 ingress TLS tests that reach
  the token helper, and it came up in the last fix round of the branch, which
  no re-review reads.

- **Terms:**
  - **TLS fixture:** the local HTTPS fake server of the integration tests in
    `crates/sandbox-instabox/tests/instabox_control/`. It runs the production
    client with no InstaBox account.
  - **Token helper:** the root Python helper `port_tokens.py`. It keeps the
    token record of each port and its lease, with the actions `claim`,
    `store`, and `release`.
  - **Fake token store:** the hand-written model of the token helper in
    `support/port_tokens.rs`. The TLS fixture runs it for each token-helper
    exec.
  - **Real-helper tests:** the `runtime_port_tokens` test target. It runs the
    real token helper as root through passwordless `sudo` against disposable
    directories.
  - **Lease:** the 30-second permission in the token record that lets one
    port-ingress call publish or rotate the port.
- **Background:**
  - The TLS fixture acts out the token helper from the exact exec command and
    stdin manifest. It routes a command that contains ` port_token_entry `
    to the fake token store (`support/runtime_routes.rs:60-68`).
  - `apply` of the fake token store copies the rules of the helper:
    - A claim replies `leased` while another call holds an active lease.
    - A claim whose publication matches the stored record replies `current`,
      and it clears the call's own lease.
    - Each other claim takes the lease.
    - A store succeeds only while the call owns the lease. Otherwise it
      replies `lost`.
    - A release clears the call's own lease.
  - The fake models a lease as an owner and an `active` flag, with no clock.
    The real helper measures each lease on the monotonic clock of the machine,
    with the boot ID of the machine.
  - Fix round 1 of the port-ingress review changed the helper, so that a
    claim checks another call's lease before the publication match. The same
    change had to be copied into the fake, in commit `43c0361`.
  - The fake also has a test-only hook, `winner_on_store`. It installs a
    winning record at the next store, so that the store replies `lost`. The
    test `ingress_reads_the_winning_record_after_a_lost_store`
    (`ingress_tests.rs:217-229`) uses it. So the real helper never gets that
    late store in the TLS suite.
  - Review round 2 found that this late-store case passed in the fake only.
    The branch applied option A of that finding. Fix round 2 added the case
    to the real-helper tests: a takeover after the first lease ends, a
    winning store, and the old owner's store, which replies `lost` and leaves
    the winning record unchanged (`fixture.py:106-119`, in the `active`
    scenario of `root_port_tokens_active_foreign_lease_fences_writes`).
  - The ingress TLS suite has 25 tests: 9 in `ingress_tests.rs`, 4 in
    `ingress_timing_tests.rs`, and 12 in `ingress_validation_tests.rs`. Seven
    tests of `ingress_validation_tests.rs` stop before any exec: the
    functions at lines 20, 34, 48, 67, 78, 87, and 103. The other 18 tests
    reach the token helper, and the fake token store records their actions.
  - The real helper runs only as root. The real-helper tests need Linux,
    passwordless `sudo`, and Python 3.10 or later at `/usr/bin/python3`, as
    the Development section of `crates/sandbox-instabox/README.md` says.
- **Problem:** The fake token store is a second copy of the claim, store, and
  release rules of the helper. A rule change in the helper passes the TLS
  suite until someone copies it into the fake. A fake-only result, such as the
  `lost` reply of `winner_on_store`, can hide a regression of the helper.
- **Impact if no action:** The ingress TLS tests can pass while the real
  helper behaves differently. Each rule change of the helper costs a second
  edit in the fake, as fix round 1 showed.
- **Root question:** How do the tests keep each token-store rule in one place,
  so that the ingress tests cannot pass with a rule that the real helper does
  not have?
- **Options:**
  - **C.** Move each persistence assertion to the real-helper tests. In the
    TLS fake, give scripted helper replies for the tests of the adapter
    protocol, such as `current`, `leased`, `acquired`, `stored`, and `lost`
    in a set order. Keep each existing assertion, and remove the copied rules
    and `winner_on_store`. Cost: it changes the fixtures of the 18 ingress
    tests that reach the token helper. Effort: Medium.
  - **D.** Run every ingress TLS case on the real helper behind the TLS
    server, with root-owned seeded records, and delete the hand-written
    store. Costs: one root process for each helper call across 18 tests,
    `sudo` for the `instabox_control` target, rewrites of the account and the
    state root, and a link from the paused tokio clock to `time.monotonic`.
    Effort: Large.
- **Left out:**
  - A property test of the helper's state machine at its root entry, compared
    with a small reference model. The check of the finding proposed it as
    option E. It fails the goal: the reference model is a second statement of
    the rules, it only finds drift, and the hand-written fake stays. It also
    costs a new dev-dependency or a seeded generator, and gate time.
  - More assertions in the fake. They cannot find a regression of the real
    helper.
  - A test of the real helper for the late-store case only, behind the TLS
    server, which was option B of the finding. It covers one case and keeps
    the copy for every other case.
  - A unit test without root of a function that the helper splits out. It
    misses the root entry, the file checks, and the lock, and the copy in the
    TLS fake stays.
  - A coverage or mutation gate. It only finds drift, it adds a gate, and the
    copy stays.
  - A shared case table that checks the fake against the helper. It keeps the
    copy and only finds drift, and C removes the copy at about the same cost.
  - Change nothing. It fails the goal, because each rule change needs a
    second edit.
  - The item has two options, because each other approach keeps a second
    statement of the rules.
- **Wider fix:** C. The tests that assert persistence then run the code that
  owns it.
- **Previous examples:**
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the
    trusted-runtime tests build their own copies of the product launcher, so
    a change of the product launcher still passes them.
  - Fix round 1 of the port-ingress review copied a rule change of the helper
    into the fake, as the Background says.
- **Related:**
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`: its
    options D and E change the token helper and both fakes of the token
    store. C here makes the change in the TLS fake smaller. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: the same
    file, `support/port_tokens.rs`. Its option E makes the fake token store
    act out a new root entry in the same exec. Whichever item lands second
    keeps the change of the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-ingress-publish-window-not-carried.md`: a
    weaker link, the same tests. The table test
    `ingress_does_not_publish_after_its_lease_window` runs on the fake token
    store, so C here changes how that test gets its claim replies. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`: a
    weaker link. Its option B adds a `429` case to `ingress_validation_tests.rs`,
    and that case runs on the fake token store. C here converts it with the
    other ingress tests. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same class in the shared runtime tests: a test copy of product
    code that misses product changes. The items share no code. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-port-token-store-name-defined-twice.md`: the
    same class, a second definition of token-store facts, and the same TLS
    fake, `support/port_tokens.rs`. Option A there changes the argument match
    of that fake (`:69`), and option C here replaces its copied rules with
    scripted replies. Whichever change lands second keeps the other. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: the same
    token-store rules. Option A there adds a rule and a reply, `removed`, to
    the helper and to the TLS fake that copies its rules. Both items change
    `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
- **Recommendation:** C. It keeps each persistence rule in the helper and its
  root tests, and the TLS fake keeps only the replies of the protocol. D runs
  a root process for each helper call of 18 tests.
- **Action:** fix after merge, apply C, because C rewrites the fake helper of
  the 18 ingress TLS tests that reach the token helper, and it came up in the
  last fix round, which no re-review reads.
