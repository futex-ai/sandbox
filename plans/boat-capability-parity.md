# Boat Capability Parity

Status: Active. The owner approved this plan on 28 November 2026. On branch
`calummoore/boat-adapter-capability-parity-v3l7`, no pull request yet. The
pull request that completes the work deletes this plan, as the `plans` skill
says.

## Summary

The Boat adapter (`crates/sandbox-boat`) implements lifecycle, saved
snapshots, processes, files, and account capacity. The E2B adapter also
implements resumable lifecycle, image preparation, terminals, port ingress,
and screens. This change brings Boat to the E2B set wherever Boat's public API
allows it. Each gap that stays gets a real Boat reason in the docs.

After this change, Boat implements port ingress, resumable lifecycle with a
stop and resume that keeps the disk, image preparation, terminals, and
screens. The remaining gaps are the egress allowlist and a pause that is
sure to keep memory. Each has a Boat reason below.

Evidence: Boat's OpenAPI file and doc pages, checked on 26 and 28 November
2026, and live calls with the owner's key on 28 November 2026. The notes are
in `.context/boat-parity/`: `boat-api-verification.md`,
`boat-api-recheck-2026-11-28.md`, `live-checks.md`, `brainstorm-report.md`,
and `plan-check.md`. A copy of the docs is in `boat-docs/`.

Contract owners:

- [Sandbox contract](../docs/sandbox-contract.md).
- [Transport and diagnostics](../docs/sandbox-transport-safety.md).
- [Terminals and screens](../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../docs/sandbox-image-contract.md).
- [Capability conformance](../docs/sandbox-conformance.md).
- [Boat adapter](../docs/boat-adapter.md).
- The [Boat crate README](../crates/sandbox-boat/README.md).
- The [interface crate README](../crates/sandbox-interface/README.md).

Replaced ways:

- A header-only `PortIngressCredential` (`new(header_name, header_value)`,
  `header_name()`, `header_value()`) becomes a typed credential with a header
  kind and a cookie kind. Consumers: `crates/sandbox-e2b/src/backend/port_ingress.rs`
  and its unit test, the live E2B ingress and screen probes
  (`crates/sandbox-e2b/tests/live_e2b/port_ingress.rs`, `screen.rs`), the
  interface tests, and the interface README. Moved and deleted in Milestone 3.

## Decisions

The owner answered each item on the date given. The brainstorm report keeps
every option and its evidence.

1. **Egress allowlist, 27 November 2026: A, keep the gap.** Boat keeps
   rejecting `Allowlist` before dispatch. A create can set a policy other
   than the inherited one only with the `network.write` action, which only
   Boat's `admin` preset holds. The adapter must not need account
   administration. Rejected: B, a policy for each request with an admin key.
   C, Boat environments that the deployment owns. D, an in-sandbox firewall.
   Reason: egress is an admin setting, not a request for each sandbox. No
   consumer passes anything but `Open` today.
2. **Domain and wildcard entries, 27 November 2026: closed by Decision 1.**
3. **Adapter configuration, 27 November 2026.** No key kinds and no mapping
   from scope to capability. The adapter keeps one key with the actions of
   its exposed capabilities.
4. **Resumable lifecycle, 28 November 2026: B, stop and resume.** An
   `IdleAutoPause` create sends `snapshots: true` and keeps `noEnv: true` and
   `monitoring: false`. Pause is `POST /stop`, and resume is `POST /resume`.
   Each adapter access to a running `IdleAutoPause` sandbox moves the
   deadline with `PATCH ttlSeconds`. Runtime calls on a stopped sandbox
   return a typed state error. Memory and processes are not sure to survive.
   Rejected: A, one-shot only. C, a typed resume fidelity in the interface.
   Reason: Boat supports a resume that keeps the disk, and the contract does
   not promise memory. This changes the decision in force from
   `plans/sandbox-capabilities-and-boat.md` for `IdleAutoPause` creates
   only. One-shot creates keep `snapshots: false`.
5. **Port credential, 28 November 2026: B, typed cookie credential.**
   `PortIngressCredential` gets a cookie kind. E2B keeps the header kind.
   Rejected: A, a `Cookie` header with a merge rule for consumers. Reason: a
   typed cookie cannot replace the browser cookies that a consumer forwards.
6. **Boat's own ports, 28 November 2026: B, refuse them.** Port ingress
   refuses 22, 6080, 8090, 8911, and 47984 to 48010 before the provider
   call. Rejected: A, every port. C, only configured ports. Reason: Boat says
   apps must not use these ports. The live check showed that Boat itself
   publishes them.
7. **Terminals, 28 November 2026: A, a trusted supervisor over HTTPS.**
   Rejected: B, the same supervisor over SSH. Reason: A meets the whole
   terminal contract over the HTTPS transport in force.
8. **Image sources, 28 November 2026: B, capture follows the resumable
   lifetime.** Image sources are `IdleAutoPause` sandboxes. Rejected: A, a
   source that only the caller owns. C, a profile flag. D, a typed capture
   field. Reason: it adds no decision beyond Decision 4.
9. **Live checks, 28 November 2026: C.** The owner added the secret
   `boat_read_write`. The orchestrator runs bounded live checks with it, and
   the branch adds ignored tests behind a `live-boat` feature.
10. **Terminal capture failure, 30 November 2026: C, a durable capture
    outcome.** Each Boat terminal gets one root-owned capture-outcome entry,
    created under the storage lock before the identity record is published
    and bound to the same PID, start time, boot ID, tag, and operation ID.
    The supervisor marks it complete only after the final transcript fsync.
    The identity helper reports a failed capture when the recorded process
    exited on the same boot without that mark, and the adapter maps that to
    `TerminalState::Failed`. Close stays idempotent and keeps the decision of
    22 September 2026 (close does not drain or persist the transcript). A
    record from another boot stays `Exited`. Rejected: A, a close reply after
    the sync (silent when a failure stopped the terminal first, and against
    the close decision). B, a completion result that close verifies (a
    retried close fails forever). D, a disk reservation at create (a new
    create rejection, and I/O errors stay). E, a contract sentence only.
    Reason: it reports the failure where the caller reads the final bytes and
    keeps close idempotent.
11. **Terminal input limit, 30 November 2026: C, one shared constant.**
    `sandbox-interface` exports a terminal input limit of 4 MiB. The terminal
    contract states it. Both adapters refuse larger input with
    `InputTooLarge { limit }` before provider access, as they refuse
    `PROCESS_RUN_MAX_ARGV_BYTES`. E2B starts to refuse input above it.
    Rejected: A, a Boat-only limit. B, several chunks per input. D, a limit
    for each adapter. E, ordered pieces. F, a readable limit per backend.
    Reason: one code-owned bound stops a transfer chunk from becoming a
    public limit that differs by provider.
12. **Merge, 30 November 2026.** The owner asked the orchestrator to merge
    this pull request when it is ready, which replaces "do not merge" of the
    task for this pull request.
13. **Third fix round, 1 December 2026: B.** The owner chose a third fix
    round for the critical finding that a stalled transcript write after a
    natural shell exit drops the last output, together with review finding
    401 (a recorder error marks a partial capture complete). Rejected: A,
    merge and fix after; C, a doc sentence only. Reason: the loss is silent
    today and the owner wants it closed before the merge.

## Design

### Live facts

The live calls of 28 November 2026 showed these facts. The plan relies on
them.

- Boat publishes its own ports through `POST /host` without a refusal.
- `POST /host` does not change `archiveAfter`. A repeat call for one port
  returns the same token. Each port has its own token. A request without the
  token gets 404 with no redirect. The hosted app receives the `_port_auth`
  cookie.
- A create with `network: {mode: open}` succeeds without `network.write`
  when the inherited policy is open.
- `noEnv: true` does not remove `ASCII_TOKEN`. It is in the command
  environment and in `/home/user/.bashrc`.
- Commands run as `user`. Boat's desktop runs as `user`, and Xorg as root.
- A stop and a resume a few minutes apart kept memory, processes, the PID,
  the boot ID, and the provider ID. The stopped state is `archived`. A
  stopped sandbox answers `POST /commands` with 409 `machine_not_running`.
- The create answer has no `snapshots` field. `GET` has it.

### Design calls

The orchestrator made these calls on 28 November 2026. Each follows from a
requirement in force or from a decision above. The plan check of
28 November 2026 reviewed them.

- Inherited Boat policies: the docs state only that hosted ports and the
  desktop work in every outbound mode. A create that sends no `network`
  field can still inherit a restricted policy while its label says `open`.
  That gap is older than this plan. It becomes a follow-up item with the
  fix "send `network: {mode: open}` on every create", which adds a create
  refusal and needs the owner.
- Ingress refuses one-shot sandboxes with `BackendUnavailable`, as E2B does,
  because the contract requires a non-mutating path for one-shot access and
  `POST /host` registers a route.
- Ingress never sends `public: true`, because a public URL has no token.
- Ingress builds the host from the configured routing domain (default
  `on.boat.dev`) and the `subdomain` label from `GET /sandboxes/{id}`. The
  label must match Boat's documented label pattern. E2B builds its host from
  the checked provider sandbox ID in the same way. The URL that `/host`
  returns is only a check: its host, port, and `_token` must match, or the
  call fails closed. A null subdomain fails.
- Ingress refuses ports with `InvalidPort`. It takes `localhost` from
  validated configuration, default `false`. It keeps the URL and the token
  out of `Debug` and errors.
- The idle timeout comes from validated Boat configuration. Create sends it
  as `ttlSeconds`. Before a stream starts on an `IdleAutoPause` sandbox, the
  deadline moves to the larger of the idle timeout and the stream deadline,
  as E2B does.
  Orchestrator call, 28 November 2026, from review item 20 of PR #21: a
  trusted maintenance helper also reserves the larger of the idle timeout and
  its own remaining time.
- The access gate reads the sandbox before each runtime call. An unknown or
  malformed lifetime label counts as one-shot: no `PATCH`, no `/resume`.
- A state conflict, such as a lifetime label that disagrees with
  `snapshots`, maps to `Failed`. Inspection gets no new failure.
- Pause requires the `IdleAutoPause` label, `snapshots: true`, and no
  expired data. It never sends `force`. After an `IdleAutoPause` create, the
  adapter reads the sandbox and requires `snapshots: true`. A mismatch is
  delivery-ambiguous.
- Terminals use Boat's own privilege drop, not E2B's: the supervisor starts
  through the existing sudo loader with `env -i`, and the shell gets the
  Boat `handoff` and a fresh environment with no `ASCII_TOKEN` and no
  `SUDO_*` name. The terminal code is a Boat copy because the decision in
  force shares only unchanged assets through `sandbox-runtime-assets`.
- The terminal identity record holds the boot ID, so a resume on a new
  machine cannot match an old PID.
- The image scrub copies every E2B step. It also removes `ASCII_TOKEN` from
  the controller's startup files as root, stops workload processes before
  the measurement, and removes only completed adapter staging.
- Screens use the E2B design: a template helper at a configured path, run
  as the workload from a screen-capable saved snapshot, and reached through
  port ingress. A Boat screen template must put its bridges on ports that
  Decision 6 does not refuse. Every resize runs under the trusted supervisor
  with the three proven outcomes from E2B. Boat's built-in desktop runs as
  the controller account, so the adapter does not use it.
- New deployment values come from one validated Boat conventions value: the
  routing domain, the ingress `localhost` default, the idle timeout, the
  terminal tag prefix, the screen-helper path, and the image process names.
- After this change Boat implements every capability of the complete
  harness, so `exercise_backend` runs on the Boat fake server. New probes go
  in new files.
- Process stdin does not change. No trait has stdin.

### Remaining gaps and their Boat reasons

| Gap | Boat reason |
| --- | --- |
| Egress allowlist | Only the admin-preset `network.write` action can set a policy, and the adapter needs no account administration. |
| A pause that is sure to keep memory | Boat has no pause. A stop can remove the machine. Boat says that a resume within 10 minutes usually keeps memory, but "Do not count on it". |
| One-shot port ingress | `POST /host` registers a route, and one-shot access must not mutate. |

## Milestone 1: Documentation and contract

Depends on: none

State the requirements and the decisions before the code changes. The docs
implementor writes this milestone. It does not edit Rust files.

- [x] Correct the stale egress text in `docs/boat-adapter.md` and
      `crates/sandbox-boat/README.md` with the `network.write` reason. State
      that hosted ports and the desktop work in every outbound mode.
- [x] Add the typed cookie credential to the port-ingress rule in
      `docs/sandbox-contract.md` and the interface README.
- [x] Clarify in `docs/sandbox-transport-safety.md` that a private-port host
      combines the configured domain with one checked provider label.
- [x] Update `docs/boat-adapter.md`: creation for both lifetimes, the
      capture source rule, the key actions (`host`, `sandbox.update`,
      `sandbox.stop`, `sandbox.resume`), data retention with snapshots on,
      the account setting "Snapshots off", `ASCII_TOKEN`, and the new
      sections for ingress, resume, terminals, image preparation, and
      screens. Replace the "outside this adapter's supported capabilities"
      paragraph with the remaining gaps. Mark behaviour that later
      milestones build with a status line.
- [x] Update `docs/sandbox-conformance.md` and `docs/juno-adoption.md`.
- [x] Update `AGENTS.md` for the `live-boat` feature and the Boat conventions.
- [x] Check the local links and the Markdown.
- [x] Split the Boat doc into `docs/boat-adapter.md` and
      `docs/boat-runtime.md`, allow status lines in `AGENTS.md`, and add Boat
      to the review-focus rules. Orchestrator call, 28 November 2026.

Milestone completed after the orchestrator checked the egress text, the
new rules, and the link check. Evidence: the M1 subagent report.

## Milestone 2: Shared Boat scaffolding

Depends on: none

Add the shared pieces that later milestones need, with no new behaviour.

- [x] Add the validated Boat conventions value with every field from the
      design calls, and fix the `BoatProfile` comment in `config.rs`.
- [x] Add `PATCH` and the routes for host, stop, stop read, resume, sandbox
      update, and network read to the Boat transport and control API.
- [x] Add matching fake-server routes, and split the router so that each
      file stays under 300 lines.
- [x] Add one empty module per new capability, so that later milestones edit
      separate files.
- [x] Update the smoke test for the new configuration. The crate README
      text for it moves to Milestone 14.
- [x] Run the targeted tests and the early check.

Milestone completed after the orchestrator checked the routes, the
redaction, and the stubs. Evidence: the M2 session report.

## Milestone 3: Typed port credential

Depends on: 1

- [x] Replace the header-only `PortIngressCredential` with a typed header or
      cookie credential. Keep the value redacted in `Debug`.
- [x] Move the E2B adapter, its unit test, the live E2B probes, and the
      interface tests to the header kind. Delete the old accessors.
- [x] Run the targeted tests and the early check.

Milestone completed after the orchestrator checked the API, the cookie
merge, and the E2B move. Evidence: the M3 session report.

## Milestone 4: Boat access gate and state map

Depends on: 2

- [x] Parse both lifetime labels. An unknown or malformed label counts as
      one-shot.
- [x] Map every Boat state, stop status, expired data, and `snapshots` value
      to the shared states. A conflict maps to `Failed`.
- [x] Add the access gate: read the sandbox, refuse a stopped sandbox with a
      typed state error, and send `PATCH ttlSeconds` only for a running
      `IdleAutoPause` sandbox.
- [x] Apply the gate to processes and files, with the stream deadline rule.
      Count the gate's time in the call budget.
- [x] Add fake-server tests, including the one-shot paths that must not
      change.
- [x] Run the targeted tests and the early check.

Milestone completed after the orchestrator checked the state map against
the old one-shot map and the unchanged one-shot labels. Implementor calls:
the gate returns `SandboxStateConflict`, and an active stop maps to
`Destroying`. Evidence: the M4 session report.

## Milestone 5: Boat port ingress

Depends on: 3, 4

- [x] Implement `SandboxPortIngress` with the refused ports, port 0, the
      one-shot refusal, the subdomain check, the URL cross-check, and the
      cookie credential.
- [x] Map Boat's errors, including the 51st port.
- [x] Add an independent shared ingress probe in a new file.
- [x] Add fake-server tests: idempotent repeat, each refusal before any
      request, a null or malformed subdomain, a mismatched URL, a missing
      token, a redirect, and no secret in errors or `Debug`.
- [x] Run the targeted tests and the early check.

Milestone completed after the orchestrator read the ingress code and its
tests. Implementor call: Boat HTTP 400 on `/host` maps to `InvalidPort`,
because Boat documents a generic 400 for host refusals. A live check must
confirm the 51st-port answer. Evidence: the M5 session report.

## Milestone 6: Boat resumable lifecycle

Depends on: 4

- [x] Accept `IdleAutoPause` in create validation, with `snapshots: true`,
      the idle timeout, and the lifetime label. Keep one-shot creates as
      they are.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] After an `IdleAutoPause` create, read the sandbox and require
      `snapshots: true`. A mismatch is delivery-ambiguous.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Check the lifetime and `snapshots` in recovery.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Implement pause with the preconditions, no `force`, and bounded polling.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Implement resume with `noEnv: true` and the idle timeout, bounded
      polling, and the refusal mapping (`sandbox_stopping`,
      `snapshot_data_expired`, start refusals). On a one-shot sandbox, resume
      only verifies a running sandbox and pause refuses.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Add an independent shared resumable probe in a new file.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Add fake-server tests for create, recovery, pause, resume, every
      refusal, and the paths that must not send `force`, `PATCH`, or
      `/resume`.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Run the targeted tests and the early check.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.

## Milestone 7: Boat terminal helpers

Depends on: 2

Write the trusted Python helpers and prove them on real files and real
accounts.

- [x] Add the supervisor: no-follow root storage, initialized before the
      first identity read, a versioned strict identity record with the boot
      ID, the transcript recorder with its exact byte cap, a PTY of 120 by 40
      with fixed `LANG`, `LC_ALL`, and `TERM`, Boat's `handoff`, a fresh
      environment, and a root-owned control socket.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Add the input helper: select by the record, the start time, and the
      boot ID, send the bytes, print the exact acknowledgment, and remove the
      input file after delivery or failure.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Add the identity-read, close, and restored-cleanup helpers. Restored
      cleanup also stops `sandbox-drive-*` helpers, unmounts `/drives/me`,
      and removes `/tmp/sandbox-drive`, as E2B does.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Add real-UID tests for groups, no new privileges, the environment,
      symlinks, the byte cap, and identity conflicts.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Run the targeted tests and the early check.
      Branch: `calummoore/boat-parity-terminals-b25n`.

Milestone completed after the orchestrator checked each helper against the
terminal contract, one fix round for restored cleanup, and the complete
gate. Evidence: `.context/boat-parity/reports/m7-implementor-round1.md`.

## Milestone 8: Boat terminal capability

Depends on: 4, 7

- [x] Implement create, recovery, inspection, bounded output reads, input,
      close, and restored cleanup with the contract's identity rules, the
      3 second termination reserve, and the 10 second identity-read limit.
      A record is always required.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Handle a terminal after a resume: `Ready` when the same machine kept
      it, `Exited` with its transcript when it did not.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Add an independent shared terminal probe in a new file.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Add fake-server tests for each operation and failure.
      Branch: `calummoore/boat-parity-terminals-b25n`.
- [x] Run the targeted tests and the early check.
      Branch: `calummoore/boat-parity-terminals-b25n`.

Milestone completed after the orchestrator checked the runtime path, the
identity and input mapping, and the complete gate. Evidence:
`.context/boat-parity/reports/m8-implementor.md`.

## Milestone 9: Boat image staging and setup

Depends on: 6

- [x] Add the platform-owner check, early file validation, the
      capture-enabled check, and the `holdsCreatorLogins` check.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Stage files and run setup and ordered verification as the workload
      through non-login shells. Keep E2B's retained-source error rules.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Add fake-server and real-UID tests.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Run the targeted tests and the early check.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.

## Milestone 10: Boat image scrub and measurement

Depends on: 9

- [x] Stop the named helper processes with bounded escalation, check for
      credentials, remove `ASCII_TOKEN` from the controller's startup files,
      stop workload processes, and remove completed staging only.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Clean caches without following symlinks, and measure the size as root
      with no partial total.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Add fake-server and real-UID tests.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.
- [x] Run the targeted tests and the early check.
      Branch: `calummoore/boat-parity-lifecycle-and-images-sdai`.

## Milestone 11: Boat screens

Depends on: 4, 5

- [x] Implement ensure and capability discovery through the trusted runtime.
- [x] Implement resize under the supervisor with the exact acknowledgment
      and the three proven outcomes.
- [x] Add an independent shared screen probe in a new file.
- [x] Add fake-server tests for ensure, capabilities, resize, and every
      unconfirmed outcome.
- [x] Run the targeted tests and the early check.

Milestone completed after the orchestrator read the resize supervisor and
its launch. Implementor call: both deadline modes use the same proof rule
and reserve three seconds for cleanup. Evidence: the M11 session report.

## Milestone 12: Complete harness on the fake server

Depends on: 5, 6, 8, 10, 11

- [x] Run `exercise_backend` against the Boat fake server.
- [x] Share the pause and resume transition checks of the resumable probe
      with the complete harness, so that both inspect the sandbox after each
      transition. Review item 6 of PR #19, wider fix.
- [x] Run the targeted tests and the early check.

Milestone completed after the orchestrator checked the shared transition
verifier and the test doubles. Orchestrator call, 29 November 2026: the E2B
harness test double (test-only) now reports the state after pause and resume;
no E2B adapter code changed. Evidence: the M12 session report.

## Milestone 13: Live Boat tests

Depends on: 12

Orchestrator call, 29 November 2026: the live tests for ingress, stop and
resume, images, and screens start before Milestone 12, because they need no
complete harness. The terminal live test follows Milestone 8.

Part 1, 29 November 2026: live tests for ingress, stop and resume, image
preparation, and screens are on the branch. Ingress, stop and resume, and
image preparation passed against real Boat; screens skipped without a
screen-capable saved snapshot. A resume on a new machine type has no public
adapter API, so it has no test. Evidence: `.context/boat-parity/live-tests-run1.md`.

- [x] Add the `live-boat` feature and ignored tests for ingress, stop and
      resume, a resume on a new machine type, terminals, and image
      preparation. Add a screen test that runs only when an environment
      variable names a screen-capable saved snapshot. Every live client
      follows no redirect. Every test cleans up what it creates.
- [x] Run them with `boat_read_write`, with small sandboxes and short
      lifetimes. Save the results in `.context/boat-parity/`.

Part 2, 29 November 2026: the live terminal test and the shared terminal
probe passed against real Boat. Screens stay unrun live, because no
screen-capable saved snapshot exists; the test runs when
`BOAT_SCREEN_SNAPSHOT` is set.

## Milestone 14: Capability docs alignment

Depends on: 13

- [x] Make `docs/boat-adapter.md`, `crates/sandbox-boat/README.md`, and the
      capability text of `README.md` state the same rule. Remove the status
      lines of built behaviour.
- [x] Document the Boat conventions value in the crate README.
- [x] Check them against each other and the code.

Milestone completed after the orchestrator checked the doc and code
disagreements and the link check. Orchestrator calls, 29 November 2026: the
runtime doc states that leftover input staging can reach a saved snapshot
until the follow-up fix, and the 4 MiB terminal input limit stays described
as the current Boat limit until the user decides. Evidence: the M14 subagent
report.

## Milestone 16: Shared terminal input limit

Depends on: 8

- [x] Add the shared terminal input constant (4 MiB) to `sandbox-interface`
      and state it in "Terminal Bounds And Storage" of
      `docs/sandbox-terminal-screen-contract.md` (Decision 11).
- [x] Boat checks the shared constant in place of its own limit. Keep a
      compile-time check that it fits one protected chunk.
- [x] E2B refuses larger input with `InputTooLarge { limit }` before
      provider access, with a test.
- [x] Update `docs/boat-runtime.md` and `crates/sandbox-boat/README.md`.
      Delete `plans/follow-ups/boat-terminal-input-limit-lacks-requirement.md`
      and its Related lines in other items.

## Milestone 17: Terminal capture outcome

Depends on: 8

- [x] Add the capture-outcome entry, its completion after the final
      transcript fsync, and the failed-capture report of the identity helper
      (Decision 10).
- [x] Map the failed-capture report to `TerminalState::Failed` in the Boat
      adapter, for inspection, output reads, and input.
- [x] Add a real-UID test that forces a transcript write failure and expects
      the failed report, and tests that a normal close and a shell exit
      report `exited`.
- [x] Add one sentence to `docs/sandbox-terminal-screen-contract.md` and the
      mechanism to `docs/boat-runtime.md`. Delete
      `plans/follow-ups/boat-terminal-close-hides-capture-failure.md` and its
      Related lines in other items.

## Milestone 18: Recorder drain and completion result

Depends on: 17

- [x] After a natural shell exit with no close request, the recorder does
      not count time blocked on the transcript pipe against its stop window
      (option A of `plans/follow-ups/boat-shell-exit-drain-drops-output.md`).
- [x] The recorder sends a private completion result, and the supervisor
      marks the capture complete only with that result and a successful
      transcript sync, with the end condition of option C of
      `plans/follow-ups/boat-recorder-error-marks-capture-complete.md`.
- [x] Real-UID tests for each case, docs in `docs/boat-runtime.md`, and
      delete both follow-up items and their Related lines.

## Milestone 15: Verification, commit, review, and pull request

Depends on: 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 18

- [x] Run the targeted tests and `cargo xtask check`.
- [x] Commit with Conventional Commits and push the branch.
- [x] Review the complete diff against `origin/main` with the
      `implementation-review` skill after the push. Report the findings,
      then apply the fix rule: fix the `fix now` findings, record follow-up
      items under `plans/follow-ups/` for the rest, re-review once, and
      report.
- [x] Record the inherited-policy follow-up item.
- [ ] Review Milestones 16 and 17 with the `implementation-review` skill
      after their push. Both fix rounds are used, so confirmed `fix now`
      findings become follow-up items, and a critical finding goes to the
      user.
- [ ] Delete this plan when the `plans` skill says, under "Deleting the
      plan".
- [ ] Open the pull request into `main`. Its description gives the decisions
      and the design calls of this plan with their dates, a permalink to this
      plan, and the follow-up items that the change adds. Watch CI.
