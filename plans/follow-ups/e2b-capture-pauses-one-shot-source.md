# E2B capture can pause a one-shot sandbox

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-05, from the branch
  `calummoore/instabox-sandbox-provider-egfl`, review round 2, finding 54
  and its finding check. The check moved the finding outside the scope,
  because the same gap is on `main`.
- **Location:** `docs/sandbox-contract.md:110-113`,
  `crates/sandbox-e2b/src/control/client.rs:161-174` (`pause_sandbox`),
  `crates/sandbox-e2b/src/control/client.rs:186-207` (`create_snapshot`),
  `crates/sandbox-e2b/src/control/sandbox_access.rs:36-41` (`is_one_shot`),
  `crates/sandbox-e2b/src/backend/snapshots.rs:41-58` (`create`) and
  `:88-114` (`complete_snapshot` and `reconnect_source`).
- **Reason:** The gap is on `main`, so the branch that found it did not
  cause it, and the fix adds a new refusal to an E2B capture path.

- **Terms:**
  - **One-shot sandbox:** a sandbox created with
    `SandboxLifetime::OneShot { max_lifetime }`. It ends at explicit
    destruction or at its original provider deadline.
  - **Lifetime marker:** the E2B metadata entry
    `<prefix>_lifetime=one_shot` that the backend writes at create.
    `is_one_shot` reads it from the sandbox detail of
    `GET /sandboxes/{id}`.
  - **Checkpoint:** the E2B snapshot request
    `POST /sandboxes/{id}/snapshots`, which saves the source sandbox as a
    snapshot.
- **Background:**
  - The shared contract says that a one-shot sandbox "runs until explicit
    destruction or the original provider deadline ends the sandbox. An
    adapter never pauses, resumes, or wakes it"
    (`docs/sandbox-contract.md:110-113`). The rule is older than the branch
    that found this gap. That branch only reworded it and added a rule that
    a provider may suspend a one-shot sandbox for host reasons.
  - The E2B pause route `pause_sandbox` reads the sandbox detail first. It
    returns `Unavailable` for a sandbox with the lifetime marker, before it
    sends a pause (`client.rs:161-174`).
  - The E2B snapshot route `create_snapshot` sends the checkpoint directly.
    It reads no sandbox detail and checks no lifetime (`client.rs:186-207`).
    The backend `create` calls it with the source reference of the request
    (`snapshots.rs:41-58`).
  - After a completed capture, `complete_snapshot` calls
    `reconnect_source`, which calls `connect_sandbox`. For a one-shot source,
    that connect only reads the sandbox detail and resumes nothing
    (`client.rs:139-158`). So the adapter adds no second pause or resume,
    but it also cannot undo the pause of the checkpoint.
  - The E2B snapshot documentation says that a checkpoint pauses the source
    and drops its active command and terminal streams
    (<https://e2b.dev/docs/sandbox/snapshots>). Nobody in this repository
    checked that page.
  - The E2B infrastructure code at commit
    `fd30365b77e8b30418863fd0062af0289ee0aa83`, file
    `packages/api/internal/orchestrator/snapshot_template.go`, pauses the
    source for the checkpoint and resumes it at once. The E2B OpenAPI spec
    at the same commit says: "The source sandbox keeps running in both
    cases". After a checkpoint that fails for a reason that cannot be
    retried, E2B kills the source (`RemoveSandbox` with `StateActionKill`).
  - Nobody checked whether the provider resume after a checkpoint keeps
    the original deadline of a one-shot source.
  - The other adapters keep one-shot work safe from capture in their own
    way:
    - Boat creates every one-shot sandbox with snapshots disabled, and it
      refuses capture of such a source (`docs/boat-adapter.md:175-176`).
    - InstaBox saves a running machine live, without a pause
      (`docs/instabox-adapter.md:206-207`).
    - Agent37 capture does not pause the source and accepts a one-shot
      sandbox (the Snapshots row of the provider comparison table,
      `docs/agent37-adapter.md:916`).
  - Every refusal of this kind happens before dispatch, so it needs a
    result:
    - The typed capture refusal, `BackendSnapshotCreateOutcome::Refused`
      with `SnapshotCaptureRefusal`, ends the request without recovery. It
      is an enum with two variants
      (`crates/sandbox-interface/src/snapshot_capture_refusal.rs:7-24`):
      `Temporary`, with a `TemporaryStartRefusalReason` and the provider
      retry timing, and `Billing`, with a `BillingRefusalReason` and no
      retry. So it cannot carry a lifetime reason today. A new variant for
      a lifetime reason follows the model of `Billing`, which the Agent37
      capture reply `402 insufficient_balance` uses since 5 December 2026.
    - A plain error, such as the `Error::Unavailable` that `pause_sandbox`
      returns, reaches the caller as an `Err` of `create`
      (`snapshots.rs:56`). The shared conformance caller,
      `ConformanceResources::create_snapshot`
      (`crates/sandbox-interface/src/conformance_resources/snapshots.rs:15-33`),
      then runs its bounded recovery waits for every `Err`. They find no
      snapshot.
    - Boat refuses capture of a source with snapshots disabled through a
      plain error before dispatch: `SnapshotCaptureDisabled`, which maps to
      `Error::Internal`
      (`crates/sandbox-boat/src/backend/snapshots.rs:68-74`,
      `crates/sandbox-boat/src/backend/mapping.rs:56`).
  - No E2B test sends a capture for a source with the lifetime marker.
    The snapshot route tests are in
    `crates/sandbox-e2b/src/control/_tests_/control_route_tests.rs` and
    `control_client_tests.rs`.
- **Problem:** The E2B pause route refuses a known one-shot sandbox, but
  the snapshot route sends a checkpoint for the same sandbox with no check.
  The checkpoint pauses the source on the provider side. The reconnect after
  the capture runs only after that pause.
- **Impact if no action:** A caller can interrupt active one-shot work
  through a snapshot capture. The work can lose command output and terminal
  connections, and a failed checkpoint can kill the source.
- **Root question:** How can E2B protect one-shot work when a caller asks
  for a snapshot?
- **Options:**
  - **A.** Check the source lifetime at the snapshot route. Read the
    sandbox detail and refuse a source with the lifetime marker before the
    checkpoint, as `pause_sandbox` does. Return a typed error before
    dispatch, as Boat does for a source with snapshots disabled. Add a
    regression test that sees zero checkpoint requests for such a source.
    Effort: Small.
    - Choose the error type in the fix. A plain error keeps the bounded
      recovery waits of the shared caller. A typed capture refusal ends the
      request at once, but it needs a new variant of
      `SnapshotCaptureRefusal` for a lifetime reason, because neither the
      temporary nor the billing reasons name it.
  - **B.** Give the E2B pause route and the snapshot route one eligibility
    check, so that every operation that can pause the source uses the same
    lifetime rule. Keep passive reads available. This changes the control
    client paths and their tests. Effort: Medium.
  - **C.** Use a provider capture that leaves the source running, its
    connections open, and its deadline unchanged. Confirm these guarantees
    on the deployed E2B API. This needs provider support and live access.
    Effort: Large.
- **Left out:** A check of the source after the capture. It cannot prevent
  the pause.
- **Wider fix:** B. The two operations that can pause the source then use
  the same lifetime rule.
- **Previous examples:**
  - `plans/follow-ups/control-client-extends-one-shot-deadline.md`: another
    E2B public path that can pause or extend a one-shot sandbox.
  - Commit `c90951e` introduced the one-shot lifetime. Boat refuses capture
    from a one-shot source (`docs/boat-adapter.md:175-176`), which is the
    model for the fix.
- **Related:**
  - `plans/follow-ups/image-contract-omits-source-state-after-capture.md`:
    the same provider cause, the pause and resume of an E2B checkpoint. Its
    option B asks each adapter page to state the source state after a
    capture.
    If this item refuses capture of a one-shot source, the E2B text there
    and in `docs/e2b-adapter.md`, section Transport And Reconciliation, must
    say so. Neither item waits for the other.
  - `plans/follow-ups/control-client-extends-one-shot-deadline.md`: the
    same file, `client.rs`, and the same classification. Both pause and the
    new capture check decide "one-shot" from the lifetime marker alone. Its
    option A classifies from E2B's `lifecycle.onTimeout` instead. Build the
    check of this item on that classification if it lands first. Neither
    item waits for the other.
  - `plans/follow-ups/browser-session-image-sources-pass-preparation.md`:
    the same code. Its options add a browser-class check to E2B capture in
    `create` (`snapshots.rs:41-58`), and that check needs the same read of
    the source detail as options A and B here. Use one read for both checks.
    Neither item waits for the other.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: a weaker
    link, the same functions, `create` and `complete_snapshot`. The changes
    do not conflict. Neither item waits for the other.
  - `plans/follow-ups/image-contract-omits-source-class-rule.md`: a weaker
    link. That item asks which snapshot operations the shared contracts
    forbid for the browser consumer class. This item applies a lifetime
    rule to capture. Neither item waits for the other.
- **Recommendation:** B. It closes the indirect pause path with the same
  rule as the explicit pause.
- **Action:** ask the user, because B adds a refusal to an E2B capture path
  that can dispatch on `main`, and the user may want a capture of a one-shot
  source to stay possible.
