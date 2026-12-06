# Live loggers print raw provider codes

- **Severity:** High. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-04, from branch `calummoore/instabox-live-tests-7gkj`,
  review round 1, finding 3 (its wider fix) and the problem outside the scope
  that the finding check of finding 3 found in the Boat live logger.
- **Location:**
  - Live loggers: `crates/sandbox-boat/tests/live_boat/transport.rs:99-126`
    (`report` and `safe_tag`), and
    `crates/sandbox-instabox/tests/live_instabox/transport.rs:16-39`
    (`KNOWN_ERROR_CODES`) and `:127-138` (`error_code_label`).
  - Code matches of the InstaBox decoder, in
    `crates/sandbox-instabox/src/control/`: `refusal.rs:19-46`, `:59-77`, and
    `:83-96`, `acknowledgment.rs:30-31`, `deletion.rs:96`, `polling.rs:29`,
    `snapshots.rs:145`, `transition.rs:115`, and `creation.rs:123`.
  - Code matches of the Boat decoder:
    `crates/sandbox-boat/src/control/refusal.rs:45-50`, `:59-76`, and
    `:85-88`.
  - Reply `type` checks of the Boat decoder, in
    `crates/sandbox-boat/src/control/`: `refusal.rs:95`, `client.rs:128`,
    `deletion.rs:38-39`, `host.rs:95`, `lifecycle.rs:54` and `:92`,
    `network.rs:109`, `sandboxes.rs:49`, `:75`, and `:116`, `snapshots.rs:44`,
    `:65`, `:98`, and `:126`, and `stop.rs:96` and `:138`. Also
    `crates/sandbox-boat/src/runtime/client.rs:70`, `:95`, `:151`, and
    `:176`.
- **Reason:** Option B adds a public adapter item that no requirement covers,
  and the branch that found the problem does not change the Boat live suite.

- **Terms:**
  - **Live logger:** the test transport of a live test target that wraps the
    production client and prints the method, route, and HTTP status of each
    request.
  - **Provider code:** the machine-readable error identifier in a provider
    reply, for example `error.code` in an InstaBox error envelope.
  - **Reply `type`:** the `type` field of a Boat reply, such as
    `sandbox.error` or `sandbox.created`, which the Boat decoder compares
    with the value that it expects.
  - **Decoder:** the adapter code that maps a provider reply to a typed
    result, under `src/control/` of each adapter crate, and for Boat also in
    `src/runtime/client.rs`.
- **Background:**
  - Each live suite prints protocol facts so that a person can read a paid
    live run afterwards.
  - Only the InstaBox crate README states an output rule for its live tests
    (`crates/sandbox-instabox/README.md:565-569`). The tests print a provider
    error code only when it is in a fixed list of the codes that the adapter
    handles. They never print the key or a port token.
  - The Boat live section (`crates/sandbox-boat/README.md:361-378`) and the
    E2B live section (`crates/sandbox-e2b/README.md:361-382`) state no output
    rule.
  - The Boat live logger prints any reply `type` or provider code of 1 to 64
    bytes made of lowercase ASCII letters, `.`, and `_` (`safe_tag`,
    `crates/sandbox-boat/tests/live_boat/transport.rs:120-126`). A filter on
    characters cannot tell an error identifier from a credential of the same
    shape.
  - The InstaBox live logger had a similar filter, which also accepted ASCII
    digits. The fixture port token `ibp_before`
    (`crates/sandbox-instabox/tests/instabox_control/ingress_timing_tests.rs:34`)
    passed that filter, and it passes the Boat filter. The review of the
    InstaBox live tests graded this High, as a security problem.
  - The fix of that review prints a code only when the code equals an entry
    of the closed list `KNOWN_ERROR_CODES`
    (`crates/sandbox-instabox/tests/live_instabox/transport.rs:16-39` and
    `:127-138`). For any other code, it prints
    `HTTP {status}, code not in the known list` (`:64`, `:136`). It prints
    the HTTP status alone only when the body has no error envelope (`:66`).
  - The list holds 22 codes. The seven InstaBox decoder files of the Location
    line match 20 of them. The other two, `delete_confirmation_required` and
    `not_found`, are in no `src` file.
  - The Destruction And Conformance section of `docs/instabox-adapter.md`
    names those two codes (`:215-216`). The decoder handles their replies by
    the HTTP status, for example a `404` that ends a delete
    (`crates/sandbox-instabox/src/control/deletion.rs:56`).
  - Nothing keeps the list and the decoder equal.
  - The Boat decoder matches provider codes only in
    `crates/sandbox-boat/src/control/refusal.rs`. It checks the reply `type`
    in 20 places, which the Location line lists.
  - The E2B live suite prints no provider code. Its live tests under
    `crates/sandbox-e2b/tests/live_e2b/` have no print call.
- **Problem:** The Boat live logger prints raw provider text that passes a
  character filter, so a malformed reply can put a credential in a live log.
  That is the security problem that the review graded High for InstaBox. The
  InstaBox list is a second copy of the decoder's codes, so a code that the
  decoder learns later prints as `not in the known list`.
- **Impact if no action:** A Boat live run can print a credential that a
  provider reply carries in `type` or `code`. An InstaBox live run hides the
  name of each code that the decoder learns later.
- **Root question:** How do the live loggers name provider failures without
  printing provider text?
- **Options:**
  - **A.** Copy the InstaBox fix into the Boat live logger. Effort: Small.
    - A closed list in the Boat live suite holds the provider codes and the
      reply `type` values that the Boat decoder handles.
    - Any other value prints as `not in the known list`, as in the InstaBox
      live logger.
    - A is the direct fix. It changes only the Boat live suite, so it needs
      no user decision.
    - Cost: a second copied list, in Boat. Nothing keeps either list equal
      to its decoder.
  - **B.** Give the InstaBox and the Boat adapter crates each one closed set
    of the values that its decoder handles. Effort: Medium.
    - The InstaBox set holds the provider codes. The Boat set holds the
      provider codes and the reply `type` values.
    - The set can be an enum with a `&'static str` label, which the decoder
      uses for its matches.
    - Each live logger maps the code of a reply, and for Boat also its
      `type`, through that set and prints only the label.
    - The InstaBox set also holds `delete_confirmation_required` and
      `not_found`, so the live log keeps naming them.
    - `KNOWN_ERROR_CODES` and the Boat `safe_tag` filter go.
    - E2B stays as it is, because its live suite prints no provider code.
    - Cost: a public item in each of the two adapter crates that only the
      live tests use outside the crate. No requirement covers it.
  - **C.** Print only the method, the route, and the HTTP status in every
    live logger. Effort: Small.
    - The typed adapter error in a failed test still names each handled
      failure.
    - Cost: a live log no longer names the code of a call in the middle of
      an operation, such as a retried `operation_conflict`.
- **Left out:**
  - A guard that refuses known credential prefixes, such as `ibp_`. A new
    kind of credential still passes, and B removes the case instead of
    detecting it.
  - Change nothing. It fails the goal, because the Boat live logger can
    print a credential.
- **Wider fix:** B. Only labels that the adapter owns can reach the output,
  so a change of a credential shape cannot leak, and no list is copied.
- **Previous examples:** The InstaBox live logger of branch
  `calummoore/instabox-live-tests-7gkj` before its review fix, which filtered
  codes by their characters. The Boat live logger,
  `crates/sandbox-boat/tests/live_boat/transport.rs:99-126`.
- **Related:**
  - `plans/follow-ups/live-snapshot-cleanup-copies-marker-check.md`: the same
    cause. A live test copies an adapter rule that the adapter does not
    expose. Both items come from the same review round of the live tests.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-refusals-ignore-reason.md`: options that
    conflict. Its recommended option B learns the unknown code of the
    daily-cap refusal from a live run. The InstaBox live logger prints no
    unknown code, today or under B here. So that run cannot read the code
    from the live log. Its option B also changes `start_refusal`
    (`crates/sandbox-instabox/src/control/refusal.rs:14-51`), which the list
    copies. Whichever change lands second adds the new code to the list, or
    to the set of B here. Neither item waits for the other.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: a
    weaker link, the same code matches. Its Location
    `crates/sandbox-instabox/src/control/polling.rs:20-35` holds the
    `operation_conflict` match at `:29`. Its option C returns each
    `409 operation_conflict` as a typed conflict. So it moves code matches
    that the list and B here must cover. Neither item waits for the other.
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: a weaker
    link, the same code matches. Its Location
    `crates/sandbox-instabox/src/control/transition.rs:108-123` holds the
    `restore_failed` match at `:115`. Its options read the error code of a
    failed resume in a new place, such as the operation log entry of
    `crates/sandbox-instabox/src/control/logs.rs:20-30`. The list and B here
    must cover that place. Neither item waits for the other.
  - `plans/follow-ups/instabox-live-harness-lacks-request-times.md`: a weaker
    link, the same file,
    `crates/sandbox-instabox/tests/live_instabox/transport.rs`. Its option A
    adds the time of each request to the lines that the InstaBox live logger
    prints, and options B and C here change the code label of the same
    lines. Option A here changes only the Boat logger. The changes do not
    conflict. Neither item waits for the other.
- **Recommendation:** B. It closes the Boat leak and removes the InstaBox
  copy with one rule for the two adapters that print provider codes. If the
  user does not want the public item, A closes the Boat leak without a
  decision.
- **Action:** ask the user, because B adds a public item to the InstaBox and
  Boat crates that only the live tests use outside its crate, and no
  requirement covers it.
