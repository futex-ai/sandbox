# Agent37 Adapter

Status: Active. On branch `calummoore/agent37-sandbox-provider-jnf8`, no pull
request yet. The pull request that completes the work deletes this plan, as
the `plans` skill says.

Add Agent37 Cloud (<https://www.agent37.com/docs/>) as a sandbox provider. A
new adapter crate, `crates/sandbox-agent37`, implements each
`sandbox-interface` capability that the Agent37 API can support safely, beside
`sandbox-e2b` and `sandbox-boat`. Its doc, `docs/agent37-adapter.md`, gives the
Agent37 reason for each gap and lists every difference from E2B and Boat.
Caller work runs as a restricted workload account through trusted helpers.
One pull request into `main` delivers every milestone.

This change does not change the `sandbox-interface` traits or types, the E2B
or Boat files, the InstaBox files, or `crates/sandbox-runtime-assets`. A
capability that needs an interface change stays a documented gap with a
follow-up item. No Agent37 credential exists, so nothing runs against the live
API before the merge. Live tests exist behind `live-agent37` and `#[ignore]`.

Working mode, set by Cal on 2 December 2026: Cal does not answer decisions or
review findings for this work. The orchestrator decides each open question
with the safest option that keeps the shared contract, and records it below as
"Decided by the orchestrator" with the reason. The orchestrator fixes every
High and Medium review finding, fixes a Low finding when it is cheap, and
records the rest under `plans/follow-ups/`.

Contract owners:

- [Sandbox contract](../docs/sandbox-contract.md) and the pages that it links.
- The Agent37 adapter doc, `docs/agent37-adapter.md`, new in Milestone 1.
- The Agent37 crate README, `crates/sandbox-agent37/README.md`, new in
  Milestone 1.
- The [workspace README](../README.md) and [`AGENTS.md`](../AGENTS.md).

## Evidence

- API check of 2 December 2026, docs only: `.context/agent37-adapter/api-check.md`.
  The raw pages are in `.context/agent37-adapter/docs-raw/`.
- Brainstorm: `.context/agent37-adapter/brainstorm.md`.
- Options check: `.context/agent37-adapter/options-check.md`.

## Decisions

Cal decided these before the work, in the parent workspace:

- **Egress.** Support `SandboxNetworkPolicy::Open` only. Reject `Allowlist`
  before dispatch with `UnsupportedNetworkPolicy`. Do not use Agent37's
  `network` field. The doc notes that the field exists.
- **Keys.** The adapter takes one API key. It has no key kinds and no map from
  key scope to capability.

Decided by the orchestrator on 2 December 2026. The brainstorm item numbers
are kept in brackets.

1. **Capability map [item 1].** Implement lifecycle, resumable lifecycle,
   saved snapshots, image preparation, processes, files, terminals, port
   ingress, and screens. The gaps are account capacity (decision 4), the
   egress allowlist (Cal), a pause that is sure to keep memory, and a
   provider deadline that deletes a one-shot instance at its deadline
   (decision 3). Alternatives: a control-plane-only adapter,
   which breaks the goal, because Agent37 can support the runtime
   capabilities; and an exec-only runtime without trusted helpers, which
   fails the process and file contracts. Reason: each implemented capability
   can meet its contract through exec and trusted helpers.
2. **Trusted helper source [items 2 and 5; options check H].** Copy only
   the `trusted_runtime` module of InstaBox commit `0a409dd` (branch
   `calummoore/instabox-shared-helpers-and-fixes-n11o`,
   `crates/sandbox-runtime-assets/src/trusted_runtime/` and its tests) into
   `crates/sandbox-agent37/src/trusted_runtime/`. Take the atomic writer and
   reconciler from `sandbox-runtime-assets` on `main`, where they are
   identical. Edit no copied file. Put all Agent37 code in separate modules.
   Save a byte comparison of the copy under `.context/agent37-adapter/`. A
   review finding in copied code becomes a follow-up item against the shared
   crate, unless Agent37 use makes it worse, in which case the fix goes into
   an Agent37 wrapper. Record the open follow-up items that the copied files
   inherit. A follow-up item replaces the copy with `sandbox-runtime-assets`
   when the shared helpers reach `main`. Alternatives: wait for the shared
   helpers on `main` (B and D), which blocks this pull request for an unknown
   time; stack on the InstaBox branch (A), which puts InstaBox changes in this
   pull request; a pinned git dependency on `0a409dd` (G), which adds a
   second crate with the same name and breaks when that commit is rebased;
   copy Boat's `main` helpers, which carry three known High defects; new
   helpers or a static helper binary (C, D of item 2), with no review
   history. Reason: one pull request on `main`, no Boat or InstaBox file
   change, the High fixes included, and a later swap to the shared crate
   stays mechanical.
3. **One-shot lifetime [item 4].** Support `OneShot` with an adapter
   deadline, a watchdog, and a provider net (option D). The maximum lifetime
   is 86,400 s; a longer one fails before dispatch with `InvalidSeconds`. The
   deadline is the instance's `created` time plus `max_lifetime`, both from
   Agent37 and the metadata. Create sends `auto_sleep: true`,
   `idle_timeout_seconds` equal to the larger of 300 and the lifetime, and
   `auto_delete_seconds: 3600`. So the instance cannot sleep before its
   deadline. Every embed link of a one-shot sandbox expires by the deadline,
   because an open link could keep an abandoned instance awake. Each trusted
   bootstrap starts a root watchdog that ends
   every workload process at the deadline. After the deadline the adapter
   refuses every runtime call before any exec, inspection reports
   `Destroying`, and nothing the adapter sends counts as activity. Agent37
   then sleeps the abandoned instance within one idle timeout of its last
   activity and deletes it about one to two hours later. Pause on a one-shot
   sandbox fails before any mutation. Resume only verifies a running one. A
   sleeping one-shot sandbox is never woken. Alternatives: refuse `OneShot`
   (A), which also blocks the shared resumable probe, because that probe
   creates a one-shot sandbox; an adapter deadline only (B), which bills an
   abandoned sandbox without limit; B plus the watchdog (C), which still
   bills compute without limit. Reason: D is the only option that ends the
   workload at the deadline and the instance without the adapter process. The
   doc states the gap: Agent37 deletes the instance after the deadline, not
   at it, and an abandoned instance can bill compute for up to one more
   lifetime. A follow-up item describes the shared contract rule for
   adapter-built deadlines (options check E). This pull request does not
   change `docs/sandbox-contract.md`, because the scope does not name it.
4. **Account capacity [item 7].** Leave `SandboxAccountCapacity` out.
   Alternatives: a rounded hourly price, which invents a price; a deployment
   price table, which still cannot hold the exact rate. Reason: Agent37
   publishes monthly rates and meters per minute at the monthly rate divided
   by 730 hours. The shared `ExactDecimal` hourly price cannot hold that rate,
   and `SandboxPriceUnit` has no monthly unit. A follow-up item describes the
   interface change.
5. **Size selection [sub-question 11].** A provider size name is one exact
   Agent37 shape: `2x4`, `4x8`, `4x16`, `4x32`, and `8x64` (vCPU x GB of
   memory), with disk from the profile. `8x64` is valid only for the `vm` and
   `performance` types. A resource request maps to the smallest shape whose
   vCPU, memory, and disk range meet every requested amount, and fails before
   dispatch with `UnsupportedSizeSelection` when no shape does. Agent37's
   silent cut of extra vCPU therefore never runs. After create, the adapter
   checks that the returned `resources` match the requested shape and disk. A
   mismatch is delivery-ambiguous. Recovery adopts that instance as `Failed`,
   so that the caller tracks and destroys it (options check D).
6. **Instance type and template [sub-question 3].** Each profile names a
   workspace template, a `type` (`default`, `vm`, or `performance`), a
   `region` (`us`, `eu`, or `ap-south`), a disk size, and a `mount_path`.
   Configuration rejects `default` outside `us`. The neutral default type is
   `default` and the neutral region is `us`. Reason: the `default` type is a
   gVisor container with its own user-space kernel, so caller code does not
   reach the host kernel. `vm` costs 2.5 times the compute and is for
   profiles that need a screen or a kernel feature that gVisor lacks. The
   bootstrap refuses a workload account in the `docker` group, so caller code
   can use only rootless Docker.
7. **Platform services [item 3; options check B with F; review round 1].**
   Profiles must name a deployment-owned workspace template that runs no
   platform service, such as the `agent37-base` shell on port 7681. Each
   trusted bootstrap, and each port ingress call before its mint, runs a
   listener guard as root. It refuses runtime work while a TCP or UDP
   listener, or a listening or datagram Unix socket, abstract or pathname,
   belongs to an account other than the workload, also when the workload
   cannot reach it. The exceptions are a root-owned SSH listener on port
   22022 and an adapter terminal socket that each root holder proves through
   its descriptor of the private terminal directory. The bootstrap also runs
   self-checks that fail closed: the system calls that the helpers need under
   gVisor, the `/proc` permissions, the socket owner map with its check of
   ambiguous socket tables, and the managed-token override. Alternatives:
   stop the platform shell on `agent37-base` (A), which depends on unknown
   start logic; a network namespace per workload (C) or per sandbox (E), with
   unknown gVisor support; nested containers on `vm` (D). Reason: a template
   without the service removes the cause, and the guard fails closed if a
   service appears. A service that starts between two bootstraps is a
   residual risk that the doc names. Review round 1 on 2 December 2026
   (finding 101) replaced the earlier rule, which accepted a foreign pathname
   socket that the workload could not connect to through its recorded path.
   In a probe, a symlinked directory, `..`, a bind through `/proc/self/fd`, a
   rename, and a bind mount each hid a reachable socket behind that path.
   Rejected in that review: a second check of the resolved path, which closed
   two of the five forms; a proof of privacy from the socket file and its
   directory, which a forged socket-table row defeated in the probe. Cost:
   an operator's SSH agent socket, a template service with a private socket,
   or systemd on `vm` now stops runtime work.
8. **Controller account [item 2; options check I].** Every trusted helper
   command runs with `"user": "root"` on exec. The template's default user is
   a non-root controller account that needs no sudo, and a separate
   restricted workload account runs caller code. So no non-root account in
   the instance can reach root. The copied commands still run their
   `sudo -n env -i` prefix, which works when root runs it. Bootstrap refuses
   a root default user and a workload that can use sudo. Alternative: a
   controller with passwordless sudo, as on Boat, which gives one more
   account a path to root.
9. **Managed credentials [sub-question 4].** Every create sends `env` with an
   inert value for `AGENT37_MANAGED_TOKEN`, `AGENT37_STARTER_TOKEN`, and
   `OPENCLAW_STARTER_TOKEN`, and sends no `budget`, so the per-instance
   managed budget stays 0. Helpers and caller processes start with an empty
   environment. The workload account cannot read the controller home or
   another account's `/proc/<pid>/environ`. The doc does not describe a
   sandbox as free of credentials.
10. **Process transport [sub-question 5].** One detached trusted supervisor per
    run, started with `background: true`, writes bounded framed output to
    private storage. The adapter reads it through long-poll exec calls. Every
    exec call carries a unique `name`, so a resend after an uncertain answer
    returns the first run. A collected run uses the same transport and
    collects to completion, so the 512 KB middle cut of exec output never
    applies. The `command` string stays under 96 KiB, because Linux caps one
    argument at 128 KiB. A resend is safe only within 5 minutes after the run
    ends. Each answer's stdout stays below 512,000 bytes after base64 and
    framing. The adapter runs fewer than 48 commands at once on one instance.
    Background output goes to root-owned storage. A helper cache per instance
    (options check D) is a later performance change.
11. **File transfer [sub-question 6].** Uploads move in exec commands of at
    most 96 KiB, encoded input included. Downloads read chunks of at most
    256 KiB, so the base64 answer stays below the 512 KB output cap. The
    copied atomic writer and reconciler replace the file. The native
    `/v1/files` API is not used: it exists only on agent templates and runs
    with the reach of the key.
12. **Snapshots [sub-question 7].** A saved snapshot is a workspace template.
    Its name is a fixed prefix plus a digest of the deployment, the source
    instance, and the correlation name. Its `description` holds the source and
    the correlation. The provider reference is `<name>@1`. Creation checks
    that no template has the name before it dispatches once. Recovery reads
    the template by name, never resends, and adopts it only when its
    description matches and revision 1 exists. `saving` is in progress,
    `ready` is complete, and `failed` is a failed capture with its identity.
    Delete treats `404` as done. Review round 1 on 2 December 2026 added two
    rules. Finding 3: capture refuses a source whose live settings differ
    from its settings digest with `SandboxStateConflict { state: Failed }`,
    and it still accepts a one-shot source that sleeps or is stopped before
    its deadline. Finding 2: a template delete, like an instance destroy,
    completes on a `200` only when the answer names the requested resource
    and holds `deleted: true`. Review round 2 on 3 December 2026 (finding
    401) added: each control and exec answer, error objects and deletion
    answers included, and each helper reply except the supervisor event
    lines and the image command status of the copied helpers, must be a
    JSON object, so a positional JSON array never proves a deletion or a
    refusal. Rejected in that review: an object check in the deletion type
    only, which left the error and exec answers open.
13. **Image preparation [sub-question 8].** Use the shared phases on an
    `IdleAutoPause` source. Capture does not pause the source.
14. **Port ingress [item 6; options check A with F].** Mint an `embed: true`
    signed URL. The token is part of the host name, so the upstream carries
    no header or cookie credential. The adapter builds the host from the
    configured routing domain, the instance ID, the requested port, and the
    token. The token is the one value that the returned URL supplies, and it
    must be exactly 40 lowercase hexadecimal characters. This is a
    difference from the shared rule that a returned URL never chooses a host
    part, and the doc names it. The token appears in DNS queries, TLS SNI,
    and the `Host` header that the app sees. Before it mints a link, the
    adapter runs the listener guard and requires that a listener on the port,
    when one exists, belongs to the workload. The link lifetime comes from
    configuration and ends by a one-shot deadline. Ports 0, 22022, and 7681
    fail with `InvalidPort` before dispatch. The upstream stays out of
    `Debug` and errors. Alternatives: the `X-Agent37-Key` header, which hands
    out the workspace key; a query-token link, which the credential type
    cannot carry; a default link whose cookie name is found at run time (E),
    which depends on an undocumented name; a gateway outside the sandbox that
    holds the key (G), which needs a deployment service.
15. **Terminals and screens [sub-question 10].** Terminals use the copied
    terminal supervisor, started detached. Input up to 4 MiB is staged in
    exec chunks and delivered by the input helper. Screens follow the E2B
    design with a deployment screen template and the configured helper path.
    The `agent37-ubuntu` desktop is not used.
16. **Create recovery [sub-question 12; options check D; review round 1].**
    Create sends one `POST /v1/instances` with the deployment, owner,
    consumer, profile, lifetime, size, network policy, snapshot selection,
    operation, sandbox, and correlation values in `metadata`, with a
    version 1 digest of the create settings, and a create timeout long
    enough for a `vm` boot. Only `402 insufficient_balance`,
    `409 instance_limit_reached`, and `503 no_capacity` prove that nothing
    started. Every other answer after dispatch is delivery-ambiguous,
    including `401` and `403`, because the shared interface has no typed
    result for them, as on Boat. Recovery reads the full instance list with
    a bounded body. It builds the expected metadata from the original request
    only, reads no profile, and checks a size against the published shapes.
    It adopts exactly one candidate whose metadata holds exactly the request
    values and one version 1 settings digest. Live settings that differ from
    that digest make the adopted instance `Failed`. Zero matches stay in
    progress. Several matches or a conflicting identity fail closed. A
    different network policy returns `SandboxNetworkPolicyMismatch`. A list
    above the body bound is retryable `BackendUnavailable`, never zero
    matches. A fork that keeps the metadata of its source fails closed only
    while the source exists, so the doc tells operators to give a fork
    metadata without the configured prefix. Review round 1 on 2 December 2026
    (findings 1, 301, and 4) replaced a comparison with a create payload that
    recovery rebuilt from the current profile and idle timeout. That
    comparison returned `RecoveryConflict` after a deployment change.
    Rejected in that review: keep the profile lookup and leave only the
    digest out of the comparison, which still blocks recovery after a
    profile removal; pass the resolved settings back through the shared
    request, which changes `sandbox-interface`. A shared identity builder is
    the follow-up item `plans/follow-ups/shared-create-identity-builder.md`.
17. **Workspace location [sub-question 16; options check D].** The profile's
    `mount_path` defaults to `/workspace`, so caller data lives on the billed
    disk. A root bootstrap step makes the workload account own that mount.
    Review round 1 on 2 December 2026 (finding 102) added: configuration
    refuses `/tmp`, `/var/tmp`, and a direct child of either, because the
    image scrub removes workload-owned entries there, and the scrub's drive
    steps get the absent paths of restored cleanup. Rejected: an Agent37
    scrub entry that skips the workspace, which must copy the shared
    temporary-cleanup loop.
18. **Pause, resume, and wakes [sub-question 17].** Pause sends
    `POST /v1/instances/{id}/sleep`. Resume sends `POST /v1/instances/{id}/start`
    and waits, with a bound, for `running`. Agent37 may wake an
    `IdleAutoPause` instance on its own. A read-only exec on a sleeping
    instance fails with `SandboxStateConflict` after a state read, because an
    exec would wake it. The doc names the small race between the read and the
    exec. Review round 1 on 2 December 2026 (finding 104) added: the race
    covers each exec of a call, and a call that must not wake the instance
    stops on `503 wake_failed`, `503 wake_timeout`, and
    `400 invalid_request` instead of a resend. An earlier send that may have
    run keeps the exec uncertain. Review round 2 on 3 December 2026
    (findings 402 and 403, option D of each check) added: after such an
    answer, the call reads the instance once and returns the state that the
    map of the access read gives, with `BackendUnavailable` for `running`;
    the wake check of a call that may wake uses the same map; each later
    exec of the call, cleanup included, goes out only after a new read
    shows `running`; a blocked cleanup of a supervisor that may have started
    keeps its supervisor slot until 3 seconds after the process deadline.
    Rejected in that review: a stop of every later exec of the call, which
    leaves staging that no supervisor removes; a state guessed from the
    lifetime, which the answer cannot prove; a cleanup that the sandbox runs
    by itself, which changes the bootstrap path. A read before each resend
    of a no-wake call before the first refusal is the follow-up item
    `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`.
19. **Data retention [brainstorm design call 15].** The doc states that
    Agent37 keeps a named exec result, file chunks included, for 5 minutes,
    and keeps instance data in backup storage for 7 days after a delete.

20. **Restore type and region.** A restore from a saved snapshot still
    sends the profile `type`, `region`, `mount_path`, and disk. The restore
    paragraph of [Saved Snapshots](../docs/agent37-adapter.md#saved-snapshots)
    states which of these values Agent37 refuses, so a wrong snapshot
    creates no paid instance. That refusal is delivery-ambiguous, so
    recovery stays in progress until the caller's bound. Alternative: omit
    them, which creates an instance of a foreign type or region that bills
    until the caller destroys it. Review round 1 on 2 December 2026 (finding
    307) removed an earlier claim here that Agent37 answers `400` to any
    difference. Agent37 permits a larger disk, and its docs name no
    `mount_path` refusal.

## Milestone 1: Documentation

Depends on: none

Write the adapter doc and the crate README so that they state the requirements
and the decisions above for the milestones below.

- [x] Write `docs/agent37-adapter.md`: authentication and transport,
      creation and recovery, lifetimes, secrets and isolation, the template
      requirements, sizes, runtime, snapshots, ingress, terminals, screens,
      the gaps with their Agent37 reasons, and every difference from E2B and
      Boat.
- [x] Write `crates/sandbox-agent37/README.md` with the planned construction
      and the deployment conventions. Mark the capabilities that later
      milestones add.

## Milestone 2: Crate, configuration, transport, and lifecycle

Depends on: 1

Add the crate with configuration, the HTTPS clients for both planes, the fake
server, sizes, and the lifecycle capability.

- [x] Add `crates/sandbox-agent37` to the workspace with the `live-agent37`
      feature.
- [x] Add the configuration: key, origins, profiles, conventions, and
      validation, with redacted `Debug`.
- [x] Add the control client and the exec client: HTTPS only, no redirects,
      bounded bodies, both error envelopes.
- [x] Add size mapping and the post-create resource check.
- [x] Implement `SandboxLifecycle`: create, recovery, inspect, managed
      inventory, and destroy. Refuse `Allowlist` and a one-shot lifetime
      above 86,400 s before dispatch. Send the one-shot provider net and
      report `Destroying` after the deadline.
- [x] Add the fake server and run the lifecycle probe on it.
- [x] Add the crate to the smoke test.

## Milestone 3: Trusted runtime base and processes

Depends on: 2

- [x] Copy the shared helpers and codecs from InstaBox commit `0a409dd`, with
      the source commit in the README.
- [x] Add the exec transport: unique names, chunked upload, framed reads.
- [x] Add the bootstrap: the workload account, the listener guard, the
      controller and environment checks, and the one-shot watchdog.
- [x] Refuse runtime calls on a one-shot sandbox after its deadline.
- [x] Implement `SandboxProcesses`: collected, streaming, and read-only runs.
- [x] Run the process and streaming probes on the fake server, and the copied
      helper tests on real accounts.

## Milestone 4: Files

Depends on: 3

- [x] Implement `SandboxFiles` with chunked staging and the copied writer.
- [x] Run the file probe on the fake server.

## Milestone 5: Resumable lifecycle

Depends on: 2

- [x] Implement `SandboxResumableLifecycle` with sleep and start. Branch:
      `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`
- [x] Run the resumable probe on the fake server. Branch:
      `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`

## Milestone 6: Saved snapshots

Depends on: 2

- [x] Implement `SandboxSnapshots` on workspace templates. Branch:
      `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`
- [x] Support restore from a snapshot in create and recovery. Branch:
      `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`
- [x] Run the snapshot probes on the fake server. Branch:
      `calummoore/agent37-adapter-resumable-and-snapshots-1fzj`

## Milestone 7: Port ingress

Depends on: 3

- [x] Implement `SandboxPortIngress` with embed signed URLs. Branch:
      `calummoore/agent37-adapter-ingress-and-screens-nel9`
- [x] Run the ingress probe on the fake server. Branch:
      `calummoore/agent37-adapter-ingress-and-screens-nel9`

## Milestone 8: Terminals

Depends on: 3

- [x] Implement `SandboxTerminals` with the copied supervisor. Branch:
      `calummoore/agent37-adapter-terminals-hjqk`
- [x] Run the terminal probe on the fake server. Branch:
      `calummoore/agent37-adapter-terminals-hjqk`

## Milestone 9: Image preparation

Depends on: 4, 6

- [x] Implement `SandboxImagePreparation` with the copied image helpers.
- [x] Run the image probe on the fake server.

## Milestone 10: Screens

Depends on: 7

- [x] Implement `SandboxScreens` with the screen-helper path. Branch:
      `calummoore/agent37-adapter-ingress-and-screens-nel9`
- [x] Run the screen probe on the fake server. Branch:
      `calummoore/agent37-adapter-ingress-and-screens-nel9`

## Milestone 11: Live tests and shared files

Depends on: 2 to 10

- [x] Add the ignored live tests behind `live-agent37`.
- [x] Update `README.md` and `AGENTS.md` where they name the adapters and the
      live features.
- [x] Record the follow-up items of decisions 2, 3, and 4.
- [x] Run the one-shot and resumable probes on the fake server.
- [x] Run the complete conformance harness, `exercise_backend`, on the fake
      server, because the adapter implements all eight of its capabilities.

## Milestone 12: Verification, commit, review, and pull request

Depends on: every other milestone

- [x] Merge `main`, then run the targeted tests and `cargo xtask check`.
- [x] Commit with Conventional Commits and push the branch.
- [x] Review the complete diff against `origin/main` with the
      `implementation-review` skill after the push. Fix every High and Medium
      finding and each cheap Low finding. Record follow-up items under
      `plans/follow-ups/` for the rest. Re-review once, and report.
- [ ] Delete this plan when the `plans` skill says, under "Deleting the
      plan".
- [ ] Merge `main` again, then open the pull request. Its description gives
      the decisions with their dates, a permalink to this plan, and the
      follow-up items that the change adds.
