# InstaBox failed resume operations lose retry timing

- **Severity:** Low. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, the finding check of review
  finding 19.
- **Location:** `crates/sandbox-instabox/src/control/transition.rs:109-121`
  (`completed`) and `:123-135` (`resume_refusal`),
  `crates/sandbox-instabox/src/control/refusal.rs:17-53` (`start_refusal`)
  and `:55-79` (`retry_timing`), and
  `crates/sandbox-instabox/src/control/operation.rs:26-27` (the operation
  error).
- **Reason:** No requirement states the result of an accepted resume whose
  operation fails with a provider error other than `restore_failed`, so the
  new result is a spec gap that the user reviews.

- **Terms:**
  - **Operation:** the InstaBox record of an accepted mutation. A resume
    reply `202` returns one, and the adapter polls it until it ends.
  - **Temporary start refusal:** the shared result that confirms that a
    start did not run, with any supplied retry timing
    (`docs/sandbox-contract.md:74-77`).
- **Background:** A resume that gets `202` waits for its operation
  (`control/transition.rs:81-87`). When the operation ends, `completed`
  returns success for `succeeded`, `RestoreFailed` for an error with the
  code `restore_failed`, and `Unavailable` for every other end
  (`:109-121`). The backend maps `Unavailable` to retryable
  `BackendUnavailable` with no timing. A refusal in the immediate resume
  reply goes through `resume_refusal`, which keeps the retry timing of
  `machine_cooldown` and of the shared create refusals (`:123-135`). Both
  `resume_refusal` and `start_refusal` match on the HTTP status and the
  code, and an operation error has a code but no HTTP status. The InstaBox
  OpenAPI document of 1 December 2026
  (`https://instabox.sh/docs/api-reference/openapi.yaml`) gives each error
  code one HTTP status, for example `503` for `no_capacity`. It gives the
  `error` of an operation the same `Error` schema as a reply error. It says
  that a retryable `no_capacity` sends `retryAfterSeconds` (60) "as a 503 or
  on a failed operation's `error`", and that a failed operation's `error` has
  only this timing field.
- **Problem:** A resume operation that fails with `no_capacity` or another
  refusal code gives `BackendUnavailable` and drops the retry timing. The
  same code in the immediate reply gives a typed temporary refusal with the
  timing.
- **Impact if no action:** A caller retries a resume without the delay that
  InstaBox gave, or cannot tell a capacity shortage from an outage.
- **Root question:** What does a resume give the caller when InstaBox
  accepts it and the operation then fails with a refusal code that carries
  retry timing?
- **Options:**
  - **A.** Classify the error of a failed resume operation with the same
    refusal mapping as an immediate resume refusal. Give each code the HTTP
    status that the OpenAPI document fixes for it, for example `503` for
    `no_capacity`, and keep `restore_failed` first. Add a fake-server case
    for a failed operation with `no_capacity` and `retryAfterSeconds`. Cost:
    a live run against InstaBox must confirm that such an operation did not
    start the machine. Effort: Small.
  - **B.** Keep `BackendUnavailable`, and state in the Pause And Resume
    section of `docs/instabox-adapter.md` that a failed resume operation
    gives retryable unavailability without timing. Cost: the caller still
    gets no timing and no cause. Effort: Small.
  - **C.** Wait for the supplied `retryAfterSeconds`, then send one more
    resume inside the 180-second resume budget. Cost: a second mutation
    that the caller did not ask for, and a wait past the budget still fails
    without timing. Effort: Small.
- **Left out:** A machine read after the failure cannot give the retry
  timing, because the machine reports none.
- **Wider fix:** A, because one refusal mapping then serves the immediate
  reply and the operation error.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/instabox-restore-failure-result.md` decides the result
    of the `restore_failed` end of the same function.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`
    changes the dispatch loop of the same file.
  - `plans/follow-ups/instabox-refusals-ignore-reason.md` changes
    `resume_refusal` and `start_refusal`, so its mapping applies to the
    operation errors of A too.
  - `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md` changes
    `start_refusal` (`refusal.rs:34-36`).
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md` lists
    the causes of `BackendUnavailable`; B adds one.
  - `docs/instabox-adapter.md` has 310 lines, past the 250-line target of
    the `documentation` skill, so the first change that edits its body
    splits it into linked pages. B changes that doc, and its effort grade
    leaves the split out. These items also change that doc:
    `plans/follow-ups/instabox-size-selection-unspecified.md`,
    `plans/follow-ups/instabox-restore-failure-result.md`,
    `plans/follow-ups/instabox-refusals-ignore-reason.md`,
    `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
    `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`,
    `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`,
    and `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** A. It gives the caller the same result and timing for
  the same refusal, whether InstaBox refuses at once or after acceptance.
- **Action:** ask the user, because the result of a failed resume operation
  is new behaviour at the boundary that no requirement states.
