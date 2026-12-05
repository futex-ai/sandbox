# Publish window is not carried with the lease

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Code structure.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, review round 2, finding 10: the
  wider fix C that the final call split off. The branch applied the direct
  fix, option D of the check of finding 10. The options keep these letters.
- **Location:** `crates/sandbox-instabox/src/backend/ingress/lease.rs:52-93`
  (`resolve`, with `lease_end` at `:55` and the call of `publish_or_rotate`
  at `:74-80`), `:20-25` (`ClaimOutcome`), and `:101-119` (`claim`),
  `crates/sandbox-instabox/src/backend/ingress/publication.rs:17-36`
  (`publish_or_rotate`) and `:38-47` (the window check in `publish`),
  `crates/sandbox-instabox/tests/instabox_control/ingress_timing_tests.rs:84-126`
  (`ingress_does_not_publish_after_its_lease_window`), and
  `crates/sandbox-instabox/tests/instabox_control/ingress_timing_transport.rs`
  (`DelayedReply` and `observed_with_hold`).
- **Reason:** The window type of C must also carry the extended window of
  option D of `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`,
  which waits for the user.

- **Terms:**
  - **Lease:** the 30-second permission in the root-owned token record that
    lets one port-ingress call publish or rotate the port.
  - **Claim:** the token-helper action that returns a stored token, reports
    another call's lease, or takes the lease for the call.
  - **Publish window:** the time in which a call may start a publish or a
    rotation. It ends 30 seconds after the call asks for the lease, or at the
    end of the call budget, whichever comes first.
  - **`ObservedTransport`:** the test transport in
    `ingress_timing_transport.rs`. It wraps the TLS transport of the fake
    server, counts the port listings, and can hold one completed reply.
- **Background:**
  - The section Port Ingress of `docs/instabox-runtime.md` says: "A call
    starts a publish or a rotation only while its own lease is sure to hold.
    So it starts none more than 30 seconds after it asks for the lease."
  - `resolve` computes the window end, `lease_end`, once in each pass of its
    loop, after the first listing and just before the first claim of the
    pass (`lease.rs:55-56`). It is the earlier of the call deadline and
    30 seconds later. The second claim of a pass, under the lease
    (`lease.rs:69`), does not compute it again. `resolve` passes `lease_end`
    to `publish_or_rotate`, and `publish` sends no request at or after it.
    The call then fails with retryable `BackendUnavailable` and releases its
    lease.
  - So the window start lives in `resolve`, apart from the claim that takes
    the lease. A change that moves the `lease_end` line after the claim, or
    computes it again, lets a late claim reply make the window longer.
  - Fix round 2 moved the listing after each read of a stored token into
    `PortLease::claim`. That method now returns a `ClaimOutcome`, whose
    `Acquired` value carries the publication of the record.
  - Fix round 2 also turned the test
    `ingress_does_not_publish_after_its_lease_window` into a table of three
    literal cases: a late claim reply, a late listing under the lease, and a
    late reply of a plain publish without a token before the follow-up
    rotation. Each case holds its reply in `ObservedTransport` and advances
    31 virtual seconds. Each case expects retryable `BackendUnavailable`, the
    helper actions `claim` and `release`, and zero, zero, and one publish
    requests. This test now guards the window.
  - Option D of `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`
    extends the lease before a rotation to cover the 60-second request bound
    and a margin. With D, the window that publication needs is no longer a
    fixed 30 seconds.
- **Problem:** The publish window is computed in `resolve` and passed apart
  from the lease that it protects. Only a test keeps its start before the
  claim, and the types do not.
- **Impact if no action:** A refactor of `resolve` can start the window after
  a late claim reply. A second call can then take the lease before the first
  call starts its rotation, and one call can revoke the token of the other.
  The table test finds this today, but only for the three late replies that
  it lists.
- **Root question:** How does publication always use the window that started
  when the call asked for the lease?
- **Options:**
  - **C.** Capture the window start inside `PortLease::claim`, just before the
    helper claim. Carry the window in the claim result that publication
    needs, such as the `Acquired` value of `ClaimOutcome`, and let
    `publish_or_rotate` take only that value. Keep the delayed-reply test.
    Cost: it changes the interface between the lease claim and publication.
    Effort: Medium.
  - **D.** Keep the window in `resolve`, and keep the table test that the
    branch added as the only guard. It changes nothing. Cost: each new reply
    that can come late before a publish needs its own test case. Effort:
    Small.
- **Left out:**
  - Options A and B of the finding, other ways to delay one reply in a test:
    a hold of the claim reply on the TLS server, and an injected runtime
    transport. D already holds each late reply in the existing
    `ObservedTransport`.
  - A wall-clock delay. It makes the result depend on the speed of the
    machine.
  - A copy of the table test as a unit test with mocks. It repeats the table
    test and puts nothing into the types.
  - An automatic test that holds each request in turn. It only finds the
    problem, and C prevents it.
  - The item has two options, because C is the only change that puts the
    window into the types, and D is the change-nothing choice.
- **Wider fix:** C. Publication then uses the window that started when the
  claim started.
- **Previous examples:** `plans/follow-ups/e2b-resize-deadline-starts-before-start.md`:
  on E2B, the termination allowance of a resize starts before the `Start`
  request, but the budget of the supervisor starts only at its launch. There
  too, a time limit starts apart from the step that it bounds.
- **Related:**
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`:
    work that waits for the answer. Its option D extends the lease before a
    rotation, so the window type of C here must carry that extended window.
    Choose the two changes together. This item waits for the answer there.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: a
    weaker link, the same tests. Its option C changes how the table test
    here gets its claim replies from the fake token store. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-port-publish-has-no-precondition.md`: a
    weaker link, the same function, `publish_or_rotate`. Its option A sends
    the listed publication ID with each publish, and C here changes what
    `publish_or_rotate` takes from the claim. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`: a
    weaker link, the same files. The end of the publish window gives
    retryable `BackendUnavailable`, a result that the answer there must
    state. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: a weaker
    link. Its option E runs the desktop steps in the exec of the first
    claim. That exec starts after `lease_end` is set, so the desktop steps
    use part of the 30-second publish window. Neither item waits for the
    other.
  - `plans/follow-ups/manual-clock-boundary-checks-never-fail.md`: the same
    test. This item counts on
    `ingress_does_not_publish_after_its_lease_window` to guard the window.
    That item found that the pending check of the test at
    `ingress_timing_tests.rs:115-116` cannot fail, because it reads
    `is_finished()` directly after `tokio::time::advance`. Its fix makes the
    check able to fail. Neither item waits for the other.
- **Recommendation:** C. It keeps the window with the lease that it protects,
  so no change of `resolve` can move its start.
- **Decision:** Cal decided on 5 December 2026 to apply option C, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** ask the user, because the window type of C depends on the
  answer to `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`.
