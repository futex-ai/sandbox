# InstaBox Adapter

Status: Active. On branch `calummoore/instabox-sandbox-provider-egfl`, no pull
request yet. The pull request that completes the work deletes this plan, as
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
say. It adds no egress allowlist unless item 8 says so.

Contract owners:

- [Sandbox contract](../docs/sandbox-contract.md) and the pages that it links.
- The InstaBox adapter doc, `docs/instabox-adapter.md`, new in Milestone 1.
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

## Open decisions

These items wait for Cal. Each one blocks only the milestones that its
**Related** line names. Items 6 to 10 are brainstorm items 3, 4, 6, 9, and 10
of `.context/instabox/brainstorm.md`. The options check of 1 December 2026
(`.context/instabox/options-check.md`) added options C and D to item 6, F to
item 7, D to item 8, C to item 9, and D to item 10. Item 11 is new from the
live check.

### 11. A desktop started later reaches running workloads

- **Severity:** High. **Likelihood:** Rare. **Effort:** Medium.
- **Source:** Implementation.
- **Category:** Security.
- **Location:** None.
- **Terms:**
  - **Drop helper:** the shared helper code that switches a new process from
    root to the workload account. It is `handoff` in
    `crates/sandbox-boat/src/trusted_runtime/helpers/common.py` today.
  - **Abstract socket:** a Linux local socket with a name but no file. Only a
    namespace or a security module can hide it.
- **Background:** Decision 3 refuses runtime work at each bootstrap while the
  built-in desktop runs. The live check showed that the desktop's X server
  has no auth and runs as the controller. Its socket `/tmp/.X11-unix/X1` is
  world-writable. A non-root account can open display `:1`, also through the
  abstract socket, and reach VNC on 127.0.0.1:5901 with no password. A key
  holder, an org member, or a dashboard user can start the desktop at any
  time. The drop helper changes only the user, the groups, and
  no-new-privileges, so the workload shares `/tmp` and the network with the
  controller.
- **Problem:** Any workload process that runs when someone starts the desktop
  can drive the controller's desktop and so reach sudo. This covers streams,
  terminal shells, and background processes that a collected run left
  behind. The bootstrap check runs too early to see a later start.
- **Impact if no action:** One desktop start can give a running workload
  root.
- **Root question:** How does the adapter keep a workload from acting as the
  controller through a controller service, such as the built-in desktop, that
  starts after the workload?
- **Options:**
  - **A.** Keep decision 3 only, and say in the doc that a desktop start
    gives running workloads root. Effort: Small.
  - **B.** At each bootstrap, also disable the built-in desktop as root: stop
    it, mask its units, and block its start path, for example with a
    root-owned X lock for display `:1`. Refuse work when the disable does not
    hold. A one-time live check must first show that `start` and `install`
    then fail. When a bootstrap finds the desktop already running, it
    refuses, as decision 3 says, and does not stop it, because a workload may
    already have used it. Its cost: it breaks a provider feature on adapter sandboxes,
    and it holds only while InstaBox keeps the start path that it blocks.
    Effort: Medium.
  - **C.** Default profiles to a template without the desktop, such as
    `universal`, and refuse a template whose desktop is installed. Its cost:
    the Free plan cannot create from `universal`. On `universal`, the SDK's
    desktop start installs and starts in one call. The refusal also refuses
    imported custom images, which are laid over `agent-browser`. Effort:
    Small.
  - **E.** A kernel fence at each drop to the workload: a mount namespace
    with a workload-only `/tmp`, a Landlock rule that blocks abstract sockets
    from outside the workload's process tree, and a root firewall rule for
    the reserved local ports 5901 and 6768. Its cost: the Landlock rule needs
    Linux 6.12 with Landlock on, which no check has shown on InstaBox, so E
    needs B or F as a fallback. Effort: Large.
  - **F.** One workload namespace set for each sandbox: the bootstrap creates
    a network namespace with outbound NAT and name resolution and a mount
    namespace with a workload-only `/tmp`. Each workload process joins both
    before the drop. Port ingress forwards each published port into the
    namespace. Loopback ports, abstract sockets, and `/tmp` sockets of the
    controller are then out of reach, whatever starts later. Its cost: new
    network code in each bootstrap, changes to ingress and screens, real-UID
    network tests, and one live check. Effort: Large.
- **Left out:**
  - D, a network namespace for each process. The options check found that it
    leaves the X socket file open and cuts port ingress. F completes it.
  - A firewall rule on port 5901 alone. The X socket stays open. E keeps it
    as one part.
  - A root watcher that reacts to a desktop start. Workload code can connect
    first.
  - Ending every background workload process after each call. Streams and
    terminals still run.
  - A request to InstaBox for X auth or a desktop switch. Nothing ships it
    today. It can run beside any option.
  - Removing the controller's sudo. The controller still holds the
    port-agent credential, and the trusted helpers lose their way to root.
- **Wider fix:** F. It holds whatever InstaBox or an operator starts later. B
  and C must know today's start path or template list.
- **Previous examples:** Boat does not use its built-in desktop, because it
  runs as the controller (`docs/boat-runtime.md`, Screens).
- **Related:** Decision 3: this item extends it. Milestone 8 waits for this
  answer. E or F would also change the shared helpers, ingress, and screens.
- **Recommendation:** B. The options check changed it from "B, with C as the
  default template". B is the cheapest option that protects running
  workloads, after its live check. F best protects the codebase.
- **Action:** ask the user, because B disables a provider feature and adds a
  refusal.

### 6. Terminals that meet the contract

- **Severity:** Medium. **Effort:** Large.
- **Source:** Design.
- **Category:** Docs or spec.
- **Location:** `crates/sandbox-interface/src/capability_terminals.rs`
- **Background:** The terminal contract needs a trusted transcript, an
  identity record before the shell, an exact input acknowledgment, and a
  workload shell. InstaBox's WebSocket terminal, SSH, and mosh log in as the
  controller and give no acknowledgment. The live check showed that a
  detached root process survives a normal, closed, or timed-out exec, and
  that exec stdin is byte-exact.
- **Problem:** No native InstaBox terminal meets the contract.
- **Impact if no action:** Consumers get no terminal, or a shell with root.
- **Root question:** How does a consumer get a terminal that meets the
  contract on InstaBox?
- **Options:**
  - **A.** One detached root supervisor for each terminal, started through
    exec, with staged input of every size, as on Boat. Each output long poll
    holds one exec slot. Effort: Large.
  - **B.** A resident root agent hosts every terminal. Decision 1 rejected a
    resident service, so B lives only if Cal reopens it. Effort: Large.
  - **C.** A, but input up to the stdin bound, a little under 768 KiB, goes
    inline as base64 in the input helper's stdin manifest. Larger input uses
    the staged upload. Common input is then never on disk before delivery.
    Its cost: a second input path with its tests. Effort: Large.
  - **D.** A, with all input inline, and `InputTooLarge` above the stdin
    bound. Its cost: a lower limit than the shared 4 MiB, so the terminal
    contract needs a provider exception. Effort: Large.
- **Left out:** The native WebSocket, SSH as the host, `tmux` or `script`, a
  contract change, and no terminals. Each fails the contract or the goal, or
  A is better on every point.
- **Wider fix:** None.
- **Previous examples:** Boat terminals in pull request #25. The follow-up
  `boat-unrun-attempt-staging-stays.md` shows the staging defect that C
  avoids for common input.
- **Related:** Decision 4: C is the kind of design that its option C asks
  for.
- **Recommendation:** C. The options check changed it from A. InstaBox stdin
  removes Boat's reason to stage, so C keeps typed input off the disk.
- **Action:** ask the user, because Cal asked to choose the terminal
  approach. Blocks Milestone 10.

### 7. Private port token shown once

- **Severity:** Medium. **Effort:** Medium.
- **Source:** Design.
- **Category:** Security.
- **Location:** `crates/sandbox-interface/src/port_ingress.rs`
- **Background:** Port ingress returns a call-local upstream with one header
  or cookie credential. InstaBox returns a private port's `ibp_` token only in
  the publish that creates or rotates it. A rotation closes every connection
  that used the old token. Each publish gets a new publication ID (`pv-...`)
  after an unpublish, an access change, or a rotation.
- **Problem:** After the first publish, no route returns the token again.
- **Impact if no action:** Port ingress and screens are missing, or each call
  drops other callers' connections.
- **Root question:** How does a consumer reach a private port when InstaBox
  shows its token only once?
- **Options:**
  - **A.** Rotate the token on every call. Each call closes other callers'
    connections. Effort: Small.
  - **B.** The adapter publishes with its API key. A trusted helper keeps the
    token and the publication ID in root-owned state on `/data`, under a lease
    record with an expiry. A call reads the record, checks the ID with
    `GET /ports`, and rotates only when the record is missing or stale. The
    image scrub removes the record. Effort: Medium.
  - **C.** Seal the token into a machine label with a configured key. It
    needs a new secret and a new crypto crate, and `PATCH` replaces every
    label. Effort: Medium.
  - **D.** Change the interface so that the consumer stores the credential.
    It changes the interface, E2B, and Boat. Effort: Large.
  - **E.** A trusted proxy in the sandbox behind a public port. Effort: Large.
  - **F.** One trusted helper call inside the sandbox locks, lists, publishes
    or rotates, stores, and prints the token, with the sandbox's port-agent
    credential, sent only to the configured API origin. Its cost: new trusted
    HTTPS code that holds a credential able to make any port public, a local
    TLS test fixture, and sandbox egress to the API. Effort: Large.
- **Left out:** A cache in adapter memory, a public port, and SSH forwarding.
  Each restart rotates again, or the port is open, or the host is not the
  configured one.
- **Wider fix:** None.
- **Previous examples:** Boat's `_port_auth` cookie. E2B's traffic token.
- **Related:** None.
- **Recommendation:** B. It reuses the reviewed control client and needs no
  sandbox egress. F is better only if a one-time live check shows that an
  isolated root helper reaches the API origin.
- **Action:** ask the user, because B adds boundary behaviour that no
  requirement covers: where the token lives and when it rotates. Blocks
  Milestones 12 and 13.

### 8. Egress allowlists

- **Severity:** Medium. **Effort:** Small.
- **Source:** Design.
- **Category:** Security.
- **Location:** `crates/sandbox-interface/src/network.rs`
- **Background:** Cal decided to support `Open` only, unless a reason failed.
  On InstaBox any `machines:write` key sets `networkPolicy` for each machine,
  so the admin-setting reason fails. A restricted policy resolves only the
  listed names. Domain rules open every port to the resolved addresses and
  check no SNI. The feature is gated for each caller (`Me.networkPolicy`,
  true on this account), and the adapter cannot read the gate before a
  create.
- **Problem:** The doc needs a true InstaBox reason for this gap.
- **Impact if no action:** The doc states a false reason.
- **Root question:** Which egress restrictions does the InstaBox adapter
  offer?
- **Options:**
  - **A.** Keep `Open` only. The doc gives the three InstaBox facts above.
    Effort: Small.
  - **B.** Map IP and CIDR entries to `allowCidrs`, and reject domains, as
    E2B does. It needs a configuration switch for the gate. Effort: Medium.
  - **C.** A profile that blocks all outbound traffic. Effort: Medium.
  - **D.** A profile with up to 50 IP and CIDR entries, for example a
    deployment egress proxy. Per-request allowlists stay rejected. Effort:
    Medium.
- **Left out:** Domains through InstaBox DNS rules break the contract's domain
  rule. An in-sandbox filter adds domain support, which Cal ruled out.
- **Wider fix:** None.
- **Previous examples:** Cal's Boat decision of 27 November 2026. E2B CIDR
  allowlists.
- **Related:** None.
- **Recommendation:** A. No consumer sends an allowlist, and B or D can come
  later with no breaking change.
- **Action:** ask the user, because Cal asked to hear again when a reason
  fails. Blocks the network parts of Milestones 1 and 5.

### 9. Host pauses or stops a one-shot sandbox

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Small.
- **Source:** Design.
- **Category:** Docs or spec.
- **Location:** `docs/sandbox-contract.md`, Sandbox Lifetimes
- **Background:** A one-shot create turns idle pause off. InstaBox can still
  pause a machine when its host runs low on memory. It keeps the processes,
  and the next use wakes the machine. It can also pause or stop a machine for
  spend caps, credit, abuse, or maintenance, and those do not wake on use.
  The shared contract and the `SandboxLifetime` doc comment say that a
  one-shot sandbox never pauses or resumes. The `deleteAt` deadline stays
  fixed in every case.
- **Problem:** InstaBox breaks the contract sentence under every option.
- **Impact if no action:** The InstaBox doc and the shared contract disagree.
- **Root question:** What does the adapter report and allow when InstaBox
  itself pauses or stops a one-shot sandbox?
- **Options:**
  - **A.** Refuse runtime calls while it is paused, and report `Failed`.
    Open streams fail at their next reconnect. Effort: Small.
  - **B.** Allow the provider's wake on use, and never send wake or resume.
    Report `Paused` for a memory pause and `Failed` for a pause that does not
    wake. Only the InstaBox doc states it. Effort: Small.
  - **C.** B, and change the shared contract and the interface doc comments:
    an adapter never pauses, resumes, or wakes a one-shot sandbox, and a
    provider may suspend one for host reasons and wake it on use when the
    processes and the deadline stay. E2B and Boat stay valid. Effort: Small.
- **Left out:** None. No InstaBox flag stops the pause or the wake.
- **Wider fix:** C. It defines a provider pause once for every adapter.
- **Previous examples:** E2B sends `autoResume: false`, which InstaBox does
  not offer.
- **Related:** Milestone 1 keeps the shared contract unchanged unless this
  item chooses C.
- **Recommendation:** C. The options check changed it from B, only in where
  the rule is written.
- **Action:** ask the user, because C changes a shared protocol doc. Blocks
  the access gate of Milestone 8.

### 10. Refusal codes with two meanings

- **Severity:** Medium. **Effort:** Medium.
- **Source:** Design.
- **Category:** Product bug.
- **Location:** `crates/sandbox-interface/src/start_refusal.rs`
- **Background:** `spec_not_allowed` is `400` for a named size that the plan
  does not offer. It is `403` for a size above the plan or an idle time that
  the plan lacks, including always-on on Free. A create from a size-locked
  snapshot gets the snapshot's size. `template_not_allowed` refuses a
  template. A refused create makes no sandbox. The shared refusal types are
  `Temporary`, `PlanSize`, `Billing`, and `TrialAutoStopRequired`.
  `template_job_only` refuses a hand-made create of a CI box on the Free
  plan, and `template_limit` refuses a create when an internal-test template
  has reached its machine limit. Both are `403` and create nothing.
- **Problem:** No shared type names a refused template, a template limit, or
  a CI-only template, and `403` can hide a lifetime refusal. Until this item
  is answered, all four codes are delivery-ambiguous, so recovery runs and
  finds nothing.
- **Impact if no action:** A consumer reads a one-shot refusal on Free as a
  size problem.
- **Root question:** How does a consumer learn the true cause of an InstaBox
  create refusal, so that it can change the request, the plan, or the
  configuration?
- **Options:**
  - **A.** Map both codes to `PlanSize { PlanRequired }`. Effort: Small.
  - **B.** `400 spec_not_allowed` gives `PlanSize`. `403` gives
    `TrialAutoStopRequired` for a one-shot create of 4 vCPU and 8 GiB that is
    not from a snapshot, else `PlanSize`. `template_not_allowed` gives
    `PlanSize`. Effort: Small.
  - **C.** Add refusal types to the interface. Effort: Medium.
  - **D.** After a definitive `spec_not_allowed`, read `GET /v1/me` once, and
    the snapshot when the create used one. Classify with `allowedSpecs`,
    `alwaysOnAllowed`, and the idle choices. Fall back to B when a read
    fails. The read runs after a refusal that made no sandbox, so the create
    rule allows it. Effort: Medium.
  - **E.** Keep all four codes delivery-ambiguous, as Boat treats a non-`202`
    create answer without a typed refusal. It needs no new mapping, but every
    such refusal runs recovery that stays in progress until the consumer's
    bound ends. Effort: Small.
- **Left out:** A plan read before the create, which the contract forbids.
  Matching the error message, which InstaBox says never to do.
- **Wider fix:** D.
- **Previous examples:** Boat's mapping of `trial_auto_stop_required`.
- **Related:** None.
- **Recommendation:** D, with `template_job_only` and `template_not_allowed`
  as `PlanSize { PlanRequired }` and `template_limit` as a typed refusal from
  option C. The options check changed it from B. D uses the provider's own
  plan facts, so it stays right when sizes or grants change. Widened on
  1 December 2026 to the two other `403` template codes, and option E added.
- **Action:** ask the user, because D adds a typed mapping that no
  requirement covers. Blocks the refusal map of Milestone 5.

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
  machine and that a retry does not clear. No shared type names them. Until
  item 10 is answered, they and the item 10 codes follow Boat's rule for a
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
  `processesPreserved: false` still succeeds. `restore_failed` and
  `machine_cooldown` map to typed errors with retry timing.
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
  work while the built-in desktop runs, as decision 3 says. Item 11 decides
  what it does about a later desktop start. It creates
  `/workspace` for the workload.
- Trusted state lives in a root-owned `0700` directory on `/data`, because
  `GET /v1/snapshots/{id}/files` shows root-disk files to `images:read` keys.
- Helpers start as `/usr/bin/sudo -n /usr/bin/env -i /usr/bin/python3 -I -S`.
  Manifests travel as base64 on exec stdin, which is byte-exact. File
  payloads that fit the stdin bound travel inline the same way, so they never
  wait on disk, as decision 4 asks. Larger payloads travel through
  `PUT /files` into private controller staging. Terminal input follows
  item 6.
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
- `docs/instabox-adapter.md` stays one page of about 300 lines, because the
  task lists only that doc file. A split into an adapter page and a runtime
  page, as Boat has, needs Cal's approval of a new doc file.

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
unchanged, unless item 9 chooses its option C.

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
- [ ] Map start refusals. The two ambiguous codes wait for item 10. Branch:
      `calummoore/instabox-control-plane-5t45`.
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

Depends on: 3, 5, item 11

- [ ] Implement the bootstrap, the workload account, the desktop refusal, and
      the access gate. The paused one-shot case waits for item 9. The
      handling of a later desktop start waits for item 11.
- [ ] Implement collected and streaming processes and read-only exec over the
      shared supervisor.
- [ ] Run the process probes on the fake server.

## Milestone 9: Files

Depends on: 8

- [ ] Implement bounded reads and atomic writes through the shared helpers.
- [ ] Run the file probe on the fake server.

## Milestone 10: Terminals

Depends on: 8, item 6

- [ ] Implement terminals with the approach of item 6.
- [ ] Run the terminal probe on the fake server.

## Milestone 11: Image preparation

Depends on: 7, 9

- [ ] Implement staging, setup, verification, the scrub with its InstaBox
      steps, and measurement.
- [ ] Run the image probe on the fake server.

## Milestone 12: Port ingress

Depends on: 8, item 7

- [ ] Implement port ingress with the token store of item 7.
- [ ] Run the ingress probe on the fake server.

## Milestone 13: Screens

Depends on: 10, 12

- [ ] Implement the screen stack and resize.
- [ ] Run the screen probe and the complete conformance harness on the fake
      server.

## Milestone 14: Live tests and docs

Depends on: 6, 7, 9, 10, 11, 12, 13

- [ ] Add the ignored `live-instabox` tests for every capability.
- [ ] Run them once with the `instabox` secret, and save the results under
      `.context/instabox/`.
- [ ] Bring the three docs in line with the code.

## Milestone 15: Verification, commit, review, and pull request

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
