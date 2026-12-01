# InstaBox one-shot lifetime settings are not verified

- **Severity:** High. **Likelihood:** Rare. **Effort:** Small. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 2.
- **Location:** `crates/sandbox-instabox/src/backend/mapping.rs:57-77`
  (`sandbox_state`), `crates/sandbox-instabox/src/control/machine.rs:11-34`
  (`Machine`), `crates/sandbox-instabox/src/backend/lifecycle.rs:158-196`
  (`matches_create_request`, which ignores `auto_suspend_after_seconds` and
  `delete_after_seconds` at lines 168-169), `docs/instabox-adapter.md:88-102`
  (Lifetimes).
- **Reason:** The recommended fix adds stricter validation of provider data,
  which the user decides.

- **Terms:**
  - **One-shot:** the sandbox lifetime that runs until explicit destruction
    or its original provider deadline, and never pauses.
  - **`deleteAt`:** the time that InstaBox reports for the scheduled
    deletion of a machine. It is absent when no deletion is scheduled.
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
- **Problem:** Inspection maps a machine with `state: running` and
  `runtime.ready` to `Ready` (`mapping.rs:60`), and recovery checks only the
  lifetime labels (`lifecycle.rs:186-188`). A one-shot machine on a server
  that ignored the deadline or the idle setting therefore reports `Ready`.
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
    later than `createdAt` plus the maximum lifetime, with a small
    allowance, `autoSuspendAfterSeconds: null`, and `maxRunMinutes: -1`.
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
- **Left out:**
  - A caller-side timer stops when the caller exits.
  - Replaying the create can allocate a second machine.
  - A delete inside create after a read is a second mutation, which the
    lifecycle contract forbids (`docs/sandbox-contract.md:186-196`).
  - A watchdog inside the guest stops a machine but does not delete it.
  - A deadline in the shared `BackendSandbox` changes the interface.
- **Wider fix:** D, because every read path gets the rule from one map.
- **Previous examples:** Boat create confirms settings that no provider
  response shows: `plans/follow-ups/boat-create-confirms-unseen-settings.md`.
- **Related:** `plans/follow-ups/boat-create-confirms-unseen-settings.md`
  has the same cause in Boat: a create trusts settings that no provider
  response shows. `plans/follow-ups/boat-control-create-lifetime-from-labels.md`
  reads the lifetime from labels in Boat, as InstaBox does. A separate open
  decision asks what the adapter reports when InstaBox itself pauses or
  stops a one-shot sandbox. Its answer changes the one-shot branch of
  `mapping::sandbox_state` too, so option D must agree with it.
- **Recommendation:** D. It gives the evidence in the one map that every
  read path uses and returns the machine with the existing `Failed` state.
- **Action:** ask the user, because D adds stricter validation of provider
  data.
