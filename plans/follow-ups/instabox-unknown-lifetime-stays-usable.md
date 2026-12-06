# InstaBox machine with unknown lifetime stays usable

- **Severity:** High. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 2
  finding 75: the wider fix C that the final call split off.
- **Location:** `crates/sandbox-instabox/src/backend/mapping.rs:100-112`
  (`has_lifetime_evidence`, with the unknown lifetime at `:108-110`),
  `crates/sandbox-instabox/src/backend/identity.rs:121-149`
  (`MachineLifetime` and `lifetime`), and the test at
  `crates/sandbox-instabox/tests/instabox_control/resumable_tests.rs:172-193`.
- **Reason:** Cal chose option C on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Lifetime labels:** the machine labels `sandbox.lifetime`, `one_shot`
    or `idle_auto_pause`, and `sandbox.ttl`, the one-shot maximum in seconds,
    which the adapter writes at create.
  - **Lifetime evidence:** the provider settings that a one-shot machine
    must report: `autoSuspendAfterSeconds: null`, `maxRunMinutes: -1`, and a
    `deleteAt` within its maximum lifetime.
  - **Unknown lifetime:** labels that give no complete lifetime and do not
    declare one-shot, for example no `sandbox.lifetime` label.
- **Background:**
  - The adapter parses the lifetime labels into three cases
    (`identity.rs:121-149`): a complete lifetime, an incomplete one-shot
    declaration (`sandbox.lifetime` is `one_shot`, and `sandbox.ttl` is
    missing or invalid), and an unknown lifetime. An unknown lifetime has no
    `sandbox.lifetime` label, an unknown value, or a contradictory pair such
    as `idle_auto_pause` with a `sandbox.ttl` label.
  - The evidence check accepts `IdleAutoPause`, accepts a complete one-shot
    lifetime only with its evidence, refuses an incomplete one-shot
    declaration, and accepts an unknown lifetime (`mapping.rs:100-112`). A
    machine that fails the check is `Failed` in every state
    (`mapping.rs:67-68`).
  - So a running and ready machine with an unknown lifetime is `Ready` in
    inspection and managed inventory, and resume returns it as `Ready`,
    because resume only reads a machine that is not `IdleAutoPause`. A
    suspended one gives `Failed`, because only an `IdleAutoPause` machine,
    or a one-shot machine with wake evidence, can be `Paused`
    (`mapping.rs:80-84`). The test
    `one_shot_and_unknown_lifetimes_only_verify_a_ready_machine` pins this
    with the label value `unrecognized` (`resumable_tests.rs:172-193`).
    Managed inventory reports its lifetime as unknown
    (`crates/sandbox-instabox/src/backend/lifecycle.rs:268-271`).
  - Recovery compares the parsed lifetime with the request, so a candidate
    without a complete lifetime fails closed (`lifecycle.rs:239`).
  - On 3 December 2026 this branch made an incomplete one-shot declaration
    `Failed` on every read path. The test
    `incomplete_one_shot_labels_fail_inspection_inventory_and_resume`
    (`crates/sandbox-instabox/tests/instabox_control/one_shot_lifetime_tests.rs:70`)
    pins it.
  - The adapter has written the `sandbox.lifetime` label on each create
    since commit `95f3f6d` of 1 December 2026, which added create. So a
    machine that the adapter created gets an unknown lifetime only from an
    outside edit of its labels. Inspection and resume also read any machine
    ID that a caller passes (`crates/sandbox-instabox/src/backend/lifecycle.rs:108-113`,
    `crates/sandbox-instabox/src/backend/resumable.rs:77-84`), and a machine
    that the adapter did not create has an unknown lifetime too.
  - Boat reads a sandbox whose labels give no lifetime by its state alone,
    the rule that InstaBox has today
    (`crates/sandbox-boat/src/backend/identity.rs:80-91`,
    `crates/sandbox-boat/src/backend/mapping.rs:75-85`).
  - The InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that
    `PATCH /v1/machines/{id}` applies `metadata` "in any state, also while an
    operation runs", that it does not change `revision`, and that `metadata`
    "Replaces the metadata (same limits as `Metadata`); {} clears it". So one
    edit can remove both lifetime labels.
  - Decision 13 of 3 December 2026 (one-shot deadline evidence) chose option
    G: "A one-shot machine is `Ready` only with a `deleteAt` no later than
    `createdAt` plus the maximum lifetime, `autoSuspendAfterSeconds: null`,
    and `maxRunMinutes: -1`, else `Failed` with its ID."
    `docs/instabox-adapter.md:131-136` states that rule, with 60 more
    seconds for the deadline. `docs/sandbox-contract.md:129-131` says that
    managed inventory keeps a missing, unknown, or malformed lifetime
    unknown. No doc and no decision gives the state of a machine with an
    unknown lifetime.
- **Problem:** A machine whose labels give no complete lifetime and do not
  declare one-shot still reads as `Ready` while it runs. A one-shot machine
  whose labels someone replaced, for example with `{}`, is then used with no
  verified end time.
- **Impact if no action:** Inspection, managed inventory, and resume can
  report an edited one-shot machine as usable. The caller misses the
  `Failed` state that signals cleanup.
- **Root question:** Which state does each read path report for a machine
  whose labels give no complete lifetime?
- **Options:**
  - **A.** Keep today's rule: an unknown lifetime needs no evidence, so a
    running and ready machine is `Ready`, and resume of such a machine that
    is not ready gives a state conflict. Cost: an edited one-shot machine
    stays usable with no verified end time. Effort: Small.
  - **C.** Fail closed for every lifetime that the labels do not give. The
    evidence check accepts `IdleAutoPause`, accepts a one-shot lifetime only
    with its evidence, and refuses an unknown lifetime. Inspection, managed
    inventory, and the read-only resume then report `Failed`. The inventory
    lifetime stays unknown, and recovery does not change. Add tests with a
    running and ready machine: no lifetime label, and `idle_auto_pause` with
    `sandbox.ttl`. Change the `unrecognized` row of
    `resumable_tests.rs:172-193`. Add the rule to the section "Lifetimes" of
    `docs/instabox-adapter.md` and to the crate README. Cost: an
    `IdleAutoPause` machine whose labels someone replaced becomes `Failed`
    while it runs, and so does a machine that the adapter did not create,
    when a caller inspects or resumes it by its ID. Effort: Small.
- **Left out:**
  - Option B of the review, the parsed lifetime that fails an incomplete
    one-shot declaration, is in force since this branch, so it is no longer
    a choice. Its option A, a second check of the one-shot label, is worse
    on every point.
  - The evidence without the time bound: the deadline check needs the
    maximum lifetime, which only `sandbox.ttl` gives.
  - A fallback bound of 86,400 seconds: it accepts a machine whose real
    maximum was lower.
  - One combined lifetime label: an outside edit can remove it too.
  - One parse type for E2B, Boat, and InstaBox: E2B keeps a resource
    without lifetime metadata resumable, as the first entry under
    **Related** says, and Boat reads such a sandbox by its state alone.
  - `BackendUnavailable` instead of `Failed`: decision 13 makes a machine
    without its evidence `Failed`, so that the caller can destroy it.
- **Wider fix:** C. One rule covers every form of edited labels, while the
  rule in force depends on the `one_shot` label surviving the edit.
- **Previous examples:** `plans/follow-ups/control-client-extends-one-shot-deadline.md`
  records the same cause in E2B. `plans/follow-ups/boat-create-confirms-unseen-settings.md`
  records a Boat create that accepts a reply without the settings that
  confirm the request.
- **Related:**
  - `plans/follow-ups/control-client-extends-one-shot-deadline.md`: the same
    cause in E2B, where the direct client decides that a sandbox is one-shot
    only from caller metadata. One shared rule does not fit, because
    `docs/e2b-adapter.md:105-106` keeps an older E2B sandbox without lifetime
    metadata resumable: "An idle-auto-pause or legacy resource keeps the
    existing POST behavior."
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: the same
    `resume` function in `crates/sandbox-instabox/src/backend/resumable.rs`.
    Its fix keeps the `Failed` result of a machine without a usable
    lifetime. The changes do not conflict.
  - `plans/follow-ups/boat-control-create-lifetime-from-labels.md`: the same
    class in Boat, a lifetime that the adapter reads from labels. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-pause-retries-after-concurrent-stop.md`: the
    same `resume` function. Its option C runs the first-read decision, and
    so `InstaboxSandboxBackend::machine_state`, again after a conflict, and
    C here changes the evidence rule that `machine_state` applies
    (`has_lifetime_evidence`). The changes do not conflict.
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: the
    same lifetime check, which `wake::read` runs before its log read, and the
    same test, `one_shot_and_unknown_lifetimes_only_verify_a_ready_machine`.
    Its options B and E keep that check before any evidence result, so C
    here still gives `Failed` with no log read. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`: a
    weaker link. That item states the result of each port-ingress failure.
    Today port ingress gives retryable `BackendUnavailable` for a ready
    machine with an unknown lifetime, and C here changes that result to
    `SandboxStateConflict { Failed }`. Neither item waits for the other.
  - `plans/follow-ups/browser-session-image-sources-pass-preparation.md`: a
    weaker link, the same file, `crates/sandbox-instabox/src/backend/identity.rs`,
    and the same question for another label: a missing label fails closed or
    passes. Its option B refuses a source with a missing or unknown consumer
    class, as C here fails closed for a missing lifetime. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: the same
    function, `has_lifetime_evidence` in `mapping.rs`. That item caps calls on
    a machine with a known one-shot deadline, and this item decides the state
    of a machine with no complete lifetime. Neither item waits for the other.
- **Recommendation:** C. One rule closes every form of edited labels with a
  Small change and no new type.
- **Decision:** Cal decided on 5 December 2026 to apply option C, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply C, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
