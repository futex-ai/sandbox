# InstaBox Adapter

Status: Active. [PR #34](https://github.com/futex-ai/sandbox/pull/34) is open
as a draft. The pull request that completes the work deletes this plan, as
the `plans` skill says.

Add InstaBox (<https://instabox.sh>) as a third sandbox provider. A new
adapter crate, `crates/sandbox-instabox`, implements each `sandbox-interface`
capability that the InstaBox API can support safely, beside `sandbox-e2b` and
`sandbox-boat`. Its doc, `docs/instabox-adapter.md`, gives the InstaBox reason
for each gap. Caller work runs as a restricted workload account through
trusted helpers that Boat and InstaBox share. One pull request into `main`
delivers every milestone. Consumers, such as Juno and ciproxy, adopt the
adapter in separate changes.

This change does not change the `sandbox-interface` traits or types or the
E2B adapter. It changes Boat only to move its provider-neutral helpers into
the shared crate and to fix three High helper defects, as decisions 1 and 4
say. It adds no egress allowlist, as decision 8 says.

Contract owners:

- [Sandbox contract](../docs/sandbox-contract.md) and the pages that it links.
- The [InstaBox adapter contract](../docs/instabox-adapter.md), new in
  Milestone 1, and the [InstaBox runtime contract](../docs/instabox-runtime.md),
  new in Milestone 15, and the
  [InstaBox capacity and refusals](../docs/instabox-capacity-and-refusals.md)
  page, split out on 4 December 2026, and the
  [InstaBox terminals, images, and screens](../docs/instabox-terminals-images-and-screens.md)
  page, split out in Milestone 13.
- The InstaBox crate README, `crates/sandbox-instabox/README.md`, new in
  Milestone 1.
- The [runtime assets README](../crates/sandbox-runtime-assets/README.md).
- The [workspace README](../README.md).

## Evidence

- API check of 1 December 2026: `.context/instabox/api-check.md`,
  `api-check-control.md`, `api-check-data.md`. OpenAPI lines are cited as
  `O:<line>` of the saved `openapi.yaml`.
- Brainstorm: `.context/instabox/brainstorm.md`.
- Live check of 1 December 2026 with the `instabox` org secret, three
  rounds: `.context/instabox/live-check.md`.
- Options checks: `.context/instabox/options-check.md` and
  `options-check-11.md`.

## Decisions

Cal decided these on 1 December 2026. The brainstorm item numbers are kept.

- **Before the brainstorm:** The adapter takes one API key that holds the
  scopes of its exposed capabilities. It has no key kinds and no
  scope-to-capability map. The doc lists the scopes.
- **1. Caller work without root: B.** Move Boat's provider-neutral trusted
  helpers and their wire codecs into `sandbox-runtime-assets`. Paths, names,
  and schema IDs become parameters. Boat keeps its Boat-only steps, such as
  `image_token.py`. Each adapter keeps its own provider transport. The other
  options were a copy into the new crate (A), new helpers (C), a resident root
  service (D), and a static Rust helper (E). Reason: copies drifted twice, and
  one copy keeps fixes in step. Boat files and the assets README change.
- **2. Proof against the real API: B.** Cal added the `instabox` org secret.
  The live check ran before this plan. One run of the ignored `live-instabox`
  suite runs before the merge. The account is on the Pro plan, so one-shot
  live tests can run.
- **3. Built-in desktop: B.** Each bootstrap refuses runtime work while the
  built-in desktop runs or a VNC server listens on loopback. The doc says
  never to start the built-in desktop on adapter sandboxes. The live check
  showed that `Xvnc` runs as the login user with `-SecurityTypes None`.
- **4. Inherited helper defects: B and C.** Cal answered "B/C". This plan
  reads it as both: fix the three High defects in the shared helpers, and
  design around the defects that InstaBox lets the adapter avoid. The three
  items are `boat-file-staging-lacks-completion-record`,
  `boat-recorder-end-check-misses-staged-output`, and
  `boat-scrub-misses-subordinate-id-processes`.
- **5. Delivery: D.** One pull request with every capability, built in lanes
  that merge into this branch. The other options were a control-plane-first
  split (A), two pull requests (B), and an extraction pull request first (C).

## Decisions of 3 December 2026

Cal accepted every recommended option on 3 December 2026 ("fix according to
recommendation, then create the PR"). The full items, with their options and
reasons, are in the follow-up items named below until the fix deletes them,
and in `.context/instabox/brainstorm.md`, `options-check.md`, and
`options-check-11.md`.

- **6. Terminals: C.** One detached root supervisor for each terminal through
  exec. Input up to the stdin bound, a little under 768 KiB, travels inline
  as base64 in the input helper's stdin manifest. Larger input, up to the
  shared 4 MiB, uses the staged upload. Rejected: A, every input staged; B, a
  resident agent; D, an InstaBox input limit below 4 MiB. Reason: InstaBox
  stdin removes Boat's reason to stage, so typed input stays off the disk.
- **7. Private port token: B.** The adapter publishes with its key. A
  trusted helper keeps the `ibp_` token and the publication ID in root-owned
  state on `/data`, under a lease with an expiry, and rotates only when the
  record is missing or stale. The image scrub removes the record. Rejected:
  A, rotate on every call; C, a sealed label; D, an interface change; E, a
  proxy; F, an in-sandbox publish. Reason: it keeps the call-local contract
  and needs no sandbox egress.
- **8. Egress: A.** `Open` only. The doc gives the InstaBox reasons:
  a restricted policy resolves only listed names, domain rules open every
  port without an SNI check, and the adapter cannot read the feature gate
  before a create. Rejected: B, IP and CIDR lists; C, a block-all profile;
  D, a profile list.
- **9. Host pause of a one-shot sandbox: C.** The shared contract and the
  interface doc comments say: an adapter never pauses, resumes, or wakes a
  one-shot sandbox; a provider may suspend one for host reasons and wake it
  on use when the processes and the original deadline stay. InstaBox reports
  a memory-pressure pause as `Paused` and a pause that does not wake as
  `Failed`. Rejected: A, refuse calls; B, the same rule in the InstaBox doc
  only.
- **10. Create refusals with no exact type: D, with C for `template_limit`.**
  After a definitive `spec_not_allowed`, the adapter reads `GET /v1/me` once,
  and the snapshot when the create used one, and classifies with
  `allowedSpecs`, `alwaysOnAllowed`, and the idle choices. It falls back to
  the status rule of option B when a read fails. `template_not_allowed` and
  `template_job_only` give `PlanSize { PlanRequired }`. `template_limit`
  gets a new typed refusal. Rejected: A, all `PlanSize`; B alone; E, keep
  them ambiguous.
- **11. A desktop started later: B.** Each bootstrap also disables the
  built-in desktop as root: it stops it, masks its units, and blocks its
  start path, and it refuses work when the disable does not hold. A
  bootstrap that finds the desktop running refuses and does not stop it. A
  one-time live check shows that `start` and `install` then fail. Rejected:
  A, document only; C, a template without the desktop; E, a kernel fence;
  F, a workload namespace, which stays the wider fix. The live check of 3 December
  2026 showed the block: a root-owned `/tmp/.X1-lock` that names PID 1 and a
  root-owned `/tmp/.X11-unix/X1` make the API `start` fail, and `install`
  does not undo them.
- **12. Snapshot recovery proof: A.** Capture sends
  `description: "sandbox-operation:<snapshot operation ID>"`, and recovery
  requires that marker. If a live run shows that InstaBox drops
  `description`, use option C, a name derived from the operation.
  The live check of 3 December 2026 showed that InstaBox stores
  `description` and returns it in the read and the list.
  Item: `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`.
- **13. One-shot deadline evidence: G.** A one-shot machine is `Ready` only
  with a `deleteAt` no later than `createdAt` plus the maximum lifetime,
  `autoSuspendAfterSeconds: null`, and `maxRunMinutes: -1`, else `Failed`
  with its ID. The recovery matcher requires the same evidence.
  Item: `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`.
- **14. Shared snapshot rule: B.** `docs/sandbox-image-contract.md` says that
  recovery must prove creation by a stored marker or a provider name derived
  from the operation, and that absence from the earlier inventory is not
  proof. Each adapter applies it: InstaBox through decision 12, Boat and E2B in
  their own way. Item: `plans/follow-ups/snapshot-recovery-trusts-absence-from-before.md`.
- **15. Snapshot list size: A.** The snapshot list route gets its own
  validated reply limit, 8 MiB by default. The crate README states the
  supported size. Ask InstaBox for a `name` filter.
  Item: `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **16. `quota_exceeded`: B.** A new shared start-refusal reason for an
  account quota with an unspecified limit, also used by a typed capture
  refusal of the shared snapshot outcome, on which the reference caller
  stops. `AccountConcurrencyLimit` stays for `concurrency_limit`.
  Item: `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`.
- **17. Size-selection rules: C.** The protocol states the size name format,
  the unchecked send of a well-formed name, the `spec_not_allowed` result,
  and the local refusal of resource amounts, with a Remaining Gaps row.
  Item: `plans/follow-ups/instabox-size-selection-unspecified.md`.
- **18. Provider reason: B.** A new shared start-refusal reason for a
  provider abuse lock, with its retry timing. A live run confirms the code of
  the daily start cap. Item: `plans/follow-ups/instabox-refusals-ignore-reason.md`.
- **19. CI Python: A.** CI runs on `ubuntu-22.04`, which has Python 3.10, the
  documented minimum. Item: `plans/follow-ups/ci-python-newer-than-test-minimum.md`.
- **20. Restore failure: A.** A resume refused before it runs gives a typed
  start refusal with any timing, `machine_cooldown` included. A resume whose
  operation ends in `restore_failed` gives a state conflict with the `Failed`
  state, and the machine keeps its files.
  Item: `plans/follow-ups/instabox-restore-failure-result.md`.
- **21. Failed resume operations: A.** The error of a failed resume
  operation uses the same refusal mapping as an immediate refusal, with the
  HTTP status that the OpenAPI file gives each code. `restore_failed` stays
  first. Item: `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`.
- **22. Protocol doc length: A.** The runtime requirements move to a new
  `docs/instabox-runtime.md`, as Boat has `docs/boat-runtime.md`.
- **23. `AGENTS.md`: A.** `AGENTS.md` names InstaBox wherever it names E2B
  and Boat: the description, the doc list, the smoke test, the live-test
  gate, the conventions, and the dependency directions.
- **Boat desktop, outside the scope: A.** A one-time live check on a Boat
  test sandbox shows whether a running workload can reach Boat's built-in
  desktop. Item: `plans/follow-ups/boat-desktop-start-reaches-running-workloads.md`.

## Design

Design calls of 1 December 2026, made by the orchestrator. Each follows a
requirement in the contract docs or a recorded precedent. The brainstorm file
gives the source of each call, as D1 to D35.

Transport and configuration:

- The client uses the HTTPS origin `https://api.instabox.sh` by default, with
  a validated override for tests, `X-API-Key`, no redirects, bounded bodies,
  and bounded times. Plain HTTP was closed in the live check.
- One validated InstaBox conventions value holds the deployment values: the
  port routing domain (default `instabox.tech`), the idle timeout (300 to
  1800 seconds in whole minutes), the template and its optional version, the
  terminal tag prefix, the screen-helper path, and the image process names.
- The error decoder keeps `code`, `retryable`, `reason`,
  `retryAfterSeconds`, and `operationId`, and error codes decide each handled
  result. The adapter never copies `message`, because it can echo names and IDs. `Debug`
  redacts the key, `ibp_` tokens, signed upload URLs, and SSH tokens.
- Every exec sends `noHistory: true`, so InstaBox keeps no command text or
  output.

Lifecycle:

- Create sends one `POST /v1/machines` with an `Idempotency-Key` from the
  durable operation, `failFast: true`, `vault: false`, `secrets: []`, no
  `env`, the size, the template, and labels for deployment, owner, consumer,
  lifetime, operation, correlation, size, and profile. Managed inventory
  filters on the deployment label, as Boat does. The machine name derives from the
  operation as a second uniqueness fence.
- Recovery only reads: `GET /v1/machines?metadata=...` and the read by name.
  It adopts exactly one machine whose labels match the recorded request. An
  empty result stays in progress. The live check showed that a `creating`
  machine is visible at once.
- A duplicate name gets `409 operation_conflict` with `retryable: false`. The
  adapter treats it as delivery-ambiguous and recovers, because only an
  earlier create of the same operation can hold that name.
- A create that fails before placement deletes its machine. Recovery then
  stays in progress until the consumer's bound ends. `failFast` turns most
  capacity failures into a typed refusal first.
- `template_unavailable` and `kernel_unavailable` are retryable `503`
  refusals that made no machine. They map to a temporary start refusal with
  the `NoReadyMachine` reason, as Boat maps `no_ready_machine`.
  `template_job_only` and `template_limit` are `403` refusals that made no
  machine and that a retry does not clear. Decision 10 of 3 December 2026
  types them. Until Milestone 17 applies it, they and the other decision 10
  codes follow Boat's rule for a
  non-`202` create answer without a typed refusal: the create is
  delivery-ambiguous, and recovery reads run. Recovery then finds nothing and
  stays in progress until the consumer's bound ends, as for a create that
  InstaBox deletes before placement. Corrected on 1 December 2026: an earlier
  call mapped them to `SandboxCreateNotSent`, but that error proves that no
  request was sent, and Boat uses it only before dispatch. Corrected on 1 December 2026, after the control-plane lane found
  that the first two are retryable.
- One-shot sends `deleteAfterSeconds` equal to the maximum lifetime,
  `autoSuspendAfterSeconds: 0`, and `maxRunMinutes: -1`. The adapter accepts
  60 to 86,400 seconds and rejects other values before dispatch.
  `IdleAutoPause` sends the configured idle timeout.
- Delete sends `X-Confirm-Delete` with the machine ID. It completes on a
  finished delete operation or on `404 not_found`. A second delete is `404`.
- Inspection maps every machine state. `suspended` on an `IdleAutoPause`
  machine is `Paused`.

Resumable lifecycle and snapshots:

- Pause is `suspend`. Resume is `resume`. A resume with
  `processesPreserved: false` still succeeds. `machine_cooldown` maps to
  a typed start refusal with its retry timing, and `restore_failed` maps to a
  `Failed` state conflict, as decision 20 says.
- Snapshot names derive from the correlation value. Recovery filters the
  full list by name and `sourceMachineId`. `pending` stays in progress,
  `ready` completes, and `failed` returns its identity for cleanup. A live
  snapshot took about 3.5 minutes, so the live test sets its own readiness
  budget, as the Boat live test does. The shared probes do not change.

Runtime base:

- The login user (`Machine.guestUser`, `user` by default) is the trusted
  controller. It has passwordless sudo, also after a restore. The adapter
  reads `guestUser` and refuses `root`.
- The live check showed no vsock listener inside the machine, so the
  workload cannot reach the guest agent. Root state on `/data`, the home
  lock, `/workspace`, and the workload account survive a stop and start.
- Each bootstrap creates or validates the `sandbox-workload` account with no
  supplementary groups, not in `docker` or `sudo`. It locks `/data/home` to
  `0700`. It checks that the workload cannot write the profile files or read
  `/run/instabox-port/agent.json` and `/run/instabox/secrets`. It refuses
  work while the built-in desktop runs, as decision 3 says, and it disables
  the desktop, as decision 11 says. It creates
  `/workspace` for the workload.
- Trusted state lives in a root-owned `0700` directory on `/data`, because
  `GET /v1/snapshots/{id}/files` shows root-disk files to `images:read` keys.
- Helpers start as `/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S`.
  Manifests travel as base64 on exec stdin, which is byte-exact. A bundle
  that does not fit stdin stages through one verified upload. File payloads
  that fit the stdin bound travel inline the same way, so they never wait on
  disk, as decision 4 asks. Larger payloads travel through `PUT /files` into
  private controller staging. Terminal input follows decision 6.
- Processes use one detached supervisor path. An attach helper streams base64
  frames from an offset over SSE exec and reconnects before 600 seconds. A
  trusted helper kills by PID, start time, and boot ID. A closed SSE stream
  kills its command, so only the detached supervisor holds caller work.
- Each runtime call reads the machine first. A manually paused machine gets a
  typed state error, because exec on it answers `409 machine_not_running`.
  The adapter never sends wake or resume by itself.
- `429 quota_exceeded` maps to retryable unavailability. The doc names the
  shared pool of 32, 64, or 256 requests.

Image preparation, ingress, and screens:

- Image setup and verification run as the workload in non-login shells. The
  scrub runs the shared steps and adds the InstaBox steps: remove port-token
  records, check the port-agent file, and zero the swapfile or fail closed.
- Port ingress refuses port 0, ports below 1024, 5901, and 6768 before
  dispatch, and refuses one-shot sandboxes. The host is
  `<port>-<machine id without m_>.<routing domain>`. The credential is the
  cookie `__Host-instabox_port_auth` with the raw token. The live check showed
  that the proxy strips this cookie and keeps the app's own `Authorization`
  header, which a header credential would replace.
- Screens use a template helper from a screen-capable snapshot, reached
  through port ingress, as on E2B and Boat. The built-in desktop is not used.

Account capacity:

- Capacity leaves out a size with GPUs, because an adapter create cannot
  select a GPU. The shared contract forbids an invented price. Call of
  1 December 2026.
- Capacity reads `allowedSpecs` from `GET /v1/me` and reports each size with
  its vCPU, memory, and disk. The hourly price is vCPU times $0.004 plus GiB
  of memory times $0.00225, from the pricing page of 1 December 2026. The doc
  says that credits, the Free plan, extra disk, and egress are not in it.

Calls of 1 December 2026 on questions from Milestone 1:

- A runtime call on a machine that InstaBox suspended for idleness lets
  InstaBox wake it, because that is the purpose of `IdleAutoPause`. Only a
  manual suspend refuses runtime calls. Item 9 decides the one-shot case.
- The template and its version live in the conventions value, not in each
  profile, as the transport section above says.
- `docs/instabox-adapter.md` was one page until decision 22 of 3 December
  2026 split its runtime sections into `docs/instabox-runtime.md`.

Calls of 3 December 2026 on questions from Milestone 15, made by the
orchestrator. Each follows the shared contract or a decision in force:

- The account-quota reason of decision 16 is a temporary refusal that keeps
  supplied retry timing and invents none, because InstaBox marks
  `quota_exceeded` retryable. The template-limit refusal of decision 10 is a
  temporary refusal with its own reason and no invented timing, because the
  limit clears when machines of that template are deleted. A typed capture
  refusal keeps supplied retry timing.
- A port-ingress call that finds another call's publish lease waits for it
  within its own call budget, then reads the stored record. A lease lasts 30
  seconds. A call that cannot get the record in its budget returns retryable
  `BackendUnavailable`.
- A machine read does not show why InstaBox suspended it. The adapter reads
  the machine's last operation and uses its `trigger`. Only `memory_pressure`
  and `idle` count as a suspend that wakes on use. An unknown or unreadable
  trigger counts as a suspend that does not wake, so a one-shot machine is
  `Failed`.
- The lifetime evidence of decision 13 applies in every state. A one-shot
  machine without it is `Failed`, also when it is suspended or running, and
  every runtime call refuses it with a typed state error.
- A resume refused with `spec_not_allowed` has no requested size, so it gives
  `PlanSize { PlanRequired }` without a read.
- Milestone 14 tries to confirm the code of the daily start cap
  (`extra_starts_daily_cap`). If the live run cannot reach the cap without
  extra cost, the result goes to a follow-up item, and the adapter keeps the
  code mapping of decision 18.
- The screen template of Milestone 13 must not use display `:1`, which the
  desktop disable of decision 11 holds.
- The port-token store of decision 7 is the `ports` child of the root-owned
  trusted state directory on `/data`, mode `0700`. Milestone 12 writes it,
  and the image scrub of Milestone 11 removes it. Call of 4 December 2026.

Calls of 4 December 2026 on Milestone 10, made by the orchestrator. Each
follows decision 6 or the shared terminal contract:

- The terminal supervisor starts through `sudo -n setsid -f` with null
  standard streams, so the launch exec returns at once and the supervisor
  outlives it. The live check showed that such a process survives its exec.
  A launch exec with a nonzero exit started no supervisor, so its staging
  goes.
- Inline input is the base64 of the exact bytes on the stdin of the input
  helper's exec, up to 786,432 bytes, the largest input whose base64 fits
  the 1 MiB stdin limit. The request bundle holds only the size and the
  digest, because the bootstrap writes the bundle to staging.
- An output read waits for new output inside one identity exec, so it holds
  one exec slot for its wait. An outer poll of short helper execs would send
  several requests to the shared pool every 250 milliseconds.
- The login user owns `/data`. So terminal storage accepts a login-user
  directory above the root-owned trusted state when no group and no other
  user can write it, as the bootstrap already does. The trusted state keeps
  its root owner and mode `0700`, and Boat keeps the root-only rule.
  Rejected: trusted state off `/data`, which this design forbids.
- Restored cleanup runs the shared drive steps, as on E2B and Boat.
- Terminal budgets fit the measured InstaBox exec times. Call of 5 December
  2026, made by the lane orchestrator. Each budget assumes at least 6 seconds
  for a bootstrap exec and 3 seconds for any other exec, plus a margin.
  Create, recovery, input, and close have 45 seconds: a create needs 30
  seconds of execs and a 6-second reserve for its last cleanup. Inspection,
  the record read before an input, and the record reads after a launch have
  20 seconds: 9 seconds of execs, the reserve, and a margin. The first record
  read of create and recovery uses the 45-second call deadline, the fix of
  review finding 5 of 5 December 2026. So it can absorb a slow first exec or a
  wake. An output read has the wait plus 20 seconds. Every staging cleanup
  and the port-token release have 5 seconds. The input helper's budget ends 4
  seconds before the cutoff. Restored cleanup keeps 300 seconds. Create and
  recovery drop the `terminal-init` helper, because the identity read creates
  and checks terminal storage under the same lock before it reads the record.
  This saves three execs and keeps every check. In the live run of 4 December
  2026, each exec took 1.84 to 5.44 seconds, and the provider sets that floor.
  Create used 28.53 of 30 seconds, a zero-wait read failed after 3.90 seconds,
  and a cleanup timed out after 2 seconds. The live reruns of Milestone 14
  after this lane merges confirm the new values. Rejected: Boat's values, the
  call of 4 December 2026, which failed in the live run; one budget for each
  exec, which hides the total of a call from its caller.

Calls of 4 December 2026 on the live tests of Milestone 14, made by the lane
orchestrator:

- A snapshot in the live tests has its own readiness budget of 600 seconds,
  polled every 5 seconds. Reason: a live snapshot took about 4 minutes, the
  shared probes stay unchanged, and each poll reads the whole snapshot list.
- Live machines use a 600-second idle timeout. Reason: the adapter sends
  `deleteAfterSeconds` only for one-shot machines, so a machine that an
  interrupted run leaves suspends after 10 idle minutes, and a source stays
  awake through the snapshot wait.
- The live recovery returns a recovered machine at once, and only
  standalone setup waits for `Ready`. Reason: option A of
  `plans/follow-ups/boat-live-recovery-waits-before-identity.md`, so that a
  failed probe deletes its machine without an extra wait.
- Live cleanup accepts a 404 or the `Destroyed` state as proof of deletion.
  Reason: the adapter maps the InstaBox `deleted` state to `Destroyed`.
- The image test publishes a private port before preparation. Reason: the
  scrub then removes a real port-token record.
- A request without the cookie must get a 4xx status, not one exact status.
  Reason: no doc gives the status that the InstaBox proxy returns.
- The live target has no test without `#[ignore]`, so it has no counterpart
  of the Boat test that runs the screen test without its variable. Reason:
  the brief of this lane requires `#[ignore]` on every test.
- The documented live commands pass `--nocapture`. Reason: the test harness
  shows the output of a test only when it fails, so without it the IDs of a
  killed run, and the terminal times and the one-shot deadline of a passing
  run, never appear.

Tests and docs:

- Default tests use a local TLS fake server with the production client, as
  Boat does. Live tests need the `live-instabox` feature and `#[ignore]`, read
  `INSTABOX_API_KEY`, and clean up what they create.
- The orchestrator delegates each milestone, checks it, and owns the gate,
  the commits, the review, and the pull request. Milestones that start
  together run in separate workspaces on lane branches from this branch.

## Milestone 1: Documentation and contract

Depends on: none

State the InstaBox requirements before code. Keep the shared contract
unchanged. Milestone 15 adds the shared text of decision 9.

- [x] Write `docs/instabox-adapter.md`: configuration, transport, creation and
      recovery, lifetimes, secrets and the network boundary, the workload
      account, account capacity and refusals, snapshots, runtime, terminals,
      image preparation, ingress, screens, destruction, conformance, and the
      gaps with their InstaBox reasons. Mark the sections that wait for open
      decisions.
- [x] Write `crates/sandbox-instabox/README.md` with a status line, the key
      scopes, and construction.
- [x] Add InstaBox to the provider list and the capability text of
      `README.md`.
- [x] Check that the three docs state the same rules, and run the Markdown
      link check.

Milestone completed after the orchestrator read the three docs and checked
them against the plan and the shared contract. Evidence:
`.context/instabox-adapter/reports/milestone-1.md`.

## Milestone 2: Shared trusted helpers

Depends on: 1

Move Boat's provider-neutral helpers and codecs into `sandbox-runtime-assets`
with no Boat behaviour change.

- [x] Move the helpers and the wire codecs. Make paths, names, and schema IDs
      parameters. Keep `image_token.py` and other Boat-only steps in Boat.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- [x] Keep every Boat test and real-account fixture passing. Move the tests
      that belong to the moved helpers.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- [x] Update the assets README and the Boat docs that name helper paths.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- [x] Point the open Boat follow-up items at the moved files.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- [x] Run the Boat live suite once with the `boat_read_write` secret.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.

## Milestone 3: Fix the inherited High helper defects

Depends on: 2

Fix the three High defects once, in the shared helpers.

- [x] Fix `boat-file-staging-lacks-completion-record`, with a real-account
      test. Delete its follow-up item.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- [x] Fix `boat-recorder-end-check-misses-staged-output`, with a test. Delete
      its follow-up item.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.
- [x] Fix `boat-scrub-misses-subordinate-id-processes`, with a test. Delete
      its follow-up item.
      Branch: `calummoore/instabox-shared-helpers-and-fixes-n11o`.

## Milestone 4: Crate, client, and fake server

Depends on: 1

- [x] Add `crates/sandbox-instabox` to the workspace with the `live-instabox`
      feature. Branch: `calummoore/instabox-control-plane-5t45`.
- [x] Add the configuration, the conventions value, the HTTPS control client,
      the error map, and the redacted `Debug` forms. Branch:
      `calummoore/instabox-control-plane-5t45`.
- [x] Add the local TLS fake server for tests. Branch:
      `calummoore/instabox-control-plane-5t45`.
- [x] Add the adapter to `cargo xtask smoke-test`. Branch:
      `calummoore/instabox-control-plane-5t45`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestone-4.md` in the control-plane
workspace.

## Milestone 5: Lifecycle and account capacity

Depends on: 4

- [x] Implement create, recovery, inspection, managed inventory, and destroy
      for `IdleAutoPause` and one-shot sandboxes. Branch:
      `calummoore/instabox-control-plane-5t45`.
- [x] Map start refusals. The ambiguous codes get the mapping of decision 10
      in Milestone 17. Branch:
      `calummoore/instabox-control-plane-5t45`.
      Done in Milestone 17.
- [x] Reject `Allowlist` before dispatch, unless item 8 says otherwise.
      Branch: `calummoore/instabox-control-plane-5t45`.
- [x] Implement account capacity. Branch:
      `calummoore/instabox-control-plane-5t45`.
- [x] Run the lifecycle and one-shot probes on the fake server. Branch:
      `calummoore/instabox-control-plane-5t45`.

Evidence: `.context/instabox-adapter/reports/milestone-5.md` in the
control-plane workspace.

## Milestone 6: Resumable lifecycle

Depends on: 5

- [x] Implement pause and resume. Branch:
      `calummoore/instabox-control-plane-5t45`.
- [x] Run the resumable probe on the fake server. Branch:
      `calummoore/instabox-control-plane-5t45`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestones-6-7.md` in the control-plane
workspace.

## Milestone 7: Snapshots

Depends on: 5

- [x] Implement snapshot inventory, create, recovery, inspection, and delete,
      and create from a snapshot. Branch:
      `calummoore/instabox-control-plane-5t45`.
- [x] Run the snapshot probe on the fake server. Branch:
      `calummoore/instabox-control-plane-5t45`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestones-6-7.md` in the control-plane
workspace.

## Milestone 8: Runtime base and processes

Depends on: 3, 5, 15

- [x] Implement the bootstrap, the workload account, the desktop refusal, and
      the access gate, with the desktop disable of decision 11 and the
      one-shot pause rule of decision 9.
      Branch: `calummoore/instabox-runtime-base-ip5a`.
- [x] Implement collected and streaming processes and read-only exec over the
      shared supervisor. Branch: `calummoore/instabox-runtime-base-ip5a`.
- [x] Run the process probes on the fake server.
      Branch: `calummoore/instabox-runtime-base-ip5a`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestone-8-orchestrator-check.md` in the
runtime-base workspace.

## Milestone 9: Files

Depends on: 8

- [x] Implement bounded reads and atomic writes through the shared helpers.
      Branch: `calummoore/instabox-runtime-base-ip5a`.
- [x] Run the file probe on the fake server.
      Branch: `calummoore/instabox-runtime-base-ip5a`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestone-9-orchestrator-check.md` in the
runtime-base workspace.

## Milestone 10: Terminals

Depends on: 8, 15

- [x] Implement terminals with the approach of decision 6.
      Branch: `calummoore/instabox-terminals-4o56`.
- [x] Run the terminal probe on the fake server.
      Branch: `calummoore/instabox-terminals-4o56`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestone-10-orchestrator-check.md` in the
terminals workspace.

Review of 4 December 2026 against the primary branch, two rounds, each with
one finding check per finding. Round 1 found five findings, all fixed in this
branch: one locked helper call now checks the record, opens the transcript,
and exports the range, with the read's own execution cutoff; the docs state
the staged-input leftover; and a real-account test runs the generated launch
command. Round 2 found five more: four fixed in this branch (the read's
refusal mapping, one exit rule for exec replies, and two tests) and one
deferred. The deferred findings and the wider fixes are follow-up items.
Evidence: `.context/reviews/` in the terminals workspace.

## Milestone 11: Image preparation

Depends on: 7, 9

- [x] Implement staging, setup, verification, the scrub with its InstaBox
      steps, and measurement.
      Branch: `calummoore/instabox-image-preparation-q24v`.
- [x] Run the image probe on the fake server.
      Branch: `calummoore/instabox-image-preparation-q24v`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestone-11.md` in the
image-preparation workspace.

## Milestone 12: Port ingress

Depends on: 8, 15

- [x] Implement port ingress with the token store of decision 7.
      Branch: `calummoore/instabox-port-ingress-86of`.
- [x] Run the ingress probe on the fake server.
      Branch: `calummoore/instabox-port-ingress-86of`.

Milestone completed after the lane orchestrator checked the code. Evidence:
`.context/instabox-adapter/reports/milestone-12-implementor.md` and
`milestone-12-docs.md` in the port-ingress workspace.

Design calls of 4 December 2026 for this milestone, made by the lane
orchestrator. Move them to "Design" when this lane merges:

- A port-ingress call has a 60-second budget, and a call that waits for
  another call's lease reads the record again each second. Reason: the wait
  must outlast one 30-second lease of a call that ended without a release.
- A publish sends no `Idempotency-Key`. Reason: the live check showed that
  publish needs none, and `publishPort` in the OpenAPI file lists no key.
- A call that gets the lease lists the ports again before it publishes.
  Reason: a listing from before the lease can miss a record that another call
  stored, and a publish would then rotate that call's token.
- A call starts no publish or rotation later than 30 seconds after it asks
  for the lease. Reason: the lease must still hold when the mutation starts.
- A provider URL confirms the host only when it is the exact origin, with or
  without the final slash. Reason: URL parsing can hide an explicit port,
  empty user data, or a path.
- A token must start with `ibp_`, have at most 512 bytes, and use only
  cookie-value bytes. Reason: the rule refuses the port-agent credential
  `ibpv_` and every value that the cookie credential cannot carry.
- A record with malformed content counts as missing. A store directory or
  record with a wrong type, owner, or mode fails the call. Reason: a malformed
  record only forces a rotation, but a wrong owner shows that another writer
  changed the store.
- A one-shot machine without its lifetime evidence gets the
  `SandboxStateConflict` with `Failed` of every runtime call, before the
  one-shot refusal. Reason: the call of 3 December 2026 on decision 13
  applies to every runtime call.

Review of 4 December 2026 against the primary branch, round 1: six findings
and one raised wider fix. Fixed in this branch: the token helper measures each
lease on the monotonic clock with the boot ID, a call returns a stored token
only when no other call holds an active lease and a later listing still names
its publication, an oversized record counts as missing, and root tests prove
the store lock. Three items wait for the user as follow-up items: the scope of
the desktop rule, a late rotation that revokes a newer token, and the missing
publish precondition at InstaBox. The open item on port-ingress error results
is a follow-up item too. Round 2 found three more findings, fixed in this
branch: the claim step now confirms every stored token with a listing after
its read, a root test sends a late store after a completed takeover, and a
table test holds each late reply past the publish window. Two wider fixes are
follow-up items: scripted helper replies in the TLS fake wait for a later
branch, and a publish window carried in the claim result waits for the answer
on the late rotation. Evidence:
`.context/reviews/` in the port-ingress workspace.

## Milestone 13: Screens

Depends on: 10, 12

- [x] Implement the screen stack and resize.
      Branch: `calummoore/instabox-screens-orzl`.
- [x] Run the screen probe and the complete conformance harness on the fake
      server. Branch: `calummoore/instabox-screens-orzl`.
- [x] Replace the stand-in terminals and ingress in the image conformance
      test with the real capabilities.
      Branch: `calummoore/instabox-screens-orzl`.
- [x] Split `docs/instabox-runtime.md`, which passed 250 lines, into linked
      pages. Branch: `calummoore/instabox-screens-orzl`.

Milestone completed after the lane orchestrator checked the code and the
docs. Evidence: `.context/instabox-adapter/reports/milestone-13-code.md`,
`milestone-13-docs.md`, and `milestone-13-docs-phase-2.md` in the screens
workspace.

Review of 4 December 2026 against the primary branch, round 1, with one
finding check per finding: five findings, all fixed in this branch. A resize
that the adapter proves never started now returns the typed error of its
failure instead of an unconfirmed result. A resize with a deadline no longer
wakes a suspended machine, as the interface requires. The complete harness
test checks the restored cleanups and the terminal calls again, the decoder
tests change one bound at a time, and the design call above states the real
budgets. The shared guard of the harness cleanup, the Boat copy of the
launch proof, and the untested deadline cap of Boat and E2B are follow-up
items. Round 2 found four more findings. Three are fixed in this branch: the
README states the real stop window of a resize, the resize matches every
launch result with its own arm, and tests cover a lost or failed launch
before `release` and a refused capability discovery. The fourth, a result
that waits for slow cleanup requests after the deadline, is a follow-up
item, with the same problem in Boat and E2B and a shared discovery
operation. Evidence: `.context/reviews/` in the screens workspace.

Design calls of 4 December 2026 for this milestone, made by the lane
orchestrator. Move them to "Design" when this lane merges:

- Screens follow the Boat design. The collected process path runs the
  template helper's `ensure` and `capabilities` as the workload, and the
  streaming process path runs each resize under the shared resize supervisor.
  The budgets are those of Boat: 300 seconds for ensure and 15 seconds for
  capabilities. A resize without a deadline has a 15-second total, and the
  3-second termination allowance leaves the helper 12 seconds. A resize with
  a deadline has the earlier of that deadline and 18 seconds as its total,
  with the same allowance. E2B shares the ensure, capabilities, and
  supplied-deadline budgets. Without a deadline, E2B runs the helper with no
  supervisor for up to 15 seconds, as
  `plans/follow-ups/e2b-resize-without-deadline-confirmation.md` records.
  Reason: the runtime contract names this design, and the same budgets keep
  InstaBox in step with Boat. Corrected on 4 December 2026, after the review
  of this lane found that an earlier text gave the helper 15 seconds without
  a deadline.
- One shared decoder of the capability reply of the screen helper goes into
  `sandbox-runtime-assets` as an additive item, and InstaBox uses it. Boat
  keeps its own copy, because this milestone does not change Boat. Reason:
  decision 1 moved the wire codecs into the shared crate because copies drift,
  and the E2B and Boat copies already differ on a JSON array.
- The InstaBox resize keeps the gap of
  `plans/follow-ups/boat-resize-cleanup-misses-helper-group.md`: a stop by the
  trusted runner kills the group of the resize supervisor, not the group of
  the helper. Every such path returns `ScreenViewportResizeUnconfirmed`, so the
  caller keeps its fence. Reason: the fix changes the shared runner and Boat,
  which is outside this milestone, so that item records InstaBox too.
- `docs/instabox-runtime.md` keeps the workload boundary, the built-in
  desktop, suspend and resume, processes and files, and port ingress. The new
  `docs/instabox-terminals-images-and-screens.md` holds terminals, image
  preparation, and screens. Reason: it mirrors the E2B page names, and each
  page stays far under 250 lines.
- The Screens section states the template rules that follow from the
  requirements in force: the runtime refusal of the built-in desktop applies
  to the template's servers, display `:1` stays free of the template, and the
  bridges use ports that port ingress accepts, on a non-loopback address.
  Reason: each rule follows a requirement in force, so none is a new
  requirement.

## Milestone 14: Live tests and docs

Depends on: 6, 7, 9, 10, 11, 12, 13

- [x] Add the ignored `live-instabox` tests for every capability.
      Branch: `calummoore/instabox-live-tests-7gkj`.
- [x] Run them once with the `instabox` secret, and save the results under
      `.context/instabox/`.
- [x] Check live, and record: the terminal time budgets, the code of the
      daily start cap (`extra_starts_daily_cap`), the one-shot fields
      `deleteAt`, `autoSuspendAfterSeconds`, and `maxRunMinutes`, and a
      failed resume operation, as far as each can be reached without extra
      cost.
- [x] Bring the three docs in line with the code.

The design calls of 4 December 2026 for the live tests are in
[Design](#design).

Live results of 4 December 2026. Evidence: `.context/instabox/live-run-1.log`
to `live-run-5.log`, `live-diag-1.log`, and `live-diag-2.log`.

- Each of the 12 tests of the general command passed in its last run:
  capacity, the lifecycle and one-shot probes, one-shot lifetime evidence,
  processes and files, the port ingress probe, private ingress with the
  cookie, both resumable tests, the snapshot restore, image preparation, and
  both terminal tests. Every run ended with no machine and no snapshot left.
- The live run found two defects. A machine created from a prepared image
  first reads as `stopped` with an active `operationId` and
  `desiredState: running`, and the adapter reported it as `Failed`. Commit
  `d0db5fe` reports that case as `Creating`, and the image test then passed.
  The old terminal budgets were too short, because each InstaBox exec takes
  about 1.9 seconds and an access helper exec 3.0 to 5.4 seconds.
  [PR #40](https://github.com/futex-ai/sandbox/pull/40), merged in `472813d`,
  set the budgets of the call of 5 December 2026 in Design.
- On `472813d`, both terminal tests passed within the new budgets. The
  measured times against the budgets were: create 23.26 of 45 seconds,
  inspection 11.80 of 20, input 20.62 of 45, a zero-wait read 11.65 of 20,
  and close 8.89 of 45.
- A one-shot machine with a 300-second lifetime reported `deleteAt` 300
  seconds after `createdAt`, `autoSuspendAfterSeconds: null`, and
  `maxRunMinutes: -1`, the lifetime evidence of decision 13.
- Not run: the screen test, because no saved screen snapshot exists, and
  making one needs a screen template build. Not reached without extra cost:
  the daily start cap, which needs paid extra starts, and a failed resume
  operation, which needs a provider fault. The adapter keeps the code
  mapping of decision 18. Follow-up items:
  `plans/follow-ups/instabox-refusals-ignore-reason.md`,
  `plans/follow-ups/instabox-failed-resume-unchecked-live.md`, and
  `plans/follow-ups/instabox-screen-live-test-never-run.md`.
- Docs check of the same day: a check of the values, names, and status
  lines of the four InstaBox pages against the code and the crate README
  found no stale text and no disagreement on a requirement. The status line
  of `docs/instabox-capacity-and-refusals.md` now links the daily start cap
  item instead of this milestone.

Review of 4 December 2026 against the primary branch, two rounds, each with
one finding check per finding. Round 1 found four findings. Its checks removed
one: cleanup by inventory labels can delete only machines with the run's own
random labels. Three are fixed in this branch: pending snapshot cleanup
requires the exact operation marker, the live logger prints only known
provider codes, and the image test proves through port ingress that the scrub
removed the token record. Round 2 found five more. Its checks removed the
repeat of the cleanup finding. Three are fixed in this branch: an unreadable
setting fails the setup, cleanup reports each create whose result stays
unknown, and the image test also requires the same private publication. The
fifth, the stale status line of `docs/instabox-adapter.md`, waits for the
primary orchestrator, because this lane may not change `docs/`. The wider
fixes and the Boat and E2B copies are follow-up items. Evidence:
`.context/reviews/` in the live-tests workspace.

## Milestone 15: Documentation of the decisions of 3 December 2026

Depends on: none

State the requirements of decisions 6 to 23 before code.

- [x] Split the runtime sections of `docs/instabox-adapter.md` into a new
      `docs/instabox-runtime.md` (decision 22).
- [x] State decisions 6, 7, 8, 11, 12, 13, 15, 17, 20, and 21 in the InstaBox
      docs, and remove the status-line entries that they settle.
- [x] State decisions 9, 10, 14, 16, and 18 in the shared contract docs.
- [x] Name InstaBox in `AGENTS.md` (decision 23).

## Milestone 16: Shared refusal types and the snapshot rule

Depends on: 15

- [x] Add the shared refusal types of decisions 10, 16, and 18, the typed
      capture refusal of decision 16, and the interface doc comments of
      decision 9. Keep E2B and Boat compiling with their current mappings.
      Branch: `calummoore/instabox-shared-types-and-control-fixes-hp8m`.
- [x] Apply the proof-of-creation rule of decision 14 to Boat and E2B
      snapshot recovery, and delete
      `plans/follow-ups/snapshot-recovery-trusts-absence-from-before.md`.
      Branch: `calummoore/instabox-shared-types-and-control-fixes-hp8m`.
- [x] Pin CI to `ubuntu-22.04` (decision 19), see the gate pass there, and
      delete `plans/follow-ups/ci-python-newer-than-test-minimum.md`.
      Branch: `calummoore/instabox-shared-types-and-control-fixes-hp8m`.
      Evidence: CI run `47254621791` of pull request #33 passed on the
      `ubuntu-22.04` image on 4 December 2026.
- [x] Run the Boat desktop live check, record the result in
      `docs/boat-runtime.md`, and resolve
      `plans/follow-ups/boat-desktop-start-reaches-running-workloads.md`.
      The primary orchestrator ran it on 3 December 2026. Boat has no defect:
      its display requires X authorization, and Sunshine requires
      credentials. Evidence: `.context/instabox/boat-live/`.

## Milestone 17: InstaBox control fixes

Depends on: 16

- [x] Apply decisions 10, 12, 13, 15, 16, 18, 20, and 21 in
      `crates/sandbox-instabox`, each with its regression test, and delete
      each follow-up item that a fix resolves.
      Branch: `calummoore/instabox-shared-types-and-control-fixes-hp8m`.

## Milestone 18: Verification, commit, review, and pull request

Depends on: every other milestone

- [ ] Merge `main` into this branch.
- [ ] Run the targeted tests and `cargo xtask check`.
- [ ] Commit with Conventional Commits and push the branch.
- [ ] Review the complete local diff against `origin/main` with the
      `implementation-review` skill after the push. Report the findings,
      then apply the fix rule: fix the `fix now` findings, record follow-up
      items under `plans/follow-ups/` for the rest, re-review once, and
      report.
- [ ] Delete this plan when the `plans` skill says, under "Deleting the
      plan".
- [ ] Open the pull request. Its description gives the decisions and the
      design calls of this plan with their dates, a permalink to this plan,
      and the follow-up items that the change adds.
