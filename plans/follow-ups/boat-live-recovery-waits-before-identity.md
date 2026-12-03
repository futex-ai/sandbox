# Live Boat recovery waits for Ready first

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-11-30, from the branch
  `calummoore/boat-adapter-capability-parity-v3l7`, final review round 2
  finding 304. Its finding check moved it outside the scope of that fix
  round.
- **Location:** `crates/sandbox-boat/tests/live_boat/sandboxes.rs:172-185`,
  `crates/sandbox-interface/src/conformance_resources/ledger.rs:56-109`,
  `crates/sandbox-interface/src/conformance_resources/ledger.rs:164-178`,
  `crates/sandbox-interface/src/conformance_resources/readiness.rs:19-44`.
- **Reason:** The round 2 review covered only the fix commit `f38453e`, and
  `LiveCase::recover_sandbox_create` is unchanged since commit `618d7f6`, so
  the same delay existed before that fix. The code is on this branch only,
  not on `origin/main`, so "Outside the scope" means only outside the scope
  of that review.

- **Terms:**
  - **`LiveCase`:** the live Boat test fixture in
    `crates/sandbox-boat/tests/live_boat/`. It implements `SandboxLifecycle`
    and tracks each sandbox that it creates, for cleanup.
  - **Create recovery:** `recover_sandbox_create`, a read that finds the
    sandbox that one create request made.
  - **Conformance probe:** a shared test in
    `crates/sandbox-interface/src/conformance_*.rs` that exercises an adapter
    through the sandbox interface.
  - **Live test:** a test behind the `live-boat` feature and `#[ignore]`. It
    calls the real Boat API and can cost money.
- **Background:**
  - The shared probe flow records the recovered identity before it waits for
    `Ready`. `create_sandbox_without_wait` puts the request on the pending
    list (`ledger.rs:61`) and calls `recover_sandbox_create`
    (`ledger.rs:80`). On success, it tracks the sandbox and removes the
    request from the pending list (`ledger.rs:81-84`). `create_sandbox` then
    waits for `Ready` through the injected sleeper, for at most 60 seconds
    (`readiness.rs:19-44`). Commit `f38453e` added this order.
  - The live terminal and screen probes pass `LiveCase` as the lifecycle
    (`crates/sandbox-boat/tests/live_boat/terminal_tests.rs:39`,
    `crates/sandbox-boat/tests/live_boat/screen_tests.rs:24`).
  - `LiveCase::recover_sandbox_create` (`sandboxes.rs:172-185`) records the
    sandbox in its own ledger. It then calls `wait_ready`, which polls for at
    most 60 seconds (`WAIT_BUDGET` at `sandboxes.rs:16`,
    `sandboxes.rs:226-251`), before it returns the sandbox.
  - If that wait fails, the `?` at `ledger.rs:80` returns the error while the
    request is still pending. Cleanup then calls `recover_sandbox_create`
    again for each pending request (`ledger.rs:164-178`). `LiveCase` waits up
    to 60 seconds again before the probe can track and delete the sandbox.
  - The standalone live scenarios call `LiveCase::create_ready`
    (`sandboxes.rs:63-86`). It recovers with `recover_only` and waits itself,
    so these scenarios do not need the wait inside `recover_sandbox_create`.
  - Default tests do not run `LiveCase`. The live target is behind the
    `live-boat` feature (`crates/sandbox-boat/tests/live_boat.rs:3`), and each
    live test is `#[ignore]`. The gate compiles the target, because its
    Clippy and test steps use `--all-features` (`xtask/src/check.rs:35-47`).
    Only the live command at `crates/sandbox-boat/README.md:364-372`, with
    `BOAT_API_KEY`, runs it, and that run costs money.
- **Problem:** `LiveCase::recover_sandbox_create` waits for `Ready` before it
  returns the recovered sandbox. When that wait fails, the shared probe still
  has the request pending, and its cleanup waits up to another 60 seconds
  before it deletes a sandbox whose identity is already known.
- **Impact if no action:** A failed live terminal or screen probe keeps a paid
  Boat sandbox up to 60 seconds longer and runs longer. Adapter behaviour
  does not change.
- **Root question:** How can live probes record and clean up a recovered
  sandbox as soon as they know its identity?
- **Options:**
  - **A.** Return the tracked sandbox at once from
    `LiveCase::recover_sandbox_create`. Keep the explicit readiness wait in
    `create_ready` for the standalone live scenarios. Effort: Small. Check
    it with the gate, which compiles the live target, and with one live run
    of the terminal or screen probe, because no default test runs
    `LiveCase`.
  - **B.** Share one readiness helper between conformance and standalone live
    setup. Keep each wait at the point where its caller needs a ready
    sandbox. This needs a shared entry point across crates. Effort: Medium.
- **Left out:** Recovery and setup are the only two places that can own this
  wait. Keeping the wait inside recovery also makes cleanup wait for
  readiness.
- **Wider fix:** B. A shared helper gives readiness polling one
  implementation.
- **Previous examples:** Commit `f38453e` removed the private wall-clock
  readiness wait from the shared resumable probe, and it moved the wait after
  the identity record in `conformance_resources/readiness.rs`.
- **Recommendation:** A. It lets the shared flow record the identity before
  the wait, and it keeps standalone live setup as it is. B best protects the
  codebase, because one helper then owns every readiness wait.
- **Action:** fix after merge, apply A, because the round 2 review covered
  only the fix commit, and this live test code is older than that commit.
