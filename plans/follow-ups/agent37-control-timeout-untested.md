# No test pins the Agent37 60-second timeout

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. A finding check of the review
  of the resumable and snapshot lane,
  `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`, found it. The
  gap is older than that lane.
- **Location:** `crates/sandbox-agent37/src/transport/route.rs:134-142`,
  `crates/sandbox-agent37/src/transport/http.rs:93`,
  `crates/sandbox-agent37/tests/agent37_control/power_timeout_tests.rs:16-74`,
  `docs/agent37-adapter.md:40-42`.
- **Reason:** The lane that found the gap did not own the transport tests.

- **Background:**
  - `docs/agent37-adapter.md:40-42` says: "A sleep or a start times out after
    120 seconds, and any other control request after 60 seconds."
  - `Route::timeout` sets the request timeout of each route: the configured
    create timeout for a create, 120 seconds for a sleep or a start, 900
    seconds for exec, and 60 seconds for every other route
    (`crates/sandbox-agent37/src/transport/route.rs:134-142`). The HTTPS
    client applies it to each request (`crates/sandbox-agent37/src/transport/http.rs:93`).
  - `power_requests_wait_120_seconds_for_a_held_reply`
    (`crates/sandbox-agent37/tests/agent37_control/power_timeout_tests.rs:16-74`)
    pins the 120-second limit with a held reply on paused time. It checks
    that the exchange is still open at 119.999 seconds and closed at 120
    seconds.
  - `create_body_timeout_requires_recovery_instead_of_a_retry`
    (`crates/sandbox-agent37/tests/agent37_control/transport_tests.rs:53`)
    covers the create timeout with a configured value of 1 second.
  - No test holds the reply of an instance read, a list, a delete, a signed
    URL, or a template read or delete. Exec has its own 20-second exchange
    limit (`crates/sandbox-agent37/src/transport/exec.rs:28`), so its
    900-second route timeout is only a backstop.
- **Problem:** No test pins the 60-second timeout of the other control
  requests.
- **Impact if no action:** A change of that value, or of the route that gets
  it, passes the suite. A read could then wait longer or shorter than the doc
  says.
- **Root question:** How do the tests prove the documented timeout of each
  control request?
- **Options:**
  - **A.** Copy the held-reply test of the 120-second limit for one read
    route, such as the instance read. Effort: Small.
  - **B.** Make the held-reply test a table over one route of each timeout
    class: a read, a sleep or a start, and a create with a configured value.
    Effort: Small.
- **Left out:** A unit test of the values that `Route::timeout` returns: it
  only repeats the constants, and it does not prove that the client applies
  them.
- **Wider fix:** B. One table covers each timeout class, also a class that a
  later route adds.
- **Previous examples:** `power_requests_wait_120_seconds_for_a_held_reply`
  pins the 120-second class in this way.
- **Related:** `plans/follow-ups/agent37-resume-wait-crosses-bound.md`: the
  same request timeouts. Its new test double can also hold a read reply.
- **Recommendation:** B. It costs little more than A and pins every class.
- **Action:** fix after merge, apply B, because the gap is older than the
  lane that found it and needs no change of the product code.
