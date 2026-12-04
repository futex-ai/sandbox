# Boat create confirms settings it never saw

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-parity-lifecycle-and-images-sdai`, pull request #19. It
  holds the problem outside the scope that the finding check of review
  finding 1 found at `crates/sandbox-boat/src/control/sandboxes.rs:53-71`.
  It also holds the missing `monitoring` case that the finding check of
  finding 10 found at `crates/sandbox-boat/src/control/types.rs:83-84`.
- **Location:** `crates/sandbox-boat/src/control/sandboxes.rs:47-57`,
  `crates/sandbox-boat/src/control/types.rs:60-85`,
  `crates/sandbox-boat/src/control/payload.rs:46-63`,
  `crates/sandbox-boat/src/backend/lifecycle.rs:24-39`.
- **Reason:** The presence rules of the one-shot create reply are on
  `origin/main`, and the branch that found the gap did not change them.

- **Terms:**
  - **Create reply:** Boat's HTTP 202 answer to `POST /sandboxes`. It
    embeds a sandbox object.
  - **Follow-up read:** the `GET /sandboxes/{id}` that the adapter sends
    after an `IdleAutoPause` create, the resumable lifetime.
  - **Presence rule:** a rule of the create matcher that accepts a missing
    field as a match.
  - **Delivery-ambiguous:** a create result that cannot prove whether Boat
    made the sandbox. The adapter returns `BackendUnavailable`, and the
    caller must use recovery, never a second create.
- **Background:**
  - Every adapter create sends `noEnv: true`, `monitoring: false`, the
    selected size, and labels, at `docs/boat-adapter.md:60-69`. A one-shot
    create also sends `snapshots: false`.
  - Only an `IdleAutoPause` create reads the sandbox back, at
    `backend/lifecycle.rs:24-29`. A one-shot create returns after the create
    reply alone.
  - The create reply check is at `control/sandboxes.rs:47-56`. It compares
    the envelope `ttlSeconds` with the request at line 51. Then it calls
    `BoatCreateSandbox::matches_sandbox` with `CreateIdentityCheck::CreateReply`.
  - The matcher accepts these missing fields as matches, at
    `control/types.rs:60-85`:
    - In the create reply: a missing `type`, empty `labels`, a missing
      `snapshots`, and a missing embedded `ttlSeconds`.
    - In every check, also the follow-up read and recovery: a missing
      `monitoring`.
    - In one-shot recovery: a missing `snapshots`.
  - `control/payload.rs:46-63` lets the create reply omit `snapshots`. A
    value that is present must be a boolean.
  - The reply check on `origin/main` had the same presence rules for
    `type`, the embedded `ttlSeconds`, `snapshots`, `monitoring`, and
    empty labels.
  - A live check of Boat on 2026-11-28 showed that the real create reply
    has no `snapshots` and no `monitoring` field. The `GET` after it showed
    `snapshots: false` and `monitoring: false`. The check did not record
    whether the reply held `type` or `labels`.
  - Boat's OpenAPI file, read on 2026-11-28, requires only `id`, `name`,
    `state`, `desktopAvailable`, and `snapshotAvailable` in a sandbox
    object. Its 202 example has no `type`, `labels`, `snapshots`,
    `monitoring`, or embedded `ttlSeconds`. The create reference is
    <https://docs.boat.dev/api/reference/sandboxes/create-sandbox.md>.
  - The same file says that `monitoring: false` turns monitoring off. The
    account setting "monitoring off" refuses `monitoring: true` with 409
    `monitoring_off_for_account`. No account setting turns monitoring on.
  - `docs/boat-adapter.md:130-131` says: "Monitoring off prevents retained
    command/output history, process inventory, and resource samples."
    `docs/sandbox-contract.md:61` says: "An accepted resource request must
    not silently receive less capacity."
  - `docs/boat-runtime.md:212-216` already states one rule for image
    sources. A missing or null `holdsCreatorLogins` refuses the source,
    "because missing safety evidence never passes a check".
  - After an uncertain create, the contract allows only recover-only
    inventory reads, at `docs/sandbox-contract.md:189-190`.
  - `docs/boat-adapter.md` has 250 lines, the target of the `documentation`
    skill of `futex-ai/skills`. A change that makes a doc longer than the
    target splits it into linked pages in the same change.
- **Problem:** Each one-shot create confirms `snapshots: false` and
  `monitoring: false` without evidence, because Boat's real reply omits both
  fields. It also confirms the size and the labels when the reply omits
  them. The follow-up read and recovery confirm `monitoring: false` when the
  record omits it.
- **Impact if no action:** Boat can apply other settings than the request.
  The adapter then reports success for a sandbox that keeps command and
  output history, or that runs a smaller size, and nothing tells the caller.
- **Root question:** What evidence must a Boat create have before it reports
  the settings that it promised?
- **Options:**
  - **A.** Read back every create, not only an `IdleAutoPause` create, and
    apply the follow-up check to the read. Effort: Small.
    - A failed read, or a missing or conflicting setting, is
      delivery-ambiguous, so the caller recovers.
    - The follow-up check must then stop accepting a missing `monitoring`,
      at `control/types.rs:82-84`.
    - Cost: one more `GET` for each one-shot create, and a new failure after
      dispatch on a path that is on `origin/main`. So it needs the user.
  - **B.** Adopt one adapter-wide rule: a missing or null Boat field never
    confirms a safety setting, unless Boat documents what a missing value
    means. Effort: Medium.
    - Record the rule in `docs/boat-adapter.md`, and split that doc,
      because it is at the length target. The rule extends the rule that
      `docs/boat-runtime.md:212-216` states for image sources.
    - Apply it in the create reply, the follow-up read, and recovery. A
      one-shot create then needs the read-back of A, because the reply
      omits `monitoring` and `snapshots`.
    - In recovery, read the exact candidate with `GET` before the rule
      fails a missing field, because inventory rows can omit fields.
    - Keep live state, such as the idle TTL, out of the rule.
    - Cost: a new requirement and new failures, so it needs the user.
  - **C.** Keep the code. Record in `docs/boat-adapter.md` that a one-shot
    create relies on Boat's documented create semantics for each setting
    that the reply omits. List the fields that each response must show.
    Cost: a new stated trust rule, and a split of that doc. The gap stays if
    Boat changes its semantics. It needs the user, because it adds a
    requirement. Effort: Medium.
- **Left out:**
  - Require `type`, `labels`, `snapshots`, and `monitoring` in the create
    reply. Boat's real reply omits `snapshots` and `monitoring`, so every
    create would fail.
  - A delete after a conflict. It adds behaviour at the boundary that no
    requirement covers. The contract allows only inventory reads after an
    uncertain create, so the sandbox stays for recovery.
  - Change nothing, with no doc. The adapter keeps claiming settings that no
    response showed, and no doc says why.
- **Wider fix:** B. One rule covers every safety check that reads an
  optional Boat field, so a later check needs no new decision.
- **Previous examples:** The design call of 2026-11-28 for image sources
  refuses a missing or null `holdsCreatorLogins`, at
  `docs/boat-runtime.md:212-216`. Commit `58a6a3a` of 2026-11-28 added the
  shared matcher and kept the presence rules of the create reply. The
  InstaBox adapter had the same cause for its one-shot settings. It now
  reports a one-shot machine as `Failed` unless InstaBox reports a
  `deleteAt` within the maximum lifetime plus 60 seconds, a null
  `autoSuspendAfterSeconds`, and `maxRunMinutes: -1`
  (`crates/sandbox-instabox/src/backend/mapping.rs:100-119`). Its create
  keeps the `Creating` result and sends no extra read.
- **Related:**
  - `plans/follow-ups/boat-create-identity-uses-current-config.md`: the same
    matcher. Its option B keeps the presence rules that the answer to this
    item sets.
  - `plans/follow-ups/boat-control-create-lifetime-from-labels.md`: the same
    create path in `control/sandboxes.rs`. The options do not conflict.
  - `plans/follow-ups/boat-unknown-404-reports-missing-sandbox.md`: the same
    file, `backend/lifecycle.rs`. Option A here adds a read to the create
    there, and option B of that item changes the `control_result` calls of
    that file. Under that option B, the new read must state what its 404
    proves. The changes do not conflict.
  - `plans/follow-ups/boat-open-label-hides-inherited-network-policy.md`:
    the same class. The adapter labels a create `open`, but no Boat
    response shows the policy. Under option B here, the network mode is one
    more safety setting that needs evidence, as option C there reads it.
    Answer the two items together.
  - `plans/follow-ups/adapter-docs-omit-size-selection-rules.md`: the same
    Boat create list in `docs/boat-adapter.md:60-69`. That item adds the
    resource-amount rule next to "The selected provider size.". The changes
    do not conflict, and the first one that makes the doc longer than its
    250-line target splits it.
  - `plans/follow-ups/doc-bodies-lag-the-adapter-code.md`: it replaces
    the snapshot paragraph of `docs/boat-adapter.md` at lines 221-226 and
    makes the doc longer than its 250-line target. The first change that
    lands splits it. The edits do not conflict.
- **Recommendation:** B. Every setting that the adapter promises then has a
  response that shows it, as the rule for image sources already requires.
- **Action:** ask the user, because each option adds a new failure after
  dispatch or a new requirement, and only the user adds those.
