# E2B resize deadline starts before the Start call

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, problems outside the
  scope that the finding checks of final review round 1 findings 2 and 102
  found. The two checks describe the same gap.
- **Location:** `crates/sandbox-e2b/src/backend/screen_resize.rs:65-71`,
  `crates/sandbox-e2b/src/backend/screen_resize.rs:170-183`,
  `crates/sandbox-e2b/src/process/split_run.rs:31-45`,
  `crates/sandbox-e2b/src/process/split_run.rs:106-108`,
  `crates/sandbox-e2b/src/process/wire.rs:103-108`.
- **Reason:** The code is unchanged from `origin/main`, and the branch that
  found it did not change the E2B resize code.

- **Terms:**
  - **Resize supervisor:** the trusted Python script `RESIZE_SUPERVISOR` at
    `screen_resize.rs:50-96`. It runs the template resize helper when the
    resize request has a deadline.
  - **Termination allowance:** the fixed 3 seconds, `TERMINATION_ALLOWANCE`
    at `screen_resize.rs:16`. The adapter keeps this time between the end of
    the helper's time and the transport deadline for the group stop and its
    report.
  - **envd:** the E2B service in the sandbox that starts processes and
    reports their events to the adapter.
  - **Session fence:** the guard that the caller keeps while an old resize
    can still run. `ScreenViewportResizeUnconfirmed` tells the caller to
    keep it.
- **Background:**
  - On 2026-11-24 the user chose the rule for a resize with a deadline. Only
    three normal supervisor exits prove that the helper ended: 0, 3, and 124.
    Status 124 means that the supervisor killed the helper's process group
    and reaped the helper. `docs/e2b-terminals-images-and-screens.md:117-136` states the rule.
  - A resize with a deadline gives the helper the time left minus the
    allowance, at most 15 seconds (`screen_resize.rs:152-158`,
    `screen_resize.rs:171`). The command runs the supervisor with that
    budget in milliseconds. The transport deadline is the budget plus the
    allowance (`screen_resize.rs:170-183`).
  - The transport fixes its absolute deadline before it sends the envd
    `Start` request (`split_run.rs:31-45`). The supervisor sets its cutoff
    to "now plus the budget" only when Python starts
    (`screen_resize.rs:65-66`).
  - So the `Start` request and the interpreter startup use part of the
    allowance. When they take more than about 3 seconds, the transport
    deadline comes before the supervisor's cutoff.
  - At the transport deadline, with no process end, the transport sends
    `SIGKILL` to the supervisor's PID through envd (`split_run.rs:106-108`,
    `wire.rs:103-108`). No process can catch `SIGKILL`, so the supervisor
    never runs its group stop (`screen_resize.rs:90-95`). The helper runs in
    its own session and group (`screen_resize.rs:67-71`), so the helper and
    its children keep running.
  - The output then has no exit code, so resize returns
    `ScreenViewportResizeUnconfirmed` (`screen_resize.rs:144-149`). The
    caller keeps its session fence, as
    `docs/sandbox-terminal-screen-contract.md:82-84` requires.
  - The E2B process start already has a `stdin` flag, which the adapter sets
    to `false` (`wire.rs:84`). The adapter calls envd's `SendInput`
    (`crates/sandbox-e2b/src/process/connect.rs:197`) only with PTY input:
    `send_input` builds `InputWire { pty }` (`wire.rs:94-101`,
    `wire.rs:186-188`). No doc or code in this repository describes stdin
    input for a process without a PTY, and nobody checked whether envd
    accepts it.
- **Problem:** The termination allowance starts before the `Start` request,
  but the supervisor's budget starts only at the Python launch. A slow `Start`
  or interpreter startup uses the allowance. When it uses all of it, the
  transport kills the supervisor before the supervisor can stop the helper's
  group.
- **Impact if no action:** The helper and its children keep running after the
  call returns, and they can resize the screen late. The caller must arrange
  cleanup for a resize that could have proved its group stop.
- **Root question:** How does an E2B resize keep its whole termination
  allowance, whatever time the `Start` request and the interpreter startup
  take?
- **Options:**
  - **A.** Change nothing. The result is already
    `ScreenViewportResizeUnconfirmed`, so the contract holds. The helper's
    group can keep running after a slow start. Effort: Small.
  - **B.** At the transport deadline of a resize, send `SIGTERM` to the
    supervisor first, wait a short bounded time, and then send `SIGKILL`.
    The supervisor already turns `SIGTERM` into a group kill and status 124
    (`screen_resize.rs:59-63`, `screen_resize.rs:77-79`,
    `screen_resize.rs:90-95`). Effort: Medium. Costs: the wire sends only
    `SIGNAL_SIGKILL` today (`wire.rs:103-108`). The wait must fit inside the
    allowance. A provider call stays on the critical path at the deadline,
    and a slow or failed call brings the gap back.
  - **C.** Give the supervisor its cutoff after launch, from the same point
    as the transport deadline. For example, the adapter sends the budget
    that is left on the supervisor's stdin after envd reports the start, and
    the supervisor sets its cutoff when it reads it. A slow `Start` then
    shortens the helper's time, and the allowance stays whole. Effort:
    Medium. Costs: the resize needs stdin, a stdin input that is not PTY
    input, and one more envd call before the helper runs. Check the envd
    process API for that input first. If envd has no such input, C needs
    another channel, for example a file that the adapter writes after the
    start.
- **Left out:**
  - A fixed launch reserve taken from the budget. It fails when the start
    takes longer than the reserve, and it shortens every resize.
  - A larger allowance. It fails for the same reason.
  - A wall-clock cutoff from the adapter host. It fails when the sandbox
    clock differs from the adapter clock.
- **Wider fix:** C. It gives the supervisor and the transport one start
  point, so no launch delay can use the allowance.
- **Previous examples:**
  - The Boat adapter copies this supervisor and has the same start-time gap:
    `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`.
  - Commit `8f9a785` added the group kill on timeout to this supervisor.
- **Related:**
  - `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: the same
    class in the Boat adapter. Its fix is the Boat form of option C. Neither
    item waits for the other.
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md`: the
    same supervisor lines, `screen_resize.rs:90-95`. Its option C adds a poll
    inside the same allowance, so fix this item first or in the same change.
  - `plans/follow-ups/e2b-resize-without-deadline-confirmation.md`: its
    option C runs every resize under the supervisor with a 15-second budget.
    This gap then also applies to resizes without a deadline.
  - `plans/follow-ups/e2b-resize-supervisor-fault-table.md` and
    `plans/follow-ups/e2b-resize-late-exit-cleanup-test.md`: they add cases
    to the Linux test `crates/sandbox-e2b/tests/screen_resize_deadline.rs`,
    which can also hold the regression test of this item. Neither item waits
    for this one.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: the same file,
    with the result match at `screen_resize.rs:144`. The fixes do not
    conflict.
  - `plans/follow-ups/e2b-resize-supervisor-not-shared.md`: the same E2B
    resize code, and a conflict. That item moves E2B onto the shared resize
    supervisor. Option C here gives the supervisor its budget on stdin, so
    after that move the change goes into the shared script. Boat starts the
    supervisor with no stdin
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/process.py:40`),
    and its exec request documents no stdin (`docs/boat-runtime.md:19-20`).
    So a budget on stdin in the shared script needs a Boat change, or that
    change stays out of the shared script. Whichever item lands second must
    resolve it.
  - `plans/follow-ups/resize-deadline-cap-untested.md`: a weaker link, the
    same E2B function, `command` (`screen_resize.rs:170-183`). Its option B
    computes the helper's budget in the shared resize module, and option C
    here sends that budget after the start. The changes do not conflict, and
    neither item waits for the other.
  - `plans/follow-ups/e2b-collected-run-waits-for-kill.md`: the same lines,
    `split_run.rs:106-108`. Its option A returns the result of the split
    collection before the kill, and option B here sends `SIGTERM` first and
    waits a short time before `SIGKILL`. Under A there, that sequence runs
    after the result. Whichever item lands second keeps the change of the
    other. Neither item waits for the other.
- **Recommendation:** C. It keeps the whole allowance without a provider call
  at the deadline. B is a smaller change, but it relies on a provider call at
  the critical moment.
- **Action:** fix after merge, apply C, because the code is unchanged from
  `origin/main` and outside the diff of the branch that found it.
