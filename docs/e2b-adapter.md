# E2B Adapter Guarantees

`sandbox-e2b` implements the shared contract with E2B's control API and envd
process API. Default builds, tests, and smoke checks construct clients but make
no external request.

The [E2B files and processes contract](e2b-files-and-processes.md) and the
[E2B terminals, images, and screens contract](e2b-terminals-images-and-screens.md)
are part of these guarantees. They state the requirements for files,
processes, terminals, image preparation, and screens.

## Configuration

`E2bAdapterConfig::new` requires:

- a stable backend ID;
- an HTTPS root API origin;
- a non-empty API key;
- a non-empty logical profile map with template IDs and at least one denied
  IP or CIDR per profile; and
- a nonzero idle timeout.

Profile names use the shared lowercase reference-safe format and limits.
Denied destinations are parsed as IP addresses, canonicalized, sorted, and
deduplicated. Validated fields are externally immutable; callers can inspect
non-secret values through read-only accessors and can replace runtime
conventions only with an already validated value.

`ReqwestE2bControlApi::new` applies the same safety checks at its public
boundary: it rejects a non-HTTPS or non-root API origin, an empty or padded API
key, an invalid sandbox routing domain, and a zero idle timeout before building
the authenticated transport. Its public create request accepts typed allow
destinations. The concrete client independently canonicalizes IP/CIDR allow and
deny rules, enforces the 64-entry pre-deduplication bound, rejects domains and
deny overlaps, and rejects an allowlist paired with ordinary internet access
before sending an authenticated request.

`E2bRuntimeConventions` controls the metadata prefix, terminal process-tag
prefix, absolute screen-helper path, exact helper and agent process names
stopped before an image snapshot, and the non-root workload account. Neutral
defaults use the `user` account. Existing deployments should explicitly supply
their current values so recovery and snapshot cleanup find the right resources
and commands use the account present in their templates. Root, unsafe account
names, unsafe prefixes or paths, shell characters, whitespace, and process
names longer than Linux's 15-byte task-name limit are rejected.

## Network Policies

The adapter preserves the existing `Open` request exactly: the profile's
`allow_public_egress` value becomes `allow_internet_access`, `allowOut` is
omitted, and `denyOut` remains the sorted, deduplicated merge of built-in
private ranges and profile `denied_destinations`.

For `Allowlist`, `allow_internet_access` is always `false`, the same merged
`denyOut` is retained, and canonical IP and CIDR values are sent in
`network.allowOut`. E2B lets explicit allow rules take precedence over deny
rules. The adapter therefore rejects an allowed IP or CIDR that overlaps any
built-in private or profile deny range instead of letting provider precedence
weaken deployment policy. Representable IPv4-mapped IPv6 values canonicalize
to IPv4, and broader IPv6 ranges are compared against mapped IPv4 denies.

The E2B adapter rejects every otherwise valid allowlist containing a `Domain`
destination with `UnsupportedNetworkPolicy` before any control request. E2B
matches domains from the sandbox-controlled HTTP `Host` header or TLS SNI,
while allow rules outrank denied IP ranges. A sandbox could therefore connect
to a denied address while presenting an allowed hostname. Rejecting the whole
policy prevents domain rules from bypassing the adapter's private and
deployment deny guarantees. Callers that require named destinations must use
an adapter that can jointly verify the hostname and destination IP, or route
through a trusted enforcing proxy represented by an allowed IP/CIDR. A caller
using the public concrete control client directly receives
`E2bAdapterError::InvalidRequest` for the same unsafe values before transport.
See E2B's current
[internet-access documentation](https://docs.e2b.dev/network/internet-access)
for the underlying provider semantics.

Allowlist creates add a versioned hash of the canonical policy to provider
metadata. Recovery queries by the unchanged stable operation identity, then
compares that hash before adopting the sandbox. A missing or different hash
returns `SandboxNetworkPolicyMismatch`. Open creates add no policy metadata,
which preserves their prior request body and lets existing Open resources
recover unchanged. Create and recovery both rerun shape, bound,
supported-destination, canonical, and deny-overlap validation before any
provider call.

## Sandbox Lifetimes

E2B creation maps `SandboxLifetime` without changing the existing interactive
payload:

- `IdleAutoPause` sends `autoPause: true`, `autoPauseMemory: true`,
  `autoResume: { enabled: false }`, and the configured idle timeout.
- `OneShot { max_lifetime }` sends `autoPause: false`,
  `autoResume: { enabled: false }`, and the validated whole-second maximum as
  `timeout`. The request omits `autoPauseMemory`.
  E2B rejects `autoPauseMemory: false` when `autoPause` is `false`.

The one-shot maximum is 3600 seconds, inclusive. Create and recover apply the
same validation before provider access. Exact recovery metadata includes
`lifetime`; one-shot metadata also includes
`one_shot_max_lifetime_seconds`, under the configured metadata prefix. Managed
inventory returns a lifetime only when those values form a complete valid
policy. Older, missing, unknown, or malformed metadata stays unknown.

Before E2B connect or pause, the concrete control client reads sandbox detail.
An idle-auto-pause or legacy resource keeps the existing POST behavior. A
running one-shot resource reacquires envd access from that GET only, provided
automatic resume is disabled; it never sends connect, resume, pause, or timeout
updates. A paused one-shot resource is unavailable rather than resumed. E2B
does not return its private-traffic token from sandbox detail, so private-port
ingress also returns backend unavailability instead of extending a one-shot
deadline. The consumer remains responsible for explicit destruction after
work, with E2B's original timeout as the final cleanup bound.

## Transport And Reconciliation

Control and process transports are traits and can be injected. Control calls
use bounded connect, read, and total timeouts. Mutating timeouts remain
delivery-ambiguous; safe reads and idempotent deletes become retryable provider
unavailability. Control, unary process, and file-response bodies are consumed
as chunks and stop as soon as their cumulative byte limit is exceeded. Clients
that carry an API or envd access token never follow HTTP redirects. The
streaming Connect decoder copies only one header and its declared bounded
payload at a time; an oversized declaration is rejected before the rest of the
HTTP chunk is copied into decoder state. Combined and split-stream collectors
and incremental process streaming share one end-stream decoder. After a process
end, each path keeps reading until it consumes the final trailer and HTTP EOF.
A missing trailer, malformed trailer JSON, or non-null error object fails collection or
produces the streaming `TransportFailure` outcome; a present trailer with a
missing or null error field is successful completion. The decoder records that
terminal frame and rejects any remaining bytes in the fragment or bytes supplied
by a later decoder call. Collectors continue polling after a valid trailer, so
later HTTP chunks, response errors, or timeout before EOF cannot bypass finality.
Definitive non-success response headers are mapped without waiting for their
unused bodies, so a rejected mutation cannot become delivery-ambiguous merely
because that error body stalls.
Control and envd DNS, connection, timeout, request, decode, body, and
response-stream failures map to retryable provider unavailability for safe
reads. This includes a successful HTTP response whose JSON does not match the
safe operation's response type. A failure that can occur after a process start,
terminal input, or upload was delivered remains delivery-ambiguous until its
operation-specific recovery fence resolves the outcome. `SendInput` also
decodes E2B's typed empty response, so a successful HTTP status with malformed
JSON, a non-object response, or an object with any field remains
delivery-ambiguous instead of being treated as an acknowledgment.
Empty opaque provider IDs and IDs equal to `.` or `..` are rejected before
route construction, so URL normalization cannot move an API-key-authenticated
call outside its intended sandbox or snapshot endpoint. Returned sandbox IDs
must additionally be lowercase DNS-label fragments no longer than 57 bytes so
the port prefix and ID fit E2B's 63-byte envd label. Snapshot creation and
inventory retain the broader opaque route-segment format. An unusable ID from
an accepted create remains delivery-ambiguous; an unusable inventory row is
retryable provider unavailability.

Sandbox creation sends its single provider mutation directly after request
validation; it does not perform a fallible inventory preflight. The mutation
carries exact configured metadata, including the stable runtime-or-browser
consumer and lifetime values. Ambiguous delivery performs inventory-only
recovery and never dispatches another create. Allowlist policy identity is
compared on the returned row, not included in the inventory filter. Managed
inventory returns recognized consumer and lifetime values, rejects an unusable
sandbox identity, and leaves missing or malformed metadata absent.

Each capture gives its snapshot an alias derived from the correlation name and
the operation ID, so only that operation can hold the alias. E2B stores no
marker with a snapshot, so this alias is the proof of creation that the
[snapshot contract](sandbox-image-contract.md#snapshot-identity-and-sources)
requires. The earlier inventory is the snapshot inventory that the caller read
before dispatch. A synchronous create reply completes the capture only when
three conditions hold. The reply gives a usable snapshot ID. Its names hold the
alias of its own operation. The earlier inventory does not list its snapshot.
Otherwise the create is delivery-ambiguous, and recovery decides. Snapshot
recovery walks bounded cursor pagination of the source's snapshots. It adopts
exactly one snapshot with the alias of its own operation that the earlier
inventory does not list. E2B pauses the source only for its checkpoint and
resumes it when the checkpoint ends, also when the reply is lost, so the
source runs during recovery. A checkpoint that fails for a reason that E2B
cannot retry kills the source. See the
[checkpoint](https://github.com/e2b-dev/infra/blob/fd30365b77e8b30418863fd0062af0289ee0aa83/packages/api/internal/orchestrator/snapshot_template.go#L47-L196)
and `SandboxSnapshotRequest.memory` in the
[E2B API spec](https://github.com/e2b-dev/infra/blob/fd30365b77e8b30418863fd0062af0289ee0aa83/spec/openapi.yml):
"The source sandbox keeps running in both cases". When recovery sees no such
snapshot, more than one, or one that the earlier inventory lists, the adapter
sends no connect. Only a completed create or one adopted snapshot sends one
connect. It refreshes the idle timeout of a running persistent source, and
it resumes a source that E2B paused for idleness during recovery. Inventory
returns each snapshot of the source with an alias derived from the requested
correlation name. Inspection accepts such a snapshot. It also accepts a
snapshot of the source whose alias is the correlation name itself, so that
snapshots saved under that alias stay readable. Snapshot creation, inventory,
recovery, and inspection reject an empty source sandbox or correlation name
before issuing an authenticated request.
Repeated cursors, excessive pages, identity mismatches, and multiple candidates
fail closed. Snapshot inspection checks that an injected control transport
returned the exact requested provider ID. A malformed snapshot identity in
inventory is retryable provider unavailability. If an accepted create response
cannot be decoded or returns an unusable identity or credential, the result
remains delivery-ambiguous and enters recovery.

Envd routing is derived from adapter configuration, not a response-provided
host. Process, read-only, and private-port routing ignore the domain carried by
a control result, including results from an injected transport, and use the
validated configured sandbox domain. The complete HTTPS URL must parse to the
exact configured envd hostname before the access-token header is added. Access
tokens and private-traffic credentials stay inside call-local types and are
redacted from debug output.
Sandbox create and ordinary connect responses require nonblank envd and
private-traffic credentials. Missing or blank credentials keep an accepted
create delivery-ambiguous and make ordinary connect retryable provider
unavailability. One-shot read access requires only a nonblank envd token from
an already running sandbox with automatic resume disabled; it deliberately has
no traffic token. A missing or blank envd token maps to retryable provider
unavailability before any envd request is attempted.
Process and file requests explicitly authenticate the configured workload
account. Only storage and reconciliation helpers override that identity with
the trusted root account.
Failed setup and verification errors expose only the phase/index, exit status,
retained raw output byte count, capture truncation, and optional retained
sandbox. The adapter drains the existing 4 KiB capture window without copying
its contents into errors or serialized failure metadata. It does not scan,
normalize, or mask captured text. See [process diagnostics](process-diagnostics.md).
Creation and recovery share validation. An invalid one-shot lifetime,
unconfigured logical profile, invalid or unsupported network policy, or
deployment-deny conflict returns a handled provider-neutral error before any
provider request. Recovery rejects a mismatched network policy.

## Live Tests

The `live-e2b` feature only compiles credentialed tests. Every live test is also
marked ignored, so `cargo test --workspace --all-features` remains offline.
Running an ignored test requires an explicit API key, may incur provider cost,
and executes cleanup for tracked terminals, sandboxes, and snapshots. Every
sandbox request is retained before dispatch. A shared helper performs bounded,
one-second recover-only polling after an uncertain create and registers a
returned provider handle before any restored-terminal cleanup can fail. Final
cleanup retries every still-pending sandbox request before destroying the
recovered or already tracked resource. The lifecycle test applies the same
ownership to snapshot requests, polls recovery after an in-progress or
delivery-ambiguous response, and retries that recovery during cleanup when no
provider snapshot handle was obtained. A separate ignored probe creates,
recovers, and destroys one one-shot sandbox. Live
ingress probes use the same no-redirect rule as production credentialed
clients, so a redirect cannot forward a private-traffic token to another host.
Default and all-feature test runs never read credentials or contact E2B unless
ignored tests are explicitly selected. There is no live E2B domain-allowlist
probe because the adapter rejects domain destinations before provider access.
