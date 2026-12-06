# Image scrub races a running port publish

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1. The
  orchestrator raised this problem in the fix round of that review. It has
  no finding number. Updated on 2026-12-04 for the port-token store that the
  port-ingress work merged that day, in pull request #35, and corrected the
  same day after a fresh check of the item.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/helpers/image_ports.py:6-20`
  (`image_port_tokens_entry`),
  `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py:114-141`
  (`private_directory` and `store_lock`), `:202-213` (`evaluate_lease`), and
  `:249-261` (`port_token_entry`),
  `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:27-54`
  (`ClaimReply` and `StoreReply`),
  `crates/sandbox-instabox/src/backend/ingress/lease.rs:130-136`
  (`helper_result`),
  `crates/sandbox-instabox/src/backend/image_scrub.rs:81` (the
  `PORT_TOKENS` step of `scrub_and_measure`),
  `crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`,
  `crates/sandbox-instabox/tests/runtime_image.rs:55`,
  `crates/sandbox-instabox/tests/runtime_image/fixture.py:35-53`,
  `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`,
  `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs`,
  `docs/instabox-runtime.md:141-195`, section Port Ingress, and
  `docs/instabox-terminals-images-and-screens.md:67-70`, section Image
  Preparation.
- **Reason:** The race needs a port publish during the preparation of the same
  source, and the fix changes the merged port-token helper as well as the
  image scrub.

- **Terms:**
  - **Port-token store:** the root-owned directory
    `/data/.sandbox-instabox/ports`, mode `0700`, which holds one record for
    each published port.
  - **`ibp_` token:** the credential of a private InstaBox port, which
    InstaBox returns only in the publish that creates or rotates it.
  - **Publish lease:** the `lease` of a port record, which lets one call
    publish or rotate the port for at most 30 seconds.
  - **Store lock:** `store_lock` in `port_tokens.py`, an exclusive `flock` on
    `ports/lock` that each claim, store, and release takes.
  - **Image scrub:** the trusted cleanup that InstaBox image preparation runs
    as root on the source before it measures the size, with its steps in
    `scrub_and_measure` of `crates/sandbox-instabox/src/backend/image_scrub.rs`.
- **Background:**
  - The user decision of 3 December 2026 on the private port token chose
    this design. The adapter publishes with its own API key. A trusted helper
    keeps the `ibp_` token and the publication ID in root-owned state on
    `/data`, under a lease with an expiry. It rotates the token only when
    the record is missing or stale. The image scrub removes the record.
  - That decision rejected a rotation on every call, because a rotation
    closes every connection that used the old token.
  - The port-ingress work merged on 4 December 2026, in pull request #35, so
    the store exists. The trusted helper is `port_token_entry(action,
    controller, state_root)` in
    `crates/sandbox-instabox/src/trusted_runtime/helpers/port_tokens.py:249-261`.
    `PortTokens` in `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs`
    runs it as root with `layout::STATE` as the state root (`:185-189`).
  - `port_token_entry` opens the state root without following symlinks. Then
    `private_directory` opens the `ports` child, and it creates that child
    with mode `0700` when it is missing (`:114-128`). The name `ports` is a
    literal in the helper. Then `store_lock` opens `ports/lock`, creates it
    when it is missing, and takes an exclusive `flock` on it for the claim,
    the store, or the release (`:131-141`).
  - A record is `ports/<port>.json`, owned by root with mode `0600`. It holds
    the publication ID and the token, and an optional lease: an owner, a boot
    ID, and an expiry on the monotonic clock. A claim takes a lease of 30
    seconds (`LEASE_SECONDS`, `:19`). A store writes the record and drops the
    lease. A release drops an own lease. A lease from another boot gets one
    new window of 30 seconds (`evaluate_lease`, `:202-213`).
  - The helper replies with a state that the adapter decodes into
    `ClaimReply` (`current`, `leased`, or `acquired`) or `StoreReply`
    (`stored` or `lost`) (`port_tokens.rs:27-54`). `PortLease::resolve`
    polls again after `leased` and starts again after `lost`. An unavailable
    helper gives retryable `BackendUnavailable`. `helper_result`
    (`crates/sandbox-instabox/src/backend/ingress/lease.rs:130-136`) maps
    every other helper failure, such as a nonzero exit, to `Internal`.
  - `docs/instabox-runtime.md:163-165`, section Port Ingress, says: "A
    30-second lease on the record locks each publish, so no other call
    publishes or rotates that port while the lease holds. A snapshot of the
    sandbox carries the record, and the image scrub removes it."
    `:180-183` describes the store directory and its records.
  - `docs/instabox-terminals-images-and-screens.md:67-70`, section Image
    Preparation, says that the scrub "stops every workload process before
    the measurement, because a live InstaBox snapshot does not pause the
    source and a later write can land in the snapshot. It removes every
    port-token record, so a prepared image holds no private-port token."
  - The scrub runs the port-token step third, after the shared scrub and the
    shared quiescence (`image_scrub.rs:81`). `image_port_tokens_entry`
    (`image_ports.py:6-20`) opens the state directory without following
    symlinks. It checks that root owns the directory and that the directory
    has no group or other bits. It removes `<state>/ports` through no-follow
    descriptors, syncs the state directory, and checks that the entry is
    gone. It takes no store lock, and it removes `ports/lock` with the store.
  - The scrub succeeds with no change when the state directory or the store
    is missing, as the test
    `image_port_token_cleanup_accepts_absent_state_and_store`
    (`crates/sandbox-instabox/tests/runtime_image.rs:55`, with its cases in
    `tests/runtime_image/fixture.py:35-53`) requires.
  - The scrub gets the store name from the Rust constant `PORT_TOKEN_STORE`
    (`crates/sandbox-instabox/src/trusted_runtime/layout.rs:14`), and the
    publish helper uses its own literal.
    `plans/follow-ups/instabox-port-token-store-name-defined-twice.md`
    records that.
  - On 4 December 2026, the orchestrator of the primary branch kept this race
    as a fix after the merge.
  - A publish is an adapter call, not a workload process. So the workload
    stop of the scrub does not stop a publish.
  - No doc stops other calls on the source while preparation runs.
    `docs/juno-adoption.md`, section Durable Image Orchestration, tells the
    consumer only to create the source once and to call `prepare_image`
    once.
- **Problem:** `image_port_tokens_entry` removes the store without the store
  lock. A publish during the scrub, or after it and before the capture ends,
  can write a record that the live snapshot carries, because
  `private_directory` creates the store again. A removal while a publish
  holds the lock or its lease can break that publish.
- **Impact if no action:** A prepared image can carry an `ibp_` token and its
  publication ID, and every machine created from that image gets the record.
  A publish that runs during the removal can fail.
- **Root question:** How does a prepared image stay free of port-token
  records when a port publish on the source runs during or after the scrub?
- **Options:**
  - **A.** The scrub takes the store lock and waits for active leases before
    it removes the store. A publish that finds its store removed writes
    nothing and returns retryable `BackendUnavailable`. Effort: Medium.
    - The scrub step opens the state directory and the store without
      creating them. When the store exists, it takes `store_lock` on
      `ports/lock`, and it waits until no record holds an active lease of the
      current boot, within the 300-second scrub budget. A lease lasts at most
      30 seconds today. Then it removes the store.
    - The scrub still succeeds with no change when the state directory or
      the store is missing, as
      `image_port_token_cleanup_accepts_absent_state_and_store` requires. So
      it cannot call `private_directory` or `store_lock` on a missing store,
      because they create the store and its lock file.
    - A publish that waited for the lock checks, before it reads or writes,
      that its `ports` directory still has links, for example with
      `os.fstat(ports).st_nlink`, as `attempt_allocation`
      (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:123-134`)
      checks its attempt directory. If the scrub removed it, the publish
      writes nothing.
    - The helper then replies a new state, for example `removed`, which
      `ClaimReply` and `StoreReply` gain. `resolve` returns retryable
      `BackendUnavailable` for it, as for a call that cannot get its record.
      An error exit does not work, because `helper_result` maps a nonzero
      helper exit to `Internal`. The TLS fake of the token store
      (`crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs`)
      gains the same reply.
    - The scrub and the publish then share the lock and lease rules of
      `port_tokens.py`, for example by composing that helper source into the
      image extension.
    - Add cases to `crates/sandbox-instabox/tests/runtime_image/fixture.py`
      and `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`: a
      held store lock or lease delays the removal, a missing store stays
      missing, and a publish whose store was removed writes nothing and
      replies `removed`.
    - The unit test
      `image_scrub_uses_gate_controller_and_configured_arguments_in_order`
      pins the step arguments `["/data/.sandbox-instabox", "ports"]`
      (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`).
      If A adds an argument, that test changes too.
    - Cost: A does not stop a publish that starts after the scrub ends and
      before the capture. `private_directory` creates a new store for that
      publish, and the snapshot carries it. A also adds a new cause of
      retryable `BackendUnavailable` to port ingress.
  - **B.** Reserve the source for preparation in the image contract. Effort:
    Small.
    - `docs/sandbox-image-contract.md` and `docs/juno-adoption.md` then say
      that the caller sends no other call to the source from the start of
      preparation until the snapshot creation ends, and that an overlapping
      call can fail.
    - For port ingress, an overlapping publish can fail, or its record can
      reach the snapshot. The rule makes both a caller error.
    - It is the same rule as option I of
      `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`
      and option G of
      `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`.
      One user decision covers all three items.
    - Cost: a new caller rule in the shared contract, so it needs the user.
      Nothing in the adapter enforces it, so B prevents nothing by itself. A
      caller that breaks the rule can still get a token into the snapshot.
  - **C.** The scrub leaves a root-owned marker in the trusted state, and
    port ingress refuses a scrubbed source. Effort: Medium.
    - `port_token_entry` refuses a claim while the marker exists, instead of
      creating a new store.
    - The marker must not refuse the machines that are created from the
      image. So it names the source machine, and the helper then needs the
      machine ID as an argument, or it lives on a filesystem that the
      snapshot does not carry.
    - Cost: a new refusal of port ingress that the contract does not state,
      so it needs the user.
- **Left out:**
  - Run the port-token step last, after the staging removal. It fails the
    goal, because a publish after the scrub still writes a record before the
    capture.
  - Keep the store on a memory filesystem that the snapshot does not carry.
    It breaks the design call of 4 December 2026 that keeps the store on
    `/data`. A store in memory is also lost at each machine restart. The next
    publish then rotates the token and closes the connections of other
    callers, which the user decision of 3 December 2026 chose to avoid.
  - An adapter-local lock between port ingress and image preparation. It
    fails the goal for a publish through another adapter instance.
- **Wider fix:** C. Port ingress honours the marker inside the machine, so
  the marker stops every publish after the scrub, also through another
  adapter instance. With the lock and lease wait of A, it also stops a
  publish during the scrub. C adds a refusal, so it needs the user. Option D
  of `plans/follow-ups/image-source-accepts-calls-until-capture.md` holds C:
  its prepared-source fence makes port publish refuse the recorded machine.
  So C stays open in that item after A lands here. B states the goal for
  every kind of call, but nothing enforces it, so B is not the wider fix.
- **Previous examples:** The image scrub removes the staging of a file read
  or a file write that a call on the same source still uses, as
  `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md` and
  `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`
  record.
- **Related:**
  - `plans/follow-ups/image-scrub-removes-export-chunks-before-download.md`:
    the same cause. The scrub removes state that another call on the same
    source still uses. Option B here is the same caller rule as option I
    there, so one user decision covers both. Neither item waits for the
    other.
  - `plans/follow-ups/image-scrub-removes-unacknowledged-write-staging.md`:
    the same cause for file writes. Option B here is the same caller rule as
    option G there, so one user decision covers both. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-swapfile-scrub-zeroes-swap-header.md`: the
    same scrub step list in `scrub_and_measure`, the same unit test
    `image_scrub_uses_gate_controller_and_configured_arguments_in_order`, the
    same real-account target `crates/sandbox-instabox/tests/runtime_image.rs`
    with its fixture, and the same doc section, Image Preparation of
    `docs/instabox-terminals-images-and-screens.md`. The changes do not
    conflict. Whichever item lands second keeps the step order and the
    arguments of the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    scrub path. The port-token step runs through the controller's login
    startup, as every scrub step does, and that item lists the step. A fix
    there changes how the step starts, and a fix here changes what the step
    locks. The changes do not conflict, and neither item waits for the
    other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: the same
    cause for process calls. Option B here is option A there. Option C there,
    a class that each image source gets at creation, also closes this item,
    because port ingress then refuses an image source. Option D there holds
    the wider fix C here. Neither item waits for the other.
  - `plans/follow-ups/image-scrub-step-loop-copied-per-adapter.md`: a weaker
    link, the same InstaBox step list and the same unit test. The shared
    runner of its option C takes over the loop that runs the port-token step.
    Whichever change lands second keeps the steps of the other. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-port-token-store-name-defined-twice.md`: the
    same store and the same two helpers. Option D there builds the shared
    store owner and lock that option A here needs, so one branch can do both,
    or D lands first. Whichever change lands second keeps the other. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`: the
    same lease. Its option D holds a lease past 30 seconds after a rotation
    whose result is unknown, but the wait of option A here assumes a lease
    of at most 30 seconds. Whichever change lands second makes the scrub wait
    cover the hold, within the scrub budget. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`: the
    same port-ingress results. Option A here adds a new cause of retryable
    `BackendUnavailable`: a publish whose store the scrub removed. The
    results that that item states must include it. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    same token-store rules. The TLS fake copies the rules of the helper, and
    option A here adds a rule and a reply to both. Both items change
    `crates/sandbox-instabox/tests/runtime_port_tokens/fixture.py`.
    Whichever change lands second keeps the other. Neither item waits for
    the other.
- **Recommendation:** A. It closes the race with a running publish and needs
  no user decision. C best protects the codebase, because its marker also
  stops a publish after the scrub, through any adapter instance.
- **Action:** fix after merge, apply A, because the race needs a port publish
  during the preparation of the same source, and A changes the merged
  port-token helper as well as the image scrub.
