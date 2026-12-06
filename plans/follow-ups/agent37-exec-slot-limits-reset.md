# Agent37 supervisor slots free before supervisors end

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The review of the ingress and
  screen lane, `calummoore/agent37-adapter-ingress-and-screens-nel9`, listed
  the reset of the instance limits outside its scope. On 2026-12-03, review
  round 2 of the same branch added the slot that a run frees before its
  release (a new problem of the check of findings 402 and 403) and option C
  of the check of finding 405.
- **Location:** `crates/sandbox-agent37/src/process/reader.rs:77-125`,
  `crates/sandbox-agent37/src/runtime/session.rs:63-98`,
  `crates/sandbox-agent37/src/runtime/attempt.rs:208-259`,
  `crates/sandbox-agent37/src/transport/exec_limits.rs:14-41`,
  `crates/sandbox-agent37/src/transport/exec_target.rs:118-127`,
  `crates/sandbox-agent37/src/runtime/file.rs:35-39`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/common.py:114-118`,
  `crates/sandbox-agent37/src/trusted_runtime/helpers/process.py:1-10`,
  `docs/agent37-adapter.md:521-529`.
- **Reason:** The bound fails only after a run that ends before its release
  while its supervisor waits, and the overrun only causes retries below
  Agent37's limit of 48 commands.

- **Terms:**
  - **Supervisor slot:** one permit of the per-instance semaphore that bounds
    detached process supervisors and file transfers to 8.
  - **Release:** the exec that lets a waiting process supervisor start the
    workload. Until the release, the supervisor waits for the `release`
    marker of its attempt.
  - **Instance limits:** the two semaphores of one instance, 12 exec calls
    and 8 supervisor slots (`InstanceLimits`, `exec_limits.rs:20-23`).
  - **`ExecTarget`:** the checked exec route of one instance for one call. It
    holds an `Arc` of the instance limits.
- **Background:**
  - `docs/agent37-adapter.md`, section "Processes And Files", says: "One
    backend value runs at most 12 exec requests and 8 detached supervisors
    at once on one instance, fewer than Agent37's 48 commands." The Agent37
    exec docs say: "One instance runs up to 48 commands at a time; past that
    you get `503 try_again`, which is safe to retry with backoff because the
    refused command never started." The same section says
    that a run whose end the adapter cannot confirm, or whose cleanup the
    wake rule blocks, keeps its place until 3 seconds after the process
    deadline.
  - `ExecLimits` keeps a `Weak` reference to the limits of each instance
    (`exec_limits.rs:18`). `for_instance` makes new limits when no strong
    reference is left (`:26-41`). `reserve_supervisor` returns an owned
    permit that holds only the supervisor semaphore, not the limits
    (`exec_target.rs:118-127`).
  - A process supervisor waits for its release until its process deadline.
    It stops early only on a `cancel` marker (`common.py:114-118`,
    `process.py:1-10`). The process deadline is at most 300 seconds for a
    collected run and at most 3,600 seconds for a stream.
  - `Reader::run` ends each run (`reader.rs:77-125`):
    - A run whose release was not sent runs the abandon helper through
      `Attempt::try_abandon` (`attempt.rs:217-235`). That helper removes the
      staging but writes no `cancel` marker. When the abandon exec succeeds,
      or fails without a wake refusal, the reader drops the slot at once. A
      supervisor that started still waits for its release until its process
      deadline, and it holds no slot.
    - A run whose workload may have started and whose end the adapter
      cannot confirm leaves cleanup to the supervisor. So does a run whose
      cleanup a wake refusal blocks after its launch may have been sent
      (`session.rs:95-98`). Both keep the slot in a spawned task until the
      process deadline plus 3 seconds (`reader.rs:97-115`, `DROP_GRACE` at
      `:22`). Since commit `a52a943` of 3 December 2026, that task also
      holds the session, and so the `ExecTarget` and the instance limits
      (`reader.rs:107-112`). Before that commit, the task held only the
      permit. The limits of an idle instance could then drop, and the next
      call got 8 new slots while the old supervisor ran.
    - A completed resize cleans its staging in a spawned task that holds the
      attempt, the session, and the slot until the cleanup exec ends
      (`reader.rs:116-118`).
  - A file transfer takes a slot too. `FileCommands` holds the file attempt
    and its slot in one value (`file.rs:35-39`), so the slot and the limits
    live as long as the attempt.
  - `Attempt::drop` spawns a cleanup exec that holds no slot
    (`attempt.rs:237-259`).
  - Terminal supervisors take no slot, because a terminal can run without
    end. `docs/agent37-adapter.md`, section "Image Preparation, Terminals,
    And Screens", states that rule.
  - Two tests cover the slot today.
    `screens_resize_holds_supervisor_slots_until_cleanup_budget_expires`
    (`crates/sandbox-agent37/tests/agent37_control/screen_resize_tests.rs:123`)
    holds eight resize cleanups and checks that a ninth supervisor starts
    only after the 2-second cleanup budget.
    `process_cleanup_blocked_by_wake_refusal_keeps_supervisor_slot`
    (`crates/sandbox-agent37/tests/agent37_control/process_wake_tests.rs:40`)
    checks the hold until the process deadline plus 3 seconds. No test
    covers a run that ends before its release while its supervisor waits.
- **Problem:** A run that ends before its release frees its supervisor slot
  when its abandon exec ends: `reader.rs:85` marks the run settled, and the
  slot drops at the end of the cleanup block (`reader.rs:97-120`). A
  supervisor that started can still wait in `wait_marker('release', until)`
  (`process.py:8`) until its process deadline. So more than 8 supervisors
  can run on one instance.
- **Impact if no action:** The documented bound does not hold, and more
  commands can reach Agent37's limit of 48. Agent37 then refuses commands
  with `503 try_again`, which the adapter retries within the call budget.
- **Root question:** How does each detached supervisor keep its slot until
  it ends?
- **Options:**
  - **A.** After a run that ends before its release, keep the slot until the
    process deadline plus 3 seconds when its launch may have been sent, as
    the delegated hold does. Add this case to the cases that keep a place
    among the 8 supervisors in `docs/agent37-adapter.md:523-529`. Effort:
    Small. A failed run then holds a slot for up to its deadline, so later
    runs can wait for a slot.
  - **B.** Make the cleanup of a run that ends before its release also
    publish the `cancel` marker of the attempt, through an Agent37 wrapper
    of the abandon step, so that the waiting supervisor exits. Free the slot
    only after that cleanup confirms, and otherwise keep it as in A. Effort:
    Medium. It changes a trusted root step and needs real-account tests. The
    copied helpers under `crates/sandbox-agent37/src/trusted_runtime/` stay
    unedited.
  - **C.** Pair the process attempt with its slot in one owned value, as
    `FileCommands` does. The completed-resize cleanup, the delegated hold,
    the drop cleanup, and the end of a run before its release then free the
    slot only when they end, and the rule of A applies to the last case. The
    pair holds the `ExecTarget`, so the instance limits stay alive by
    construction. Keep both slot tests, and add the case of A to the doc.
    Effort: Medium.
  - **D.** Return a permit guard from `reserve_supervisor` that holds both
    the permit and an `Arc` of the limits. Effort: Small. The limits then
    live while any permit lives, but a supervisor whose slot the reader
    already freed still runs without one.
- **Left out:**
  - A larger margin below 48: it fails the goal, because the number of
    waiting supervisors has no bound.
  - Strong references in `ExecLimits`, removed when the adapter deletes the
    instance: the delegated hold keeps the limits alive since commit
    `a52a943`, and a freed slot stays free under this option.
- **Wider fix:** C. The slot then lives as long as the attempt on every
  path, also on a path that a later change adds.
- **Previous examples:** Review round 1 of 2 December 2026 moved the
  cleanup of a completed resize into a task that keeps the slot (commit
  `8afca9a`). Review round 2 of 3 December 2026 added the hold of a blocked
  cleanup (commit `a52a943`) and the resize slot test (commit `244d4bb`).
- **Related:**
  - `plans/follow-ups/agent37-live-suite-first-run.md`: a live run must
    show whether running background commands count toward the 48
    commands. If they do, this bound matters more. Neither item waits for
    the other.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: its
    option B moves every staging cleanup into a worker that keeps the slot.
    Build that worker on the pair of C here. Neither item waits for the
    other.
  - `plans/follow-ups/boat-unrun-attempt-staging-stays.md`: the same code,
    the attempt cleanup (`attempt.rs:208-259`) and the delegated hold
    (`reader.rs:97-115`). Its Agent37 facts name the staging that these
    paths leave. Neither item waits for the other.
  - `plans/follow-ups/agent37-exec-delivery-evidence-opt-in.md`: the launch
    record (`session.rs:91-98`) decides here whether a supervisor may have
    started, and option B there returns that evidence with every exec
    result. Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: options A and C edit
    the doc that it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`: a weaker link,
    the same `ExecTarget` and send loop. Its option A adds a read before a
    resend. The changes do not conflict. Neither item waits for the other.
- **Recommendation:** C, with the rule of A for a run that ends before its
  release. One owned value then keeps the slot and the limits for as long
  as a supervisor can run.
- **Action:** fix after merge, apply C, because the case needs a run that
  ends before its release, and the overrun only causes retries below
  Agent37's limit.
