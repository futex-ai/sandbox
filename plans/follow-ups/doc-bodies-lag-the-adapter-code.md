# Doc bodies lag the adapter code

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Docs or spec.
- **Added:** 2026-12-03, from the branch
  `calummoore/instabox-shared-types-and-control-fixes-hp8m`, review round 1:
  findings 52 and 53, and the new problem that the check of finding 53
  found. The fixes of findings 1 to 3 of the same round added entries 5 to
  9. Review round 2 of the same branch and day changed entry 6 with the fix
  of finding 55, and added entries 10 and 11 from two problems outside its
  scope.
- **Location:** `docs/instabox-runtime.md:97-104` and `:106-113`,
  `docs/instabox-adapter.md:88-90`, `:109-110`, `:199-200`, and `:202-205`,
  `docs/boat-adapter.md:221-226`, `docs/e2b-adapter.md:157-163` and
  `:425-428`, `docs/sandbox-conformance.md:69-70`, and
  `docs/juno-adoption.md:101-109`.
- **Reason:** The owner's brief of 3 December 2026 for the branch that
  changed the code allowed only status-line edits in `docs/`, so the doc
  bodies wait for a later change.

- **Terms:**
  - **Suspend trigger:** the `trigger` field of an InstaBox operation, such
    as `memory_pressure` or `idle`, which InstaBox sets when it starts the
    operation itself.
  - **One-shot machine:** an InstaBox machine with the shared one-shot
    lifetime, which InstaBox deletes at its `deleteAt` deadline.
  - **Status rule:** the fallback that classifies a definitive
    `spec_not_allowed` create refusal by its HTTP status when the account
    reads give no cause.
  - **Derived name:** the Boat saved-snapshot name or the E2B snapshot
    alias `<c>-<o>`, built from a hash of the correlation name and from
    the operation ID.
  - **Earlier inventory:** the `before` field of a snapshot create request:
    the snapshots of the source and correlation that the caller read before
    dispatch.
- **Background:**
  - Each entry below is a passage of a doc that states a rule that the code
    does not follow, or that misses a rule that the code follows. The code
    was built and reviewed on 3 December 2026.
  - Line numbers are from the last update of this item. Each entry quotes
    the start of its passage, so that a split does not hide it.
  - In a derived name, `<c>` is the first 24 lowercase hex characters of
    the SHA-256 of the correlation name, and `<o>` is the operation ID as
    32 lowercase hex characters. Before the derived name, Boat and E2B used
    the correlation name itself as the name or the alias, for example on
    `origin/main` at commit `2a2ac83`. This item calls that the earlier
    name form.
  - The adapter creates a one-shot machine with idle suspend off. It
    requires this lifetime evidence on every read: `autoSuspendAfterSeconds:
    null`, `maxRunMinutes: -1`, and a `deleteAt` no later than `createdAt`
    plus the maximum lifetime and 60 seconds
    (`crates/sandbox-instabox/src/backend/mapping.rs:89-108`). A machine
    without it is `Failed` (`mapping.rs:66-67`).
  - Entry 1, InstaBox host suspend in inspection.
    - Home: `docs/instabox-runtime.md`, section "Suspend And Resume",
      lines 97-104, the paragraph that starts "Inspection maps every
      machine state". Replace the paragraph.
    - Today it says that InstaBox suspends a one-shot machine by itself
      only for low host memory, and that inspection reports `Failed` for
      every other cause.
    - The code reads the trigger for a one-shot machine with its lifetime
      evidence that is `suspending`, `suspended`, or `resuming`
      (`crates/sandbox-instabox/src/backend/observation.rs:26-45`).
      `memory_pressure` or `idle` wakes on use, so the machine is `Paused`,
      or `Creating` while it resumes (`mapping.rs:75-76`). Any other
      trigger, no trigger, or no suspend operation gives `Failed`. A failed
      read gives retryable `BackendUnavailable` (`observation.rs:37-39`).
    - Decision 9 of 3 December 2026, the host pause of a one-shot sandbox,
      chose option C. It says that "a provider may suspend one for host
      reasons and wake it on use when the processes and the original
      deadline stay", and that "InstaBox reports a memory-pressure pause as
      `Paused` and a pause that does not wake as `Failed`."
    - A design call of the same day, by the orchestrator, applies that
      wake rule to InstaBox: "Only `memory_pressure` and `idle` count as a
      suspend that wakes on use. An unknown or unreadable trigger counts as
      a suspend that does not wake, so a one-shot machine is `Failed`." The
      InstaBox OpenAPI document
      (`https://instabox.sh/docs/api-reference/openapi.yaml`) says that use
      requests may resume a sandbox paused for idleness, and that after
      `memory_pressure` "the next use wakes it, as after `idle`".
    - Commit `b6cb0f4` of 3 December 2026 built this code. Its message
      gives two more design calls of that day. A failed read of the trigger
      gives retryable `BackendUnavailable`, not `Failed`, "because `Failed`
      makes the caller destroy a machine that may be healthy". And
      "'Unreadable trigger' means a list that was read but holds no usable
      trigger."
    - Text:

      ```text
      Inspection maps every machine state to a shared state, and a suspended
      `IdleAutoPause` machine is `Paused`. InstaBox can also suspend a one-shot
      machine by itself, when its host runs low on memory or for idleness. It
      keeps the processes and the `deleteAt` deadline, and the next use wakes
      it, as the [shared lifetime rule](sandbox-contract.md#sandbox-lifetimes)
      allows. A machine read does not show the cause, so the adapter reads the
      trigger of the newest suspend operation. With the trigger
      `memory_pressure` or `idle`, inspection reports the machine as `Paused`
      while it suspends or is suspended, and as `Creating` while it resumes. A
      failed read of the trigger gives retryable `BackendUnavailable`, because
      `Failed` makes the caller destroy a machine that can be healthy.
      Inspection reports `Failed` for a one-shot machine that InstaBox
      suspended or stopped for another reason, such as a spend cap or an abuse
      check, or with no trigger. Such a suspend does not wake on use.
      ```

  - Entry 2, InstaBox host suspend in runtime access.
    - Home: the same section, lines 106-113, the paragraph that starts
      "Every runtime call reads the machine first". Replace the paragraph.
    - Runtime access is not built yet. The status line of
      `docs/instabox-runtime.md` names it. Its gate can reuse
      `observed_state` of `backend/observation.rs`.
    - Text:

      ```text
      Every runtime call reads the machine first. A call on a manually suspended
      machine fails with a typed state error and sends no runtime request.
      InstaBox answers exec on such a machine with `409 machine_not_running`
      and does not wake it. A call on a one-shot machine that InstaBox
      suspended or stopped for another reason than low host memory or
      idleness fails in the same way. InstaBox wakes a machine that it
      suspended for idleness or for low host memory when a runtime call uses
      it. The adapter never sends `wake` or `resume` by itself.
      ```

  - Entry 3, InstaBox idle-timeout refusal.
    - Home: `docs/instabox-adapter.md`, section "Account Capacity And
      Refusals", lines 199-200, the list entry that starts "An idle timeout
      outside `idleChoicesSeconds`". Replace the entry.
    - The code gives the shared lifetime refusal `TrialAutoStopRequired`
      only for an idle timeout outside the range from the first to the last
      entry (`crates/sandbox-instabox/src/backend/spec_refusal.rs:73-82`).
      The OpenAPI document says of `idleChoicesSeconds`: "a request may send
      any whole minute from the first to the last".
    - Text:

      ```text
      - An idle timeout outside the range from the first to the last entry of
        `idleChoicesSeconds` gives `TrialAutoStopRequired`, the closest shared
        type.
      ```

  - Entry 4, InstaBox `403` status rule.
    - Home: the same section, lines 202-205, the sentences from "When a
      read fails" to "a plan-size refusal with `PlanRequired` otherwise."
      Replace these sentences, and keep the sentences after them.
    - On 3 December 2026 the owner chose option D for create refusals with
      no exact type (decision 10): after a definitive `spec_not_allowed`,
      the adapter reads `GET /v1/me` once, and the snapshot when the create
      used one. It falls back to the status rule of option B when a read
      fails. Option B, written on 1 December 2026, says: "`400
      spec_not_allowed` gives `PlanSize`. `403` gives
      `TrialAutoStopRequired` for a one-shot create of 4 vCPU and 8 GiB that
      is not from a snapshot, else `PlanSize`."
    - The code requires a template source (`spec_refusal.rs:90-101`). The
      case "403 for a one-shot sized snapshot with a failed snapshot read"
      of `crates/sandbox-instabox/tests/instabox_control/spec_refusal_tests.rs:124`
      expects the plan-size refusal with the reason `PlanRequired`.
    - The reason: the OpenAPI document says that a create from a
      `sizeLocked` snapshot "is refused with `403 spec_not_allowed` while
      the plan does not offer that size". So a `403` of a snapshot create
      can be a plan-size refusal.
    - Text:

      ```text
      When a read fails, or the facts show no cause, the status rule applies. A
      `400` gives a plan-size refusal with `PlanRequired`. A `403` gives
      `TrialAutoStopRequired` for a one-shot template create of 4 vCPUs and
      8 GiB, and a plan-size refusal with `PlanRequired` otherwise. A create
      from a snapshot gets the plan-size refusal, because InstaBox refuses a
      create from a `sizeLocked` snapshot with `403 spec_not_allowed` while the
      plan does not offer the snapshot's size.
      ```

  - Entry 5, Boat saved snapshots.
    - Home: `docs/boat-adapter.md`, section "Saved Snapshots", lines
      221-226, the paragraph that starts "Snapshot create dispatches once
      with a stable correlation name". Replace it up to "cause
      redispatch.", and keep the sentence "Deleting the original source
      does not delete a saved snapshot." and the links after it.
    - Today it says that create dispatches with the correlation name and
      that recovery reads "the exact name". The code sends the derived
      name, and never sends the correlation name in a capture.
    - On 3 December 2026 the owner chose option B for the shared snapshot
      rule (decision 14): `docs/sandbox-image-contract.md` says that
      recovery proves creation by a stored marker or by a provider name
      derived from the operation, and that absence from the earlier
      inventory is not proof. Boat and E2B store no marker, so each uses the
      derived name.
    - The code, in `crates/sandbox-boat/src/backend/snapshots.rs`:
      inventory keeps only the rows of the requested source with a name of
      the correlation (`:18-38`). Create refuses a nonempty earlier
      inventory or an existing derived name before dispatch (`:46-48`).
      Recovery returns `ReconciliationRequired` for a nonempty earlier
      inventory and sends no request, then reads only its derived name
      (`:101-121`). Inspection accepts the derived name form or the earlier
      name form, and checks the source (`:123-139`).
    - Text:

      ```text
      Snapshot create dispatches once. The saved-snapshot name derives from the
      correlation name and the operation ID, so only that operation can hold it.
      Boat stores no marker with a saved snapshot, so this name is the proof of
      creation that the [snapshot contract](sandbox-image-contract.md#snapshot-identity-and-sources)
      requires. A capture never sends the correlation name itself to Boat, so
      any nonempty correlation name is valid. Capture must not replace a saved
      snapshot: a nonempty earlier inventory or an existing name requires
      reconciliation. Inventory returns only the saved snapshots of the
      requested source that have a name of the correlation. Recovery requires
      reconciliation for a nonempty earlier inventory, because create sends no
      capture for such a request. Otherwise it reads only the name of its own
      operation and verifies its source. Inspection accepts a name of the
      requested correlation, and also the correlation name itself, so that
      snapshots saved under that name stay readable. It verifies the source.
      `saving` remains in progress. Only `ready` confirms successful
      completion. A uniquely identified failed capture returns its name with
      `Failed` state so cleanup can delete it. It must not look successful or
      cause redispatch.
      ```

  - Entry 6, E2B snapshot create, recovery, inventory, and inspection.
    - Home: `docs/e2b-adapter.md`, section "Transport And Reconciliation",
      lines 157-163, the sentences from "Snapshot recovery walks bounded
      cursor pagination" to "before issuing an authenticated request."
      Replace these sentences.
    - Today it says that recovery adopts "exactly one new correlated
      snapshot", and that "a synchronous completed create" triggers the
      reconnect. The code adopts only a snapshot with the alias of its own
      operation, and a create reply needs the same proof.
    - The code: the client accepts a `201` create reply only with a usable
      snapshot ID and the exact operation alias in its `names`, else
      `DeliveryAmbiguous` (`crates/sandbox-e2b/src/control/client.rs:199-203`).
      Create and recovery share one check, `complete_snapshot`
      (`crates/sandbox-e2b/src/backend/snapshots.rs:88-100`): a reference
      that the earlier inventory lists gives no completion and no reconnect.
      Create then returns `DeliveryAmbiguous` (`:51-54`), and recovery
      returns `ReconciliationRequired` (`:78-83`). Inspection accepts the
      derived alias form or the earlier name form (`:116-145`, with the filter
      at `crates/sandbox-e2b/src/control/pagination.rs:125-144`). Creation,
      inventory, recovery, and inspection reject an empty source or
      correlation name before any request (`snapshots.rs:169-176`).
    - Text:

      ```text
      Each capture gives its snapshot an alias derived from the correlation name
      and the operation ID, so only that operation can hold the alias. E2B stores
      no marker with a snapshot, so this alias is the proof of creation that the
      [snapshot contract](sandbox-image-contract.md#snapshot-identity-and-sources)
      requires. A synchronous create reply completes the capture only when it
      gives a usable snapshot ID, its names hold the alias of its own operation,
      and the earlier inventory does not list its snapshot. Otherwise the create
      is delivery-ambiguous, and recovery decides. Snapshot recovery walks
      bounded cursor pagination of the source's snapshots. It adopts exactly one
      snapshot with the alias of its own operation that the earlier inventory
      does not list. The source stays paused when recovery sees no such
      snapshot, more than one, or one that the earlier inventory lists. Only a
      completed create or exactly one adopted snapshot triggers reconnect.
      Inventory returns the snapshots of the source whose alias has the form of
      the correlation. Inspection accepts such a snapshot, and also a snapshot
      of the source whose alias is the correlation name itself, so that
      snapshots saved under that alias stay readable. Snapshot creation,
      inventory, recovery, and inspection reject an empty source sandbox or
      correlation name before issuing an authenticated request.
      ```

  - Entry 7, E2B recovery in image preparation.
    - Home: `docs/e2b-adapter.md`, section "Files, Processes, Terminals,
      And Screens", lines 425-428, inside the paragraph at lines 418-443.
      Replace the two sentences from "Empty recovery inventory remains
      `InProgress`" to "keep the source paused for reconciliation."
    - Text:

      ```text
      When recovery finds no snapshot with the alias of its operation, it remains
      `InProgress` and keeps the source paused, so an eventual-consistency gap
      cannot replay build commands, allocate a second paid sandbox, or create a
      second image. More than one such snapshot, or one that the earlier
      inventory lists, likewise keeps the source paused for reconciliation.
      ```

  - Entry 8, conformance records.
    - Home: `docs/sandbox-conformance.md`, section "Recovery And Cleanup",
      lines 69-70, the sentence that starts "Each returned terminal,
      snapshot, or sandbox is recorded". Replace the sentence.
    - The shared capture step refuses to record a snapshot that the
      earlier inventory lists, on create, on recovery, and on the final
      recovery of cleanup, and the probe fails with
      `SnapshotReconciliationRequired`
      (`crates/sandbox-interface/src/conformance_resources/snapshots.rs:97-114`).
      The test `snapshots_from_before_inventory_are_rejected_and_never_deleted`
      (`crates/sandbox-interface/src/_tests_/conformance_snapshot_recovery_tests.rs:87`)
      pins it.
    - Text:

      ```text
      Each returned terminal, snapshot, or sandbox is recorded before later work
      can fail. The one exception is a snapshot that the earlier inventory
      lists: the probe never records or deletes it, and it fails with
      `SnapshotReconciliationRequired`, because the capture did not create that
      snapshot.
      ```

  - Entry 9, a capture in flight at the Juno cutover.
    - Home: `docs/juno-adoption.md`, section "Durable Image
      Orchestration", after the paragraph at lines 101-109 that starts
      "Before `create_snapshot`, persist the exact source-and-correlation
      inventory". Add a new paragraph.
    - E2B recovery looks only for the alias of its own operation
      (`crates/sandbox-e2b/src/backend/snapshots.rs:64-75`). A capture that
      an adapter dispatched with the correlation name as its alias stays
      `InProgress`, and its source stays paused. The Boat and E2B crate
      READMEs already say to finish each capture before an upgrade.
    - Text:

      ```text
      Finish each snapshot capture before the cutover. The shared E2B adapter
      gives each snapshot an alias derived from the correlation name and the
      operation ID, and its recovery finds only that alias. A capture that an
      adapter dispatched with the correlation name as its alias therefore stays
      in progress, and its source stays paused. Inspection still accepts a
      completed snapshot whose alias is the correlation name.
      ```

  - Entry 10, a failed create from a snapshot with storage.
    - Home: `docs/instabox-adapter.md`, section "Creation And Recovery",
      lines 88-90, the sentence that starts "When an accepted create fails
      before placement". Replace the sentence.
    - Today it says that InstaBox deletes the machine of an accepted create
      that fails before placement, and that recovery stays in progress.
    - The InstaBox OpenAPI document
      (`https://instabox.sh/docs/api-reference/openapi.yaml`) says of
      `POST /v1/machines`: "A create from a template or from a
      system-files-only snapshot that fails before it gets a host
      (`no_capacity`, or any other error at that point) has its sandbox
      deleted with the failure (GET returns 404), so it does not count toward
      your limit and its name is free to retry. A create from a snapshot with
      storage stays, `stopped`; start it later."
    - So recovery finds the `stopped` machine of such a failed create from a
      snapshot with storage, and it reports the machine as `Failed`, because
      the adapter maps `stopped` to `Failed`
      (`crates/sandbox-instabox/src/backend/mapping.rs:77-82`).
    - Text:

      ```text
      When an accepted create from a template or from a system-files-only
      snapshot fails before placement, InstaBox deletes its machine, and
      recovery stays in progress until the consumer's bound ends. When an
      accepted create from a snapshot with storage fails before placement, its
      machine stays `stopped`. Recovery finds that machine and reports it as
      `Failed`, so that the caller can destroy it.
      ```

  - Entry 11, the refused size of a size-locked snapshot.
    - Home: `docs/instabox-adapter.md`, section "Size Selection", lines
      109-110, the sentence that starts "A create from a `sizeLocked`
      snapshot gets the size of its source". Replace the sentence, and keep
      the sentence after it.
    - Today it says that InstaBox refuses another size with
      `spec_not_allowed`. It does not say that InstaBox also refuses the
      size of the source while the plan does not offer that size.
    - The OpenAPI document says of `POST /v1/machines` that a create from a
      snapshot with `sizeLocked` "gets the size of the sandbox the snapshot
      was saved from, the only size such a create may name, and the create
      is refused with `403 spec_not_allowed` while the plan does not offer
      that size". Of the request field `vcpus`, it says: "any other is `400
      spec_not_allowed` stating the snapshot's size, and that size is `403
      spec_not_allowed` while the org's plan does not offer it (upgrade the
      plan)."
    - Text:

      ```text
      A create from a `sizeLocked` snapshot gets the size of its source.
      InstaBox refuses another size with `400 spec_not_allowed`, and it refuses
      the size of the source with `403 spec_not_allowed` while the plan does not
      offer that size.
      ```

- **Problem:** Eleven passages of six docs disagree with the code, or miss a
  rule that it follows. For example, `docs/instabox-runtime.md:102-104`
  gives `Failed` for a one-shot machine that InstaBox suspended for
  idleness, and the code gives `Paused`. `docs/instabox-adapter.md:203-205`
  gives `TrialAutoStopRequired` for a `403` of a one-shot snapshot create of
  4 vCPUs and 8 GiB, and the code gives `PlanRequired`.
- **Impact if no action:** A runtime access gate that follows the runtime
  doc refuses a machine that inspection reports as `Paused`. Callers that
  follow the other docs expect wrong refusals, wrong snapshot names, and
  the adoption of a snapshot from the earlier inventory. The fix grows
  while it waits, because the InstaBox runtime gate, which is not built
  yet, and each consumer that adopts the adapters, such as Juno, can copy
  the wrong rules.
- **Root question:** How do the doc bodies and the code come to state the
  same rules for host suspends of one-shot machines, InstaBox create
  refusals and failures, and snapshot names and recovery?
- **Options:**
  - **A.** Apply the text of each entry above. Effort: Medium.
    - In the same change, split each doc that then passes the 250-line
      target of the `documentation` skill into linked pages. `wc -l`
      measures a doc. On 3 December 2026, `docs/boat-adapter.md` was at the
      target, and `docs/instabox-adapter.md` and `docs/e2b-adapter.md` were
      past it.
    - In the same change, update each citation of a changed doc in
      `plans/follow-ups/`. Search each changed doc path, for example with
      `grep -rn 'docs/e2b-adapter.md' plans/follow-ups/`, and read each
      hit. Some hits give lines without a colon, such as "lines 418-443" or
      "at lines 24-27 and 145-147", and some store a doc line count, such
      as "has 493 lines".
  - **B.** Change the code so that only `memory_pressure` wakes a one-shot
    machine, and `idle` gives `Failed` (`observation.rs:45`). Then apply A,
    with entries 1 and 2 naming only low host memory and the trigger
    `memory_pressure`. Change the `idle` cases of
    `crates/sandbox-instabox/tests/instabox_control/one_shot_suspend_tests.rs`
    and `one_shot_transition_tests.rs`. Reason: `idle` reaches a valid
    one-shot machine only after an outside change, because the lifetime
    evidence requires `autoSuspendAfterSeconds: null`. The words of decision
    9 name host reasons and a memory-pressure pause. Cost: it reverses the
    design call of 3 December 2026 that the built code and its tests
    follow. Effort: Medium.
- **Left out:**
  - Rules only in the crate READMEs: the protocol docs stay wrong, and the
    `documentation` skill requires them to match the code.
  - A lifetime refusal for a `403` of a snapshot create: it reverses the
    status rule of decision 10, and the OpenAPI document shows that such a
    `403` can be a plan-size refusal.
  - The correlation name as the provider name again: it reverses the
    shared snapshot rule of decision 14.
  - A status-line entry: a status line names only behaviour that is not
    built yet, and this code is built.
- **Wider fix:** None. The `documentation` skill already requires a
  protocol doc to change with the behaviour. These passages lag because of
  the brief of one branch, not because a rule is missing.
- **Previous examples:** Commit `04d17c4` of 3 December 2026 aligned the
  InstaBox docs with the merged control plane. Commit `68b46f0` of
  1 December 2026 corrected which InstaBox create refusals enter recovery.
- **Related:**
  - `plans/follow-ups/instabox-refusals-ignore-reason.md`: the same doc,
    `docs/instabox-adapter.md`, which the first body edit splits. The first
    change that lands splits it, and the other updates its citations.
  - `plans/follow-ups/docs-miss-decisions-in-force.md`: it owns the split
    of `docs/e2b-adapter.md`, and it adds a sentence in the same section as
    entry 6, "Transport And Reconciliation", after the sentence that ends
    at line 148. The first change that lands splits the doc. The edits do
    not conflict.
  - `plans/follow-ups/e2b-image-commands-skip-early-validation.md`,
    `plans/follow-ups/e2b-scrub-pkill-matches-own-shell.md`, and
    `plans/follow-ups/image-scrub-file-steps-undocumented.md`: the same
    paragraph of `docs/e2b-adapter.md`, lines 418-443, as entry 7. The
    edits do not conflict.
  - `plans/follow-ups/adapter-docs-omit-size-selection-rules.md` and
    `plans/follow-ups/boat-create-confirms-unseen-settings.md`: each also
    makes `docs/boat-adapter.md` longer than its 250-line target. The first
    change that lands splits it.
  - `plans/follow-ups/follow-ups-cite-pre-split-contract.md`: the same
    cause, doc edits and splits that make item citations stale. Option A
    here stores no doc line count, as its option A asks.
  - `plans/follow-ups/backend-unavailable-doc-names-only-outage.md`: its
    option A names the main causes of `BackendUnavailable`. Entry 1 adds a
    failed trigger read, which is a failed provider read. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-suspend-trigger-reads-lack-budget.md`: the
    same trigger read. A change of the trigger source there keeps the
    trigger set that this item settles. Neither item waits for the other.
  - `plans/follow-ups/recovery-of-earlier-snapshots-unguarded.md`: entry 8
    states the rule of the shared capture step. If the user chooses its
    option A, `docs/sandbox-conformance.md` also states the new check.
  - `plans/follow-ups/snapshot-inventory-drops-earlier-names.md`: its fix
    changes Boat and E2B inventory, so it updates entries 5, 6, and 9, or
    the doc passages when this item is gone.
  - `plans/follow-ups/instabox-inherited-size-refusal-misclassified.md`: its
    options D and E change the refusal rules next to entries 3 and 4, and E
    also changes the first sentence of entry 4. Entry 11 states the provider
    fact behind that item.
  - `plans/follow-ups/instabox-unknown-lifetime-stays-usable.md`: its option
    C adds a rule to the section "Lifetimes" of `docs/instabox-adapter.md`,
    the doc of entries 3, 4, 10, and 11. The first body edit splits that
    doc.
  - `plans/follow-ups/instabox-joined-resume-loses-retry-timing.md`: both
    items edit `docs/instabox-runtime.md`. That item ends the entry of its
    status line, and entries 1 and 2 here replace two body paragraphs. The
    edits do not conflict.
- **Recommendation:** A. It keeps the built and tested code, which applies
  the wake rule of decision 9 to `idle` through the design call of the same
  day, so it needs no new user decision. B also fits decision 9, whose words
  name host reasons and a memory-pressure pause.
- **Action:** fix after merge, apply A, because the owner's brief for the
  branch that changed the code allowed only status-line edits in `docs/`.
