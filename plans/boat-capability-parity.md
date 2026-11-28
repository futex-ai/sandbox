# Boat Capability Parity

Status: Active. The owner approved this plan on 28 November 2026. On branch
`calummoore/boat-adapter-capability-parity-v3l7`, no
pull request yet. The pull request that completes the work deletes this plan,
as the `plans` skill says.

## Summary

The Boat adapter (`crates/sandbox-boat`) implements lifecycle, saved
snapshots, processes, files, and account capacity. The E2B adapter also
implements resumable lifecycle, image preparation, terminals, port ingress,
and screens. This change brings Boat to the E2B set wherever Boat's public API
allows it. Each gap that stays gets a real Boat reason in the docs.

After this change, Boat implements port ingress, resumable lifecycle with a
disk-only resume, image preparation, terminals, and screens. The remaining
gaps are the egress allowlist, a pause that keeps memory, process stdin, and
a terminal resize. Each has a Boat reason below.

Evidence: Boat's OpenAPI file and doc pages, checked on 26 November 2026 and
again on 28 November 2026, and live calls with the owner's key. The notes are
in `.context/boat-parity/`.

Contract owners:

- [Sandbox contract](../docs/sandbox-contract.md).
- [Terminals and screens](../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../docs/sandbox-image-contract.md).
- [Capability conformance](../docs/sandbox-conformance.md).
- [Boat adapter](../docs/boat-adapter.md).
- The [Boat crate README](../crates/sandbox-boat/README.md).
- The [interface crate README](../crates/sandbox-interface/README.md).

Replaced ways:

- A header-only `PortIngressCredential` (`new(header_name, header_value)`,
  `header_name()`, `header_value()`) becomes a typed credential with a header
  kind and a cookie kind. Consumers: `crates/sandbox-e2b/src/backend/port_ingress.rs`,
  its unit test, the live E2B ingress and screen probes, the interface tests,
  and the interface README. Moved and deleted in Milestone 2.

## Decisions

The owner answered each item on the date given. The brainstorm report with
every option and its evidence is `.context/boat-parity/brainstorm-report.md`.

1. **Egress allowlist, 27 November 2026: A, keep the gap.** Boat keeps
   rejecting `Allowlist` before dispatch. A Boat create can set a network
   policy only with the `network.write` action, which only Boat's `admin`
   preset holds. The adapter must not need account administration. Rejected:
   B, a policy for each request with an admin key. C, Boat environments
   owned by the deployment. D, an in-sandbox firewall. Reason: egress is an
   admin setting, not a request for each sandbox. No consumer passes anything
   but `Open` today.
2. **Domain and wildcard entries, 27 November 2026: closed by item 1.** No
   domain or wildcard support.
3. **Adapter configuration, 27 November 2026.** No key kinds and no mapping
   from scope to capability. The adapter keeps one key that holds the actions
   of its exposed capabilities.
4. **Resumable lifecycle, 28 November 2026: B, disk-only stop and resume.**
   An `IdleAutoPause` create sends `snapshots: true`. It keeps `noEnv: true`
   and `monitoring: false`. Pause is `POST /stop`, and resume is
   `POST /resume`. Memory, processes, terminals, `/tmp`, and desktop programs
   do not survive. Rejected: A, one-shot only. C, a typed resume fidelity in
   the interface. This changes the decision in force from
   `plans/sandbox-capabilities-and-boat.md` for `IdleAutoPause` creates only.
   One-shot creates keep `snapshots: false`.
5. **Port credential, 28 November 2026: B, typed cookie credential.**
   `PortIngressCredential` gets a cookie kind. E2B keeps the header kind.
   Rejected: A, a `Cookie` header with a merge rule for consumers.
6. **Boat's own ports, 28 November 2026: B, refuse them.** Port ingress
   refuses Boat's documented ports before the provider call: 22, 6080, 8090,
   8911, and 47984 to 48010. Rejected: A, every port. C, only configured ports.
7. **Terminals, 28 November 2026: A, a trusted supervisor over HTTPS.** A
   trusted root supervisor, started as a detached Boat command, owns the PTY,
   the transcript, and the identity record. Input goes through a protected
   upload and a trusted helper. Rejected: B, the same supervisor over SSH.
   The HTTPS-only decision stays.
8. **Image sources, 28 November 2026: B, capture follows the resumable
   lifetime.** Image sources are `IdleAutoPause` sandboxes, so they are
   capture-enabled through item 4. Rejected: A, only a source that the caller
   owns. C, a profile flag. D, a typed capture field.
9. **Live checks, 28 November 2026: C.** The owner added the secret
   `boat_read_write`. The orchestrator runs bounded live checks with it.
   The branch also adds ignored tests behind a `live-boat` feature.

## Design

### Design calls

The orchestrator made these calls on 28 November 2026 unless a date says
otherwise. Each follows from a requirement in force or from a decision above.

- Item 6, 28 November 2026: no code for inherited Boat policies. Boat now
  keeps hosted ports and the desktop working in every outbound mode. A Boat
  environment or saved-snapshot policy is a rule that the deployment owns,
  and `Open` does not weaken it. The docs say so.
- Ingress never sends `public: true`, because a public URL has no token.
- Ingress builds the upstream host from the validated routing domain in
  configuration (default `on.boat.dev`) and the checked `subdomain` from
  `GET /sandboxes/{id}`. It keeps only the `_token` value of the returned URL.
  A response is not a routing authority.
- Ingress takes `localhost` from validated configuration, default `false`.
- Ingress serves one-shot sandboxes, because `/host` does not move Boat's
  auto-stop deadline. The live check confirms it.
- Ingress keeps the URL and the token out of `Debug`, as `PortIngress` does.
- `IdleAutoPause` takes its idle timeout from validated Boat configuration.
  Create sends it as `ttlSeconds`. Each adapter access to a running
  `IdleAutoPause` sandbox moves the deadline with `PATCH ttlSeconds`. A
  one-shot sandbox never gets that call.
- A stopped `IdleAutoPause` sandbox maps to `Paused`. Process, file, terminal,
  ingress, and screen calls on it return a typed state error. Only
  `resume_sandbox` starts it again.
- Resume sends `noEnv: true` and the idle timeout. Recovery and inspection
  verify that the sandbox has `snapshots: true` for `IdleAutoPause` and
  `snapshots: false` for one-shot.
- Terminals use a Boat copy of E2B's transcript and identity logic. Sharing
  it through `sandbox-runtime-assets` would change the E2B crate.
- The image scrub copies every E2B step, including the stop of named helper
  processes and the credential checks. It also removes the adapter's staging
  before the size measurement.
- Screens use the E2B design: a template helper at a configured path, run as
  the workload from a screen-capable saved snapshot, and reached through port
  ingress. Every resize runs under the trusted supervisor with the three
  proven outcomes from E2B. Boat's built-in desktop runs as the controller
  account, so the adapter does not use it.
- New deployment values come from one validated Boat conventions value: the
  routing domain, the ingress `localhost` default, the idle timeout, the
  terminal tag prefix, the screen-helper path, and the image process names.
- The shared conformance probes get independent ingress, resumable, and
  terminal probes, and the image probe gets a lifetime and a source option,
  because Boat does not run the complete harness.
- Process stdin does not change. No trait has stdin, and Boat's exec API has
  none.

### Remaining gaps and their Boat reasons

| Gap | Boat reason |
| --- | --- |
| Egress allowlist | Only the admin-preset `network.write` action can set a policy. The adapter needs no account administration. |
| Pause that keeps memory | Boat has no pause. A stop removes the machine. A resume within 10 minutes can keep memory, but Boat says "Do not count on it". |
| Process stdin | Boat's exec request has no stdin field, and attach is output only. |
| Terminal resize and live stream | The shared terminal trait has neither, and Boat's exec has no PTY. |

## Milestone 1: Documentation and contract

Depends on: none

State the requirements and the decisions before the code changes. The docs
implementor writes this milestone.

- [ ] Correct the stale egress text in `docs/boat-adapter.md`,
      `crates/sandbox-boat/README.md`, and the `BoatProfile` comment in
      `crates/sandbox-boat/src/config.rs`. Give the `network.write` reason and
      the rule for inherited Boat policies.
- [ ] Add the typed cookie credential to the port-ingress rule in
      `docs/sandbox-contract.md` and the interface README.
- [ ] Add the Boat sections for port ingress, resumable lifecycle, terminals,
      image preparation, and screens to `docs/boat-adapter.md`. Replace the
      "outside this adapter's supported capabilities" paragraph with the
      remaining gaps and their reasons.
- [ ] Update `docs/sandbox-conformance.md` for the independent probes.
- [ ] Check the local links and the Markdown.

## Milestone 2: Typed port credential and Boat port ingress

Depends on: 1

Add the cookie kind to the shared credential, move every consumer, and
implement `SandboxPortIngress` for Boat.

- [ ] Replace the header-only `PortIngressCredential` with a typed header or
      cookie credential. Keep the value redacted in `Debug`.
- [ ] Move the E2B adapter, its tests, and the live E2B probes to the header
      kind. Delete the old accessors.
- [ ] Add the Boat conventions value with the routing domain and the
      `localhost` default, with validation.
- [ ] Add the Boat control calls for `POST /host` and the subdomain read.
- [ ] Implement Boat port ingress with the refused-port list and port 0.
- [ ] Add an independent shared ingress probe.
- [ ] Add fake-server tests: the URL and cookie mapping, idempotent repeat,
      refused ports before any request, a missing or malformed token, a
      redirect, and no secret in errors or `Debug`.
- [ ] Run the targeted tests and the early check.

## Milestone 3: Boat resumable lifecycle

Depends on: 1

Accept `IdleAutoPause`, and implement `SandboxResumableLifecycle` with a
disk-only stop and resume.

- [ ] Add the validated idle timeout to the Boat conventions value.
- [ ] Accept `IdleAutoPause` in create validation. Send `snapshots: true` and
      the idle timeout for it. Keep one-shot creates unchanged.
- [ ] Record the lifetime in labels, and check it with `snapshots` in recovery
      and inspection.
- [ ] Implement pause with `POST /stop` and bounded polling until stopped.
- [ ] Implement resume with `POST /resume` and bounded polling until ready.
- [ ] Map Boat's stopped state to `Paused` and return a typed state error from
      runtime calls on a stopped sandbox.
- [ ] Move the deadline with `PATCH ttlSeconds` on each runtime access to a
      running `IdleAutoPause` sandbox. Never on a one-shot sandbox.
- [ ] Add an independent shared resumable probe.
- [ ] Add fake-server tests for create, recovery, pause, resume, state
      errors, the deadline refresh, and the one-shot paths that must not
      change.
- [ ] Run the targeted tests and the early check.

## Milestone 4: Boat terminals

Depends on: 1

Implement `SandboxTerminals` with a trusted root supervisor over the HTTPS
transport.

- [ ] Add the terminal tag prefix to the Boat conventions value.
- [ ] Add the trusted supervisor helper: a no-follow root storage directory,
      the identity record, the transcript recorder with its exact byte cap,
      the workload drop, and a root-owned control socket.
- [ ] Add the trusted input helper: select by the identity record and the
      supervisor start time, send the uploaded bytes, and print the exact
      acknowledgment.
- [ ] Implement create, recovery, inspection, bounded output reads, input,
      close, and restored cleanup with the contract's identity rules.
- [ ] Add an independent shared terminal probe.
- [ ] Add real-UID helper tests in `tests/trusted_runtime/` and fake-server
      tests in `tests/boat_control/`.
- [ ] Run the targeted tests and the early check.

## Milestone 5: Boat image preparation

Depends on: 3

Implement `SandboxImagePreparation` on a capture-enabled `IdleAutoPause`
source.

- [ ] Add the image process names to the Boat conventions value.
- [ ] Check that the source is capture-enabled and holds no creator logins.
- [ ] Stage files, run setup and ordered verification as the workload through
      non-login shells, scrub, clean caches without following symlinks, and
      measure the size through a trusted helper.
- [ ] Let the shared image probe take the lifetime and the source.
- [ ] Add fake-server tests and real-UID helper tests for each phase and
      failure.
- [ ] Run the targeted tests and the early check.

## Milestone 6: Boat screens

Depends on: 2

Implement `SandboxScreens` with the configured screen helper.

- [ ] Add the screen-helper path to the Boat conventions value.
- [ ] Implement ensure and capability discovery through the trusted runtime.
- [ ] Implement resize under the supervisor with the exact acknowledgment
      and the three proven outcomes.
- [ ] Add fake-server tests for ensure, capabilities, resize, and every
      unconfirmed outcome.
- [ ] Run the targeted tests and the early check.

## Milestone 7: Live Boat tests

Depends on: 2, 3, 4, 5, 6

Add ignored tests behind a `live-boat` feature, and run them once with the
owner's key.

- [ ] Add the `live-boat` feature and ignored tests for ingress, resume,
      terminals, image preparation, and each fake-server assumption that a
      live call can check. Every test cleans up what it creates.
- [ ] Run them with `boat_read_write`, within a cost limit of small
      sandboxes and short lifetimes. Save the results in `.context/`.

## Milestone 8: Capability docs alignment

Depends on: 2, 3, 4, 5, 6, 7

Make `docs/boat-adapter.md`, `crates/sandbox-boat/README.md`, and the
capability text of `README.md` state the same rule.

- [ ] Update the three docs for the implemented behaviour and the remaining
      gaps.
- [ ] Check them against each other and the code.

## Milestone 9: Verification, commit, review, and pull request

Depends on: 1, 2, 3, 4, 5, 6, 7, 8

- [ ] Run the targeted tests and `cargo xtask check`.
- [ ] Commit with Conventional Commits and push the branch.
- [ ] Review the complete diff against `origin/main` with the
      `implementation-review` skill after the push. Report the findings,
      then apply the fix rule: fix the `fix now` findings, record follow-up
      items under `plans/follow-ups/` for the rest, re-review once, and
      report.
- [ ] Delete this plan when the `plans` skill says, under "Deleting the
      plan".
- [ ] Open the pull request into `main`. Its description gives the decisions
      and the design calls of this plan with their dates, a permalink to this
      plan, and the follow-up items that the change adds. Watch CI.
