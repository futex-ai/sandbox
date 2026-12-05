# Boat release wait hides a late PID

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a problem outside
  the scope beside finding 52, and a new problem from the check of
  finding 52. Options A to C come from finding 52, and option D comes from
  its check.
- **Location:** `crates/sandbox-boat/src/process/reader.rs:147-165` (the
  release step of `Reader::read`),
  `crates/sandbox-boat/src/process/wait.rs:27-74` (`Reader::wait`),
  `crates/sandbox-boat/src/process/cleanup.rs:12-55` (`Reader::run`),
  `crates/sandbox-boat/src/process/launch.rs` (`LaunchLease::release`),
  `crates/sandbox-boat/src/process/_tests_/gated_api.rs`,
  `crates/sandbox-boat/src/process/_tests_/startup_tests.rs:134-177` and
  `:180`, `crates/sandbox-boat/src/process/_tests_/drop_tests.rs:84-103`,
  and `docs/sandbox-process-contract.md:62-65` and `:74-79`.
- **Reason:** The Boat reader is older than the reviewed diff, and the gap
  needs a drop during a slow or failed release reply.

- **Terms:**
  - **Release:** the helper action that lets the detached supervisor start
    the workload. The reader sends it after the first live attach.
  - **PID grace:** up to three seconds after a consumer drop, in which the
    reader keeps reading to learn a late PID before cleanup.
  - **Detached supervisor:** the trusted root helper that starts and watches
    the caller's process apart from the HTTPS stream.
  - **Consumer drop:** the caller drops the returned event stream before its
    end.
- **Background:**
  - `docs/sandbox-process-contract.md:74-79` says: "On consumer drop, a
    decoded but undelivered PID is still eligible for cleanup. If the start
    request may have been sent but no PID is known yet, the adapter keeps the
    pending open and reader alive for at most three seconds after the drop,
    never beyond the absolute deadline, to learn a PID before killing. The
    ordinary idle timer does not cut short this bounded cleanup grace. If
    none arrives, it releases the provider stream without a kill".
  - The same doc says that the idle timer "resets only on fresh stdout or
    stderr arrivals" (`:62-65`).
  - `docs/boat-runtime.md:29` says: "A release handshake keeps short
    commands available for their first live attach."
  - `Reader::read` sends release after the first attach is live. It awaits
    `launch.release()` inside `self.wait(release, Boundary::Release)`
    (`reader.rs:147-165`). During that wait, it does not poll the attach
    stream, so it decodes no output and no start event.
  - In `Reader::wait`, a consumer drop after the first release poll starts
    the three-second grace. When the grace ends, the wait returns
    `TransportFailure`. A release reply with a failed exit ends the read at
    once with `TransportFailure`, and a failed release request ends it with
    the outcome of `Reader::wait` (`reader.rs:162-163`).
  - `Reader::run` spans `cleanup.rs:12-55`. It returns early with no
    `terminate` and no `clean` when the consumer is closed and no PID was
    observed (`:24-30`). It runs `terminate` or `ack`, and then `clean`, at
    `:31-50`.
  - The supervisor can start the workload before the release reply reaches
    the adapter. So a start event can already wait in the attach stream.
  - The InstaBox adapter copies this reader from Boat. Review round 1 of
    branch `calummoore/instabox-runtime-base-ip5a` fixed it there. At commit
    `246ca1c`:
    - the `release` field of `Reader` holds the pending release request
      (`crates/sandbox-instabox/src/process/reader.rs:35`, set at
      `:142-149`)
    - `Reader::wait` polls it beside the output reads
      (`crates/sandbox-instabox/src/process/wait.rs:58-83`)
    - `LaunchLease::disarm` hands over cleanup at the first poll that can
      dispatch release (`crates/sandbox-instabox/src/process/launch.rs:26-29`)
    - the reader waits for a pending release before completion
      (`reader.rs:92-97`)
    - after a drop, a failed or slow release reply does not end the grace
  - Its tests `drop_discovers_a_late_pid_while_the_release_reply_is_held`,
    `drop_discovers_a_late_pid_after_the_release_reply_fails`, and
    `workload_output_resets_idle_while_the_release_reply_is_held`
    (`crates/sandbox-instabox/src/process/_tests_/timing_tests.rs:15-102`)
    use a mock runtime transport.
  - No Boat unit harness both holds the release reply and feeds frames.
    `GatedApi` holds the release reply at `Point::Release`, and it fails the
    reply when `fail` is set
    (`crates/sandbox-boat/src/process/_tests_/gated_api.rs`).
    `startup_support::fixture` wraps it
    (`crates/sandbox-boat/src/process/_tests_/startup_support.rs:168`), but
    its attach stream ends in `stream::pending()` after the hello frame
    (`:119-124`), so it cannot deliver a start event or output during the
    hold. The timing fixture has a feed channel (`input`,
    `crates/sandbox-boat/src/process/_tests_/timing_support.rs:46` and
    `:59`), but no release hold.
  - Two Boat tests pin the rule that a drop with no PID sends no kill:
    `drop_before_release_cleans_state_but_dispatched_release_retains_unknown_pid_state`
    (`startup_tests.rs:134-177`) and
    `drop_without_a_decoded_pid_releases_after_grace_without_any_kill`
    (`drop_tests.rs:84-103`). The test
    `release_expiry_before_child_exit_preserves_deadline_and_idle_outcomes`
    (`startup_tests.rs:180`) covers the release timing.
  - The attempt-scoped `terminate` helper kills only after the PID, start
    time, boot ID, and supervisor checks. Its cancel marker also stops a
    child that has not started.
  - Boat has no typed refusal of a command that never started. Its runtime
    transport maps each status except 200, 401, 403, and 404 to
    `Unavailable`.
- **Problem:** The Boat reader waits for the whole release reply before it
  reads output again. A consumer can drop the stream while that reply stalls
  or fails. The grace then ends with no PID, although a start event can
  already wait in the stream, and cleanup skips `terminate`. Output that
  arrives during a slow reply also cannot reset the idle timer. So the call
  can end with `IdleTimeout` and a `terminate`, although the workload printed
  in time.
- **Impact if no action:** A workload that the caller cancelled can keep
  running until its supervisor deadline, and its private attempt staging
  stays. A slow release reply can also end a healthy stream with a false
  `IdleTimeout`.
- **Root question:** How does the Boat reader stop a workload that a
  dispatched release may have started, and keep its idle timer right,
  whether the release reply is slow or fails?
- **Options:**
  - **A.** On a consumer drop after release dispatch, stop the wait for the
    reply, and read output until the grace ends. Effort: Medium.
    - Cost: it does not fix the false `IdleTimeout`.
  - **B.** Keep reading output while release is pending, as the InstaBox fix
    of review round 1 does. Effort: Medium.
    - The same bounded reader state records the PID, enforces the timers, and
      keeps the release result. After a drop, a failed or slow release reply
      does not end the grace.
    - First give one Boat harness both parts: a release hold in
      `timing_support.rs`, like the InstaBox `ReleaseReply`
      (`crates/sandbox-instabox/src/process/_tests_/timing_support.rs:44`),
      or `GatedApi` around the timing fixture. Then add regression tests,
      copied from the three InstaBox tests above:
      - a start event during a held release reply
      - a start event during a failed release reply
      - workload output that resets the idle timer during a held release
        reply
    - Keep `release_expiry_before_child_exit_preserves_deadline_and_idle_outcomes`
      green.
    - Cost: it changes the control flow of the Boat reader and `Reader::wait`,
      and the Boat startup and drop tests must stay green.
  - **C.** Give the output reader a separate task that owns observation and
    timers across all control requests. Effort: Large.
    - Cost: more coordination for shutdown and completion. It reaches no
      more cases than B, because `ack` starts after the reader records the
      PID and the end.
  - **D.** After a drop, send the attempt-scoped `terminate` also when the
    grace ends with no PID, and send `clean` when it resolves. Effort: Small.
    - It stops the child at every timing: a slow reply, a failed reply, a
      slow attach, and a start event after the grace. It also removes the
      attempt staging that this path leaves.
    - It changes the expected actions of the two Boat tests that pin the
      rule of no kill.
    - Cost: it changes the shared drop rule "it releases the provider stream
      without a kill", so the user must decide it. It does not fix the false
      `IdleTimeout`.
- **Left out:**
  - A longer grace. It still waits on the same reply, and it reads no output.
  - Removal of the release request. The Boat release handshake keeps short
    commands available for their first live attach, as
    `docs/boat-runtime.md:29` says.
  - A supervisor lease that ends the workload when the reader stops renewing
    it. It breaks the same drop rule as D, and it adds a renewal request for
    every stream.
- **Wider fix:** D. It stops the child whatever made the reader miss the PID.
  It is blocked, because it changes the shared drop rule. B is the best
  option that is not blocked.
- **Previous examples:**
  - Commit `8c03c72` keeps the E2B reader alive through the drop grace.
  - The InstaBox reader of branch `calummoore/instabox-runtime-base-ip5a`
    had the same gap, and review round 1 fixed it with B.
- **Related:**
  - `plans/follow-ups/boat-refused-writer-reports-unconfirmed.md`: Boat has
    no typed refusal of a command that never started. When Boat gets one, a
    refused release after a drop can end the grace at once and run
    `terminate` and `clean`, as the InstaBox item
    `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md` plans.
    Neither item waits for the other.
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    reader and the same release step. Its option B sends a budget with the
    `release` command in `LaunchLease::release`. Whichever item lands second
    keeps the change of the other. Neither item waits for the other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same
    leftover. The no-PID drop path sends no `clean`, so the process bundle
    with argv, cwd, and environment stays. The lease of its option D would
    reclaim it. Neither item waits for the other.
  - `plans/follow-ups/boat-old-python-image-fails-after-caller-command.md`:
    a weaker link, the same file, `reader.rs`, which it cites only as
    evidence. The changes do not conflict.
  - `plans/follow-ups/boat-resize-unstarted-launch-keeps-fence.md`: the same
    functions, `LaunchLease`, `Reader::wait`, and the release step
    (`crates/sandbox-boat/src/process/reader.rs:147-165`). Its option A ports
    the InstaBox launch result, which the InstaBox release poll sets
    (`crates/sandbox-instabox/src/process/wait.rs:59-79`), and B here ports
    that poll. Build both on the same reader state. Whichever item lands
    second keeps the change of the other. Neither item waits for the other.
  - `plans/follow-ups/boat-process-result-waits-for-cleanup.md`: the same
    reader. Its option A changes the order of `Reader::run`, so that the
    outcome comes before the cleanup. Option B here changes the release
    wait, and option D here changes the drop path of `Reader::run`.
    Whichever item lands second keeps the change of the other. Neither item
    waits for the other.
  - `plans/follow-ups/manual-clock-boundary-checks-never-fail.md`: a weaker
    link, the same test. B here copies
    `workload_output_resets_idle_while_the_release_reply_is_held` into Boat.
    That item found that its check at `timing_tests.rs:85-86` reads
    `is_finished()` directly after `advance`, so it cannot fail. Copy the
    fixed form of that check. Neither item waits for the other.
- **Recommendation:** B. It is the best option that is not blocked, it also
  fixes the false `IdleTimeout`, and it keeps the readers of the two adapters
  alike. D best protects the codebase, but only the user can change the
  shared drop rule.
- **Action:** fix after merge, apply B, because the Boat reader is older than
  the reviewed diff and outside its scope.
