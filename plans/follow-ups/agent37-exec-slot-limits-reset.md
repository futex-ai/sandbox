# Agent37 exec slot limits reset between calls

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The review of the ingress and
  screen lane, `calummoore/agent37-adapter-ingress-and-screens-nel9`, listed
  it outside its scope.
- **Location:** `crates/sandbox-agent37/src/transport/exec_limits.rs:14-41`,
  `crates/sandbox-agent37/src/transport/exec.rs:37-79`,
  `crates/sandbox-agent37/src/process/reader.rs:85-118`,
  `crates/sandbox-agent37/src/backend/files.rs:97-98`,
  `docs/agent37-adapter.md:473-474`.
- **Reason:** The bound fails only when a process run ends without proof
  that its supervisor stopped and no other call of that instance is open.

- **Terms:**
  - **Supervisor slot:** one permit of the per-instance semaphore that bounds
    detached process supervisors and file transfers.
  - **`ExecTarget`:** the checked exec route of one instance for one call. It
    holds an `Arc` of the limits of that instance.
- **Background:**
  - `docs/agent37-adapter.md:473-474` says: "One backend value runs at most 12
    exec requests and 8 detached supervisors at once on one instance, fewer
    than Agent37's 48 commands." Agent37 refuses a command past 48 with
    `503 try_again`.
  - `ExecLimits` keeps a `Weak` reference to the limits of each instance
    (`exec_limits.rs:18`). `for_instance` makes new semaphores of 12 calls and
    8 supervisors when no strong reference is left (`:14-15`, `:26-41`).
  - Each `ExecTarget` holds the strong reference (`exec.rs:37-43`).
    `reserve_supervisor` takes an owned permit of the supervisor semaphore,
    which holds only the semaphore, not the limits (`:70-79`).
  - A process run that ends without proof that its supervisor stopped hands
    cleanup to the supervisor. It keeps its permit in a spawned task until the
    run deadline plus 3 seconds
    (`crates/sandbox-agent37/src/process/reader.rs:106-118`, `:22`). The run
    then drops its attempt and its `ExecTarget`.
  - Since commit `8afca9a` of 2 December 2026, a completed resize also
    cleans its staging in a spawned task (`reader.rs:85-90`). That task
    holds the attempt, and so its `ExecTarget`, until the cleanup exec ends.
    So that path keeps the limits alive and does not cause the reset.
  - The next call of that instance then gets new semaphores, while the old
    supervisor can still run. File transfers also take a supervisor slot
    (`crates/sandbox-agent37/src/backend/files.rs:97-98`).
  - Terminal supervisors take no slot at all, because a terminal can run
    without end. `docs/agent37-adapter.md`, section "Image Preparation,
    Terminals, And Screens", states that rule.
- **Problem:** When no call of an instance is open, its limits drop, and the
  next call starts with 8 free supervisor slots. Supervisors from earlier
  runs can still run, so more than 8 can run at once.
- **Impact if no action:** The documented bound does not hold, and more
  commands can reach Agent37's limit of 48. Agent37 then refuses commands
  with `503 try_again`, which the adapter retries within the call budget.
- **Root question:** How do the per-instance limits live as long as any
  permit of that instance?
- **Options:**
  - **A.** Return a permit guard from `reserve_supervisor` that holds both
    the permit and an `Arc` of the limits. The limits then live while any
    permit lives. Effort: Small.
  - **B.** Keep strong references in `ExecLimits`, and remove the entry of an
    instance when the adapter deletes it. Effort: Small. Entries of instances
    that another client deletes stay until the backend drops.
- **Left out:** A larger margin below 48: it fails the goal, because the
  number of earlier supervisors has no bound.
- **Wider fix:** A. The permit type then cannot outlive its limits.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/agent37-live-suite-first-run.md`: a live run must
    show whether running background commands count toward the 48
    commands. If they do, this bound matters more.
  - `plans/follow-ups/agent37-process-results-wait-for-cleanup.md`: its
    option B moves every staging cleanup into a worker that keeps the
    supervisor permit. That worker must also keep the attempt, so that
    the limits of the instance do not reset while cleanup runs.
    Neither item waits for the other.
- **Recommendation:** A. It keeps the bound with one type change and needs no
  cleanup rule.
- **Action:** fix after merge, apply A, because the case needs an unconfirmed
  run and an idle instance, and the overrun only causes retries.
