# InstaBox misreports a refused inherited snapshot size

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 2
  finding 76, with the new problem that its check found.
- **Location:** `crates/sandbox-instabox/src/backend/spec_refusal.rs:23-47`
  (`classify`), `:49-84` (`from_facts`, with the size check at `:54-71`),
  and `:90-101` (`from_status`),
  `crates/sandbox-instabox/tests/instabox_control/spec_refusal_tests.rs:77-85`,
  and `docs/instabox-adapter.md:191-205`.
- **Reason:** The best option changes the rule order of a decision of the
  owner, and only the owner can change it.

- **Terms:**
  - **Size-locked snapshot:** an InstaBox snapshot with `sizeLocked: true`,
    whose new machines get the size of its source machine, its
    `defaultSpec`.
  - **`spec_not_allowed`:** the InstaBox refusal code for a size or an idle
    setting that the plan does not offer.
  - **Plan facts:** the values `allowedSpecs`, `alwaysOnAllowed`, and
    `idleChoicesSeconds` of `GET /v1/me`, and the snapshot that the create
    used.
  - **Status rule:** the fallback that classifies the refusal by its HTTP
    status when the plan facts give no cause.
- **Background:**
  - Decision 10 of 3 December 2026, create refusals with no exact type, says:
    "**10. Create refusals with no exact type: D, with C for
    `template_limit`.** After a definitive `spec_not_allowed`, the adapter
    reads `GET /v1/me` once, and the snapshot when the create used one, and
    classifies with `allowedSpecs`, `alwaysOnAllowed`, and the idle choices.
    It falls back to the status rule of option B when a read fails.
    `template_not_allowed` and `template_job_only` give
    `PlanSize { PlanRequired }`. `template_limit` gets a new typed refusal.
    Rejected: A, all `PlanSize`; B alone; E, keep them ambiguous."
  - Option B, written on 1 December 2026, gives that status rule: "`400
    spec_not_allowed` gives `PlanSize`. `403` gives `TrialAutoStopRequired`
    for a one-shot create of 4 vCPU and 8 GiB that is not from a snapshot,
    else `PlanSize`."
  - `classify` reads the plan and the snapshot, tries the plan facts first,
    and passes the HTTP status only to the status rule
    (`spec_refusal.rs:23-47`). `from_facts` checks the size only when the
    create sent one (`:54-71`): a size other than the `defaultSpec` of a
    size-locked snapshot, or a size outside `allowedSpecs`, gives the
    plan-size refusal with the reason `PlanRequired`. Then it checks the
    lifetime: a one-shot create with `alwaysOnAllowed: false`, or an idle
    timeout outside the range from the first to the last entry of
    `idleChoicesSeconds`, gives `TrialAutoStopRequired` (`:73-83`).
  - A snapshot create sends a size only when the request selects one
    (`docs/instabox-adapter.md:107-110`). `docs/instabox-adapter.md:191-205`
    states the classification and the status rule.
  - The InstaBox OpenAPI document
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that a
    create from a `sizeLocked` snapshot gets the size of its source and "is
    refused with `403 spec_not_allowed` while the plan does not offer that
    size". Its list of codes says that `400 spec_not_allowed` means "the
    request names a machine size the plan does not offer", and that `403`
    means "the machine is larger than the org's plan offers, or an idle time
    (autoSuspendAfterSeconds) the plan does not offer".
  - The case "a snapshot without a sent size keeps the lifetime refusal"
    (`spec_refusal_tests.rs:77-85`) sends no size for a size-locked snapshot
    of 8 vCPUs and 16 GiB, with a plan that offers only 2 vCPUs and 4 GiB
    and `alwaysOnAllowed: false`. It uses the status `400` and expects
    `TrialAutoStopRequired`.
- **Problem:** The classifier checks the size only when the create sent one.
  If a one-shot create inherits a size outside the plan, and the plan also
  refuses always-on use, the adapter returns `TrialAutoStopRequired`. Also,
  `from_facts` does not get the HTTP status, so a `400 spec_not_allowed`,
  which InstaBox sends only for a named size, still gives
  `TrialAutoStopRequired` when a lifetime fact matches.
- **Impact if no action:** A caller can change the lifetime and still fail
  to restore the snapshot. The refusal hides the plan-size limit that the
  caller must also resolve.
- **Root question:** How does a refused create report a size limit when the
  evidence that the adapter already holds shows one, also when the request
  sends no size?
- **Options:**
  - **A.** Check the inherited size in the branch without a sent size,
    before the lifetime. Add a `403` regression case. Cost: a second
    plan-size comparison. Effort: Small.
  - **B.** Resolve the effective size from the request or the size-locked
    snapshot, then use one plan-size comparison. Test an allowed and a
    refused inherited size. Cost: when the snapshot read fails, the
    inherited size stays unknown, so the status rule decides as today.
    Effort: Small.
  - **C.** Ask InstaBox to tell size and lifetime refusals apart with
    separate machine-readable reasons. Cost: a provider change, and a
    fallback for older replies. Effort: Large.
  - **D.** Apply B. Change the case at `spec_refusal_tests.rs:77-85` to the
    status `403` and the result `PlanRequired`, and add a `403` case with an
    inherited size that the plan offers. State in
    `docs/instabox-adapter.md:195-196` that the size is the sent size, or the
    `defaultSpec` of a size-locked snapshot when the create sends none, and
    that the size rules come before the lifetime rules. Cost: the cost of B,
    and a `400` with a lifetime fact still gives `TrialAutoStopRequired`.
    Effort: Small.
  - **E.** Apply D, and use the status as evidence: a `400 spec_not_allowed`
    gives `PlanSize { PlanRequired }` before the lifetime rules, because
    InstaBox sends it only for a named size. A `403` still uses the plan
    facts. Change the cases at `spec_refusal_tests.rs:50-58`, `:68-76`, and
    `:86-94` from `400` to `403`, and add a `400` case with a lifetime fact.
    Cost: it changes the rule order of decision 10, in which the plan facts
    come first and the status rule is only a fallback. Effort: Small.
  - **F.** Let one refusal carry each plan limit that the facts show. Cost:
    a breaking change of `SandboxStartRefusal`, of the mappings of all
    three adapters, and of the consumers. Effort: Large.
- **Left out:**
  - The status rule for every snapshot create: it drops confirmed lifetime
    limits.
  - A snapshot read before the create: the shared contract forbids a
    fallible read before a create.
- **Wider fix:** C. Only a provider reason keeps the result right when
  InstaBox adds another source of size.
- **Previous examples:** Commit `0f4c0a3` of 1 December 2026 fixed a
  related size error: recovery checks the size that the create recorded.
- **Related:**
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: its entries 3 and
    4 hold the doc text of the refusal rules. D adds a sentence next to the
    passage of entry 3, and E also changes the first sentence of entry 4.
  - `plans/follow-ups/instabox-refusals-ignore-reason.md`: the same section
    of `docs/instabox-adapter.md`, "Account Capacity And Refusals". The first
    body edit splits the doc. The changes do not conflict.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: its option
    C also changes `docs/instabox-adapter.md`. The first change that lands
    splits the doc.
- **Recommendation:** E on the merits, because it fixes the inherited size
  and the `400` case with one Small change. Without the user's approval, D,
  because it is the best option that keeps the rule order of decision 10.
  A later branch can apply D after the merge without the user.
  C, the wider fix, needs a change by InstaBox, so no branch of this
  repository can apply it. Ask InstaBox for it when the provider takes
  feedback.
- **Action:** ask the user, because E changes the rule order of the
  create-refusal decision of 3 December 2026 (plan facts first, the status
  rule only as a fallback), and no recorded decision covers that change.
