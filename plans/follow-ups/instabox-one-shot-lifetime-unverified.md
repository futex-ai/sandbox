# InstaBox one-shot lifetime settings are not verified

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 2.
- **Location:** `crates/sandbox-instabox/src/backend/mapping.rs:57-77`
  (`sandbox_state`), `crates/sandbox-instabox/src/control/machine.rs:11-34`
  (`Machine`), `crates/sandbox-instabox/src/backend/lifecycle.rs:161-206`
  (`matches_create_request`, which checks the lifetime only through labels:
  `sandbox.ttl` at line 198, and `sandbox.lifetime` in the label loop at
  lines 199-201), and `docs/instabox-adapter.md:91-105` (Lifetimes).
- **Reason:** Both recommended changes add stricter validation of provider
  data, which the user decides.

- **Terms:**
  - **One-shot:** the sandbox lifetime that runs until explicit destruction
    or its original provider deadline, and never pauses.
  - **`deleteAt`:** the time that InstaBox reports for the scheduled
    deletion of a machine. It is absent when no deletion is scheduled.
  - **Recovery:** `recover_sandbox_create`, the read-only call that finds the
    machine of a create whose reply was lost.
- **Background:** A one-shot create sends `deleteAfterSeconds` equal to the
  maximum lifetime, `autoSuspendAfterSeconds: 0`, and `maxRunMinutes: -1`.
  The InstaBox OpenAPI document of 1 December 2026
  (`https://instabox.sh/docs/api-reference/openapi.yaml`) documents
  `deleteAfterSeconds`, but it says that a server without the field ignores
  it, and that a server that offers no idle choice applies
  `fixedAutoSuspendSeconds` whatever a request says. A machine reports
  `deleteAt`, `createdAt`, `autoSuspendAfterSeconds` (`null` when idle
  suspend is off), and `maxRunMinutes`, and the adapter decodes none of
  them. No `PATCH /v1/machines/{id}` field can add a deadline later.
  Recovery builds the expected identity from the original request and
  compares the name, the labels, `vault`, the network policy, the reported
  snapshot source, and the reported size with each candidate machine.
- **Problem:** Inspection maps a machine with `state: running` and
  `runtime.ready` to `Ready` (`mapping.rs:60`), and recovery checks the
  lifetime only through its labels (`lifecycle.rs:198-201`). A one-shot machine
  on a server that ignored the deadline or the idle setting therefore
  reports `Ready`, and the fake server of the tests never sets `deleteAt`.
- **Impact if no action:** A machine can outlive its maximum lifetime and
  keep running or charging after the caller exits, or pause for idleness.
- **Root question:** What provider evidence must a machine show before the
  adapter reports it as a usable one-shot sandbox?
- **Options:**
  - **A.** Check `deleteAt` before recovery or inspection reports a one-shot
    machine as ready, and keep the accepted ID for cleanup. Cost: it leaves
    the idle and run-time settings unchecked. Effort: Small.
  - **B.** One lifetime check for create, recovery, and readiness, with a
    read after acceptance to establish the settings. Cost: an extra read
    after each create, and no rule yet for the result of a machine that
    fails the check. Effort: Medium.
  - **C.** Allow one-shot creates only on deployments that configuration
    marks as having deadline support. Cost: a new configuration value, and
    the configuration can be wrong. Effort: Large.
  - **D.** One lifetime-evidence rule in `mapping::sandbox_state`, which
    inspection, recovery, managed inventory, pause, and resume use. A
    one-shot machine is `Ready` only when InstaBox reports a `deleteAt` no
    later than `createdAt` plus the maximum lifetime plus an allowance of 60
    seconds for the time between `createdAt` and the acceptance of the
    deadline, `autoSuspendAfterSeconds: null`, and `maxRunMinutes: -1`.
    Otherwise it is `Failed`, so every read path returns the exact ID with
    `Failed`, and the caller destroys it. Create keeps its `Creating` result
    and sends no extra read. The fake server sets `deleteAt` and
    `maxRunMinutes` from the create body. Cost: a server that omits one of
    the fields makes every one-shot machine `Failed`. Effort: Small.
  - **E.** Keep the code, and state in the Lifetimes section of
    `docs/instabox-adapter.md` that the deadline relies on InstaBox's
    documented `deleteAfterSeconds`, and that an origin whose server ignores
    it cannot run one-shot work safely. Cost: the gap stays on such an
    origin. Effort: Small.
  - **F.** Add the lifetime evidence to `matches_create_request`, as the
    recovery matcher already does for the reported source and size. A
    one-shot candidate must report a `deleteAt` no later than `createdAt`
    plus the requested seconds plus the 60-second allowance of D,
    `autoSuspendAfterSeconds: null`, and `maxRunMinutes: -1`; otherwise
    recovery returns the existing identity conflict. Do not compare the
    configured `IdleAutoPause` idle timeout, because configuration can
    change it between create and recovery. Decode the four fields in
    `Machine` (`chrono` is already a dependency). The fake server sets
    `deleteAt` from `deleteAfterSeconds` and reports `null` for an idle
    setting of 0; today it echoes `0`. Add a recovery test with a one-shot
    machine that reports no `deleteAt`. This reads the never-adopt rule
    "It must never adopt a resource whose recorded request identity
    conflicts" (`docs/sandbox-contract.md:196-198`, which lists lifetime
    next to size and snapshot selection) as covering the settings that the
    provider reports. Cost: inspection after a received create reply still
    reports `Ready`; after a lost reply the caller gets no ID for cleanup,
    and only a managed-inventory sweep finds the machine; a live run against
    InstaBox must confirm the field shapes. Effort: Small.
  - **G.** F and D together: F for recovery, and D for inspection, managed
    inventory, pause, and resume. After a lost reply, recovery fails closed,
    and managed inventory reports the machine as `Failed` with its exact ID,
    so a cleanup sweep deletes it. Cost: the costs of F and D, and the
    fake-server and test work of both. Effort: Medium.
- **Left out:**
  - A caller-side timer stops when the caller exits.
  - Replaying the create can allocate a second machine.
  - A delete inside create after a read is a second mutation, which the
    lifecycle contract forbids (`docs/sandbox-contract.md:186-190`).
  - A watchdog inside the guest stops a machine but does not delete it.
  - A deadline in the shared `BackendSandbox` changes the interface.
  - A second deadline through `archiveSeconds` or a finite `maxRunMinutes`
    stops or pauses the machine and never deletes it.
  - Reporting `Creating` until the evidence appears makes the caller wait
    out its bound for a machine that never gets a deadline; D's `Failed` is
    better.
- **Wider fix:** G, because D gives every read path the rule from one map, and F keeps recovery fail-closed.
- **Previous examples:** Boat's recovery of a one-shot sandbox requires the
  provider's `ttlSeconds` to equal the requested lifetime
  (`crates/sandbox-boat/src/control/types.rs:75-77`) and fails closed with an
  identity conflict otherwise
  (`crates/sandbox-boat/src/backend/lifecycle.rs:75-79`). Boat create
  confirms settings that no provider response shows:
  `plans/follow-ups/boat-create-confirms-unseen-settings.md`.
- **Related:** `plans/follow-ups/boat-create-confirms-unseen-settings.md`
  has the same cause in Boat: a create trusts settings that no provider
  response shows. `plans/follow-ups/boat-control-create-lifetime-from-labels.md`
  reads the lifetime from labels in Boat, as InstaBox does.
  `plans/follow-ups/boat-create-identity-uses-current-config.md` restructures
  the Boat matcher that F copies, and it also keeps the configured idle
  timeout out of the recovery identity, as F does. The open decision "Host
  pauses or stops a one-shot sandbox" in `plans/instabox-adapter.md`, which
  no follow-up item holds, asks what the adapter reports when InstaBox itself
  pauses or stops a one-shot sandbox. Its recommendation is that an adapter
  never pauses, resumes, or wakes a one-shot sandbox, and that a provider may
  suspend one for host reasons and wake it on use when the processes and the
  deadline stay. Its answer changes the one-shot branch of
  `mapping::sandbox_state` too, so D must agree with it; D changes only where
  the map gives `Ready`, so D does not wait for it.
  `docs/instabox-adapter.md` has 310 lines, past the 250-line target of the
  `documentation` skill, so the first change that edits its body splits it
  into linked pages. E changes that doc, and its effort grade leaves the
  split out. These items also change that doc:
  `plans/follow-ups/instabox-size-selection-unspecified.md`,
  `plans/follow-ups/instabox-restore-failure-result.md`,
  `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
  `plans/follow-ups/instabox-refusals-ignore-reason.md`,
  `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
  `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`,
  and `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** G. F fails closed in recovery, as Boat does for a TTL
  mismatch, and so keeps the rule never to adopt a conflicting resource. Its
  cost after a lost reply is that only managed inventory finds the machine,
  and D reports it there as `Failed` with its exact ID, so a cleanup sweep
  deletes it. D alone would hand the machine to the caller from recovery,
  which adopts a resource whose reported settings conflict with the
  request.
- **Action:** ask the user, because G adds stricter validation of provider
  data and a new `Failed` result for inspection, which the user decides.
