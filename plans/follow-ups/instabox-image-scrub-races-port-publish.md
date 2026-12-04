# Image scrub races a running port publish

- **Severity:** Medium. **Likelihood:** Rare. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-04, from branch
  `calummoore/instabox-image-preparation-q24v`, review round 1. The
  orchestrator raised this problem in the fix round of that review. It has
  no finding number.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/helpers/image_ports.py`
  (`image_port_tokens_entry`),
  `crates/sandbox-instabox/src/backend/image_scrub.rs:81` (the
  `PORT_TOKENS` step of `scrub_and_measure`),
  `crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`,
  `crates/sandbox-instabox/src/trusted_runtime/layout.rs:12-14` (`STATE` and
  `PORT_TOKEN_STORE`), `docs/instabox-runtime.md:175-184`, section Port
  Ingress, and `docs/instabox-runtime.md:207-211`, section Image
  Preparation. The publish code and its lease are not on the
  image-preparation branch.
- **Reason:** The store and its lease come from the port-ingress work, which
  another branch builds, so the fix can start only after that work merges.

- **Terms:**
  - **Port-token store:** the directory `/data/.sandbox-instabox/ports`. Port
    ingress keeps the `ibp_` token and the publication ID of each published
    port there.
  - **`ibp_` token:** the credential of a private InstaBox port. InstaBox
    returns it only in the publish that creates or rotates it.
  - **Publish lease:** a lease with an expiry on a port record. It locks each
    publish, so no other call publishes or rotates that port while it holds.
  - **Image scrub:** the trusted cleanup that InstaBox image preparation runs
    as root on the source before it measures the size. `scrub_and_measure`
    in `crates/sandbox-instabox/src/backend/image_scrub.rs` runs its steps.
- **Background:**
  - The user decision of 3 December 2026 on the private port token chose
    this design. The adapter publishes with its own API key. A trusted helper
    keeps the `ibp_` token and the publication ID in root-owned state on
    `/data`, under a lease with an expiry. It rotates the token only when
    the record is missing or stale. The image scrub removes the record.
  - That decision rejected a rotation on every call, because a rotation
    closes every connection that used the old token.
  - A design call of 3 December 2026 set the lease rules. A port-ingress
    call that finds another call's publish lease waits for it within its own
    call budget, then reads the stored record. A lease lasts 30 seconds. A
    call that cannot get the record in its budget returns retryable
    `BackendUnavailable`.
  - A design call of 4 December 2026 placed the store: the `ports` child of
    the root-owned trusted state directory on `/data`, mode `0700`. The
    port-ingress work writes it, and the image scrub removes it.
    `crates/sandbox-instabox/src/trusted_runtime/layout.rs` defines the
    state directory `STATE`, `/data/.sandbox-instabox`, and the child name
    `PORT_TOKEN_STORE`, `ports`.
  - `docs/instabox-runtime.md:181-184`, section Port Ingress, says: "A lease
    with an expiry on the record locks each publish, so no other call
    publishes or rotates that port while the lease holds. A snapshot of the
    sandbox carries the record, and the image scrub removes it."
  - `docs/instabox-runtime.md:207-211`, section Image Preparation, says that
    the scrub "stops every workload process before the measurement, because
    a live InstaBox snapshot does not pause the source and a later write can
    land in the snapshot. It removes every port-token record, so a prepared
    image holds no private-port token."
  - The scrub runs the port-token step third, after the shared scrub and the
    shared quiescence (`image_scrub.rs:81`). `image_port_tokens_entry` opens
    the state directory without following symlinks. It checks that root owns
    the directory and that the directory has no group or other bits. It
    removes `<state>/ports` through no-follow descriptors, syncs the state
    directory, and checks that the entry is gone. It takes no lock.
  - A publish is an adapter call, not a workload process. So the workload
    stop of the scrub does not stop a publish.
  - No doc stops other calls on the source while preparation runs.
    `docs/juno-adoption.md`, section Durable Image Orchestration, tells the
    consumer only to create the source once and to call `prepare_image`
    once.
  - The port-ingress work of the InstaBox adapter is built in another branch
    at the time of writing. So the store, its lease, and the publish code are
    not on the primary branch `calummoore/instabox-sandbox-provider-egfl`
    yet. The design of the lease lock comes from that work.
  - The trusted helper of the port-ingress work keeps the records and their
    leases, as the user decision of 3 December 2026 says. So the lease lock
    lives in that helper. Until that work merges, the milestone Port ingress
    of `plans/instabox-adapter.md` tracks it.
- **Problem:** `image_port_tokens_entry` removes the store and takes no lock.
  A publish during the scrub, or after it and before the capture ends, can
  write a record that the live snapshot carries. A removal while a publish
  holds its lease can break that publish.
- **Impact if no action:** A prepared image can carry an `ibp_` token and its
  publication ID, and every machine created from that image gets the record.
  A publish that runs during the removal can fail.
- **Root question:** How does a prepared image stay free of port-token
  records when a port publish on the source runs during or after the scrub?
- **Options:**
  - **A.** The scrub takes the store's lease lock while it removes the store.
    A publish that finds its store removed fails without writing. Effort:
    Medium.
    - The scrub step takes the lock that each publish takes for its lease.
      It waits for a held lease within the 300-second scrub budget. A lease
      lasts at most 30 seconds.
    - A publish that holds its lease checks, before it writes, that its
      store is still the linked `<state>/ports`. If the scrub removed it,
      the publish writes nothing. It returns retryable `BackendUnavailable`,
      as a call that cannot get its record does.
    - Add cases to `crates/sandbox-instabox/tests/runtime_image/fixture.py`:
      a held lease delays the removal, and a publish after the removal writes
      nothing.
    - The unit test
      `image_scrub_uses_gate_controller_and_configured_arguments_in_order`
      pins the step arguments `["/data/.sandbox-instabox", "ports"]`
      (`crates/sandbox-instabox/src/backend/_tests_/image_scrub_tests.rs:39`).
      If A adds an argument, such as the path of the lock, that test changes
      too.
    - Cost: the lock design comes from the port-ingress work. A does not stop
      a publish that starts after the scrub ends and before the capture.
      That publish creates a new store, and the snapshot carries it.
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
    - The marker must not refuse the machines that are created from the
      image. So it names the source machine, or it lives on a filesystem
      that the snapshot does not carry.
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
  adapter instance. With the lease wait of A, it also stops a publish during
  the scrub. C adds a refusal, so it needs the user. B states the goal for
  every kind of call, but nothing enforces it, so B is not the wider fix.
- **Previous examples:** The image scrub removes the staging of a file read
  or a file write that a call on the same source still uses, as the two
  items under **Related** record.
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
    `docs/instabox-runtime.md`. The changes do not conflict. Whichever item
    lands second keeps the step order and the arguments of the other.
    Neither item waits for the other.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    scrub path. The port-token step runs through the controller's login
    startup, as every scrub step does, and that item lists the step. A fix
    there changes how the step starts, and a fix here changes what the step
    locks. The changes do not conflict, and neither item waits for the
    other.
- **Recommendation:** A. It closes the race with a running publish and needs
  no user decision. C best protects the codebase, because its marker also
  stops a publish after the scrub, through any adapter instance.
- **Action:** fix after merge, apply A, because the store and its lease come
  from the port-ingress work, which is not on the primary branch yet.
