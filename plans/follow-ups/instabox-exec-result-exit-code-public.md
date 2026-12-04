# InstaBox exec callers read the raw exit code

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Code structure.
- **Added:** 2026-12-04, from branch `calummoore/instabox-terminals-4o56`,
  review round 2: the wider fix E of the finding check of finding 10. The
  branch applied option B. The options keep the letters of the finding and
  its check.
- **Location:** `crates/sandbox-instabox/src/runtime/exec.rs` (`ExecResult`,
  its field `exit_code`, `confirmed_exit_code`, `normal_stdout`,
  `quiet_exit`, and `succeeded`),
  `crates/sandbox-instabox/src/terminal/input.rs:108` (`deliver`),
  `crates/sandbox-instabox/src/terminal/record.rs:56` (`read`),
  `crates/sandbox-instabox/src/terminal/transcript.rs` (`read_range`),
  `crates/sandbox-instabox/src/terminal/operations.rs:59` (`close`),
  `crates/sandbox-instabox/src/files/read.rs:67` (`read_chunks`),
  `crates/sandbox-instabox/src/files/write.rs:132` (`precommit`) and `:151`
  (`committed`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:98-99`
  (`Attempt::prepare`),
  `crates/sandbox-instabox/src/trusted_runtime/attempt/terminal.rs`
  (`Attempt::run_terminal_launch`), and
  `crates/sandbox-instabox/src/runtime/_tests_/exec_tests.rs`.
- **Reason:** Callers on the open InstaBox image-preparation and port-ingress
  branches also read `exit_code`, so the change fits after those branches
  merge.

- **Terms:**
  - **`ExecResult`:** the decoded reply of one InstaBox exec, in
    `crates/sandbox-instabox/src/runtime/exec.rs`. It holds stdout, stderr,
    the exit code, and the flags `timedOut`, `truncated`, `signal`,
    `invalidUtf8`, and `oomKilled`.
  - **Confirmed exit:** a reply whose command did not time out, did not get
    a signal, and was not killed for lack of memory. Its exit code is the
    status of a command that ended by itself.
  - **Quiet exit:** a confirmed exit with empty stdout and stderr, and with
    no truncation and no invalid UTF-8 (`quiet_exit`).
  - **Supervisor:** the detached root Python process that owns the PTY, the
    transcript, and the control socket of one terminal (`terminal_supervise`
    in
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/terminal.py:143-202`).
    The terminal launcher starts it with `setsid -f`
    (`terminal_launch_detached` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:109-119`).
  - **Staging:** the private directory of one attempt under the staging root
    of the controller, `/data/home/.sandbox-instabox/<attempt ID>` on
    InstaBox (`STAGING_ROOT` in
    `crates/sandbox-instabox/src/trusted_runtime/layout.rs:10`). It holds the
    bundle of the attempt, `bundle.json`, with the manifest and the helper
    sources. For a launch, this launch bundle must stay until the supervisor
    loads it. The supervisor removes its own staging when its start ends,
    with or without a published record (`clean_attempt` at
    `terminal.py:182-187`).
- **Background:**
  - Every field of `ExecResult` is private except `exit_code`, which is
    `pub(crate)`.
  - A fix of 4 December 2026 on branch `calummoore/instabox-terminals-4o56`
    added `confirmed_exit_code`. It returns the exit code only for a
    confirmed exit.
  - `normal_stdout` builds on that method. It returns stdout only for a
    confirmed exit with no truncation, no invalid UTF-8, and empty stderr.
    `quiet_exit` is `normal_stdout() == Some("")`. `succeeded` is exit code 0
    and a quiet exit.
  - The terminal launcher makes its staging cleanup decision with
    `confirmed_exit_code` (`Attempt::run_terminal_launch`). A confirmed
    nonzero exit proves that no supervisor started, so the launcher cleans
    the staging. Before that fix, the launcher decoded each reply a second
    time, through its own `LaunchFailure` type.
  - A one-time Bash check of 4 December 2026 supports that proof. It gave
    exit 0 for `setsid -f` with a failing child, and exit 1 or 127 with an
    empty reply for a failure before the fork.
  - The detached launch command sends the streams of the launcher to
    `/dev/null` (`terminal_launch_detached` in
    `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:109-117`).
    So output in a launch reply does not come from the launcher.
  - Each other caller reads the raw field next to a check that requires a
    confirmed exit:
    - `deliver` in `terminal/input.rs:108` matches the field together with
      `normal_stdout`.
    - `read` in `terminal/record.rs:53-61`, `read_range` in
      `terminal/transcript.rs`, and `read_chunks` in `files/read.rs:64-71`
      call `normal_stdout` first, and then match the field.
    - `close` in `terminal/operations.rs:59`, `precommit` and `committed` in
      `files/write.rs:128-152`, and `Attempt::prepare` in
      `trusted_runtime/attempt.rs:96-103` pair the field with `quiet_exit`.
  - So no caller on this branch is wrong today. But the compiler does not
    enforce the pairing.
  - Open branches add callers. As read on 4 December 2026:
    - `run_helper` in `crates/sandbox-instabox/src/backend/image_scrub.rs`
      of branch `calummoore/instabox-image-preparation-q24v` returns a reply
      as `Ok` when `output.exit_code == 0` (`:172`). It checks no timeout, no
      signal, and no memory kill.
    - Both callers of `run_helper`, in `scrub_and_measure`, then require
      `normal_stdout()`: each scrub step at `:105`, and the measure step at
      `:118-121`. `normal_stdout()` gives `None` for a timed-out, signalled,
      or memory-killed reply. So the scrub and the measure reject such a
      reply today, and the test
      `image_scrub_failures_stop_at_the_failed_step_and_hide_output` of that
      branch (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs`)
      checks a timed-out reply with exit code 0. The gap is smaller:
      `run_helper` itself returns such a reply as `Ok`.
    - `PortTokens::call` in
      `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs` of branch
      `calummoore/instabox-port-ingress-86of` reads `output.exit_code` after
      `normal_stdout`.
  - No doc in this repository says which exit code InstaBox sends without a
    confirmed exit.
  - The `Debug` form of `ExecResult` shows only sizes and exit facts.
    `exec_tests.rs` checks that it holds `exit_code`. A private field keeps
    that output, because the `Debug` implementation is in the same module.
- **Problem:** The field `exit_code` of `ExecResult` is `pub(crate)`. So a
  caller can read an exit status without the checks of a confirmed exit.
  Seven files on this branch read the field next to their own check. On the
  image-preparation branch, `run_helper` reads the field with no such check,
  and only its two callers reject a reply without a confirmed exit.
- **Impact if no action:** A new caller can take a reply without a confirmed
  exit as a normal exit. For example, a new caller of `run_helper` on the
  image-preparation branch that does not call `normal_stdout()` accepts a
  timed-out reply with exit code 0.
- **Root question:** How can every InstaBox exec caller read an exit status
  only through one rule for a confirmed exit?
- **Options:**
  - **B.** Keep only the fix of 4 December 2026. Effort: Small.
    - `ExecResult` has one method for a confirmed exit,
      `confirmed_exit_code`. The launcher and `normal_stdout` use it, and the
      output rules stay in `normal_stdout`.
    - Cost: the field stays `pub(crate)`, so each caller, also a new one,
      can still skip the rule.
  - **C.** Represent completed and interrupted commands as separate result
    variants throughout the runtime. Only the completed variant holds an
    exit code. Effort: Medium.
    - Cost: every caller and many tests change.
  - **D.** Use the quiet-exit rule in the launcher too. A nonzero launch
    reply with output then becomes an uncertain launch, which keeps its
    staging. Effort: Small.
    - B, C, and E keep a rule that D drops: a nonzero reply with output
      still proves that no supervisor started. The first reason for that
      rule was that a launcher can write a diagnostic before it forks. The
      redirect to `/dev/null` removes that reason.
    - Cost: D changes only the launcher, so the other callers keep the raw
      field. More launch bundles stay on the disk.
    - The row of a nonzero reply with stderr in
      `terminal_launch_cleans_staging_only_with_proof_that_no_supervisor_started`
      (`crates/sandbox-instabox/tests/instabox_control/terminal_lifecycle_tests.rs:171-219`)
      then expects a kept attempt.
  - **E.** Make `exit_code` private, so that each caller reads a status only
    through `confirmed_exit_code`, `normal_stdout`, or a quiet-status
    accessor. Effort: Medium.
    - Add the accessor, for example a method that returns the exit code of a
      quiet exit.
    - Move each caller of the Background to `confirmed_exit_code` or to the
      accessor. Each caller keeps its results.
    - Move the callers of the open image and port branches when they merge.
      `run_helper` of the image branch then returns `Ok` only for a
      confirmed exit 0. Add a test that calls `run_helper` directly, as
      `image_helpers_send_the_remaining_budget_and_refuse_an_expired_dispatch`
      of that branch does, and expects an error for a timed-out reply with
      exit code 0. The scrub-level case of
      `image_scrub_failures_stop_at_the_failed_step_and_hide_output` already
      passes today, so it cannot show the change.
    - Cost: eight call sites in seven files on this branch, and one call
      site on each open branch.
  - The options keep the letters of their source, so they are not in effort
    order. The letter A named the first approach under **Left out**.
- **Left out:**
  - A method that reports only a confirmed nonzero exit, for the launcher
    alone. B is better on every point, because one method serves the
    launcher and the output checks.
  - A test or a lint that compares the decoder of the launcher with
    `ExecResult`. The fix of 4 December 2026 removed the second decoder.
  - A lint that forbids reads of the field outside `runtime/exec.rs`. E
    gives the same guard through the privacy rules of the compiler, with no
    new tool.
- **Wider fix:** E. The compiler then rejects each status read that skips
  the confirmed-exit rule, also in a new caller.
- **Previous examples:**
  - Before the fix of 4 December 2026, the terminal launcher decoded each
    reply twice, through `ExecResult` and through its own `LaunchFailure`
    type. It kept its own copy of the checks for a timeout, a signal, and a
    memory kill.
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: E2B callers
    repeat the normal-exit check of split process results.
- **Related:**
  - `plans/follow-ups/e2b-split-output-normal-exit-helper.md`: the same
    class in E2B only. Its callers read two exit fields of a split process
    result with no shared rule. Its option C stores one completion value in
    place of `exited` and `exit_code`, as option C here does for InstaBox.
    The adapters have separate types, so the fixes are separate. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    call sites. Under option C here, each exec gets one typed outcome, and a
    confirmed refusal can be one more variant of it. The one mapping of
    option E there then matches that variant. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: the
    same launch cleanup decision. Option D here keeps the staging of a
    nonzero launch reply with output. The reclaim of option C there removes
    such staging later. Neither item waits for the other.
  - `plans/follow-ups/terminal-lock-timeout-reads-as-invalid-record.md`: the
    same `exit_code` matches. Its option A adds an exit case for a
    storage-lock timeout to the raw matches of `read` (`record.rs:56`),
    `read_range` (`transcript.rs:62`), `deliver` (`input.rs:108`), and `close`
    (`operations.rs:59`). E here moves these reads to `confirmed_exit_code`
    or to the quiet-status accessor. Whichever change lands second writes
    the new case in the form of the other. Neither item waits for the other.
- **Recommendation:** E. The compiler then holds the confirmed-exit rule for
  every caller, also for the callers of the open branches.
- **Action:** fix after merge, apply E, because callers on the open InstaBox
  image-preparation and port-ingress branches also read `exit_code`, so E
  fits after those branches merge.
