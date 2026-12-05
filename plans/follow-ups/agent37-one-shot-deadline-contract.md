# Shared contract lacks adapter-built one-shot deadlines

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Docs or spec.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. It records decision 3 of the
  Agent37 adapter plan, "One-shot lifetime", of 2 December 2026, the shared
  contract rule that its options check proposed, and the read-before-refuse
  rule of the review of the resumable and snapshot lane.
- **Location:** `docs/sandbox-contract.md:47-51`,
  `docs/sandbox-contract.md:85-112`,
  `crates/sandbox-interface/src/lifetime.rs:7-11`,
  `crates/sandbox-interface/src/lifetime.rs:17`,
  `docs/agent37-adapter.md:361-411`, `docs/agent37-adapter.md:27`.
- **Reason:** The Agent37 adapter plan did not allow a change of
  `docs/sandbox-contract.md`, so the adapter shipped its deadline with the
  conflict named in its own doc.

- **Terms:**
  - **One-shot sandbox:** a sandbox created with
    `SandboxLifetime::OneShot { max_lifetime }`. It never pauses, and the
    consumer should destroy it when its work ends.
  - **Provider net:** the Agent37 create settings of a one-shot sandbox:
    `auto_sleep: true`, `idle_timeout_seconds` equal to the larger of 300 and
    the lifetime, and `auto_delete_seconds: 3600`.
  - **Watchdog:** a root process that each trusted bootstrap of a one-shot
    Agent37 sandbox starts. It ends every workload process at the deadline
    and keeps ending them after it.
- **Background:**
  - `docs/sandbox-contract.md:90-91` says: "`OneShot { max_lifetime }` never
    pauses or resumes. It runs until explicit destruction or the original
    provider deadline ends the sandbox."
  - The doc comment of `SandboxLifetime` says that "the provider destroys it
    when `max_lifetime` expires if the consumer does not"
    (`crates/sandbox-interface/src/lifetime.rs:9-11`). The variant comment
    says "Stay running until explicitly destroyed or the provider timeout
    expires" (`:17`).
  - `docs/sandbox-contract.md:99-103` names only the E2B and Boat maximums and
    links only their contracts. `:47-51` names only E2B and Boat as the
    providers whose behaviour the capability split keeps.
  - Agent37 never deletes a running instance. Its auto-delete clock runs only
    while an instance sleeps or is stopped, and Agent37 deletes the instance
    within an hour after that time runs out. A wake resets the clock.
  - The one-shot lifetime decision of 2 December 2026 chose an adapter-built
    deadline. The maximum lifetime is 86,400 seconds. The deadline is the
    instance's `created` time plus the lifetime from its metadata.
    - Create sends the provider net
      (`crates/sandbox-agent37/src/backend/validation.rs:21`, `:40-46`). So the
      instance cannot sleep for idleness before its deadline.
    - The watchdog ends the workload at the deadline.
    - A runtime call reads the instance first. A snapshot capture reads the
      template name and then the source. After the deadline, the adapter
      sends no exec, link request, or capture request after those reads.
      It returns `SandboxStateConflict { state: Destroying }`, and a failed
      read returns its own error
      (`crates/sandbox-agent37/src/backend/access.rs:109-115`).
    - Inspection and inventory report `Destroying`
      (`crates/sandbox-agent37/src/backend/mapping.rs:44-53`, `:114-117`).
    - Since commit `a52a943` of 3 December 2026, the read after an exec
      answer that shows that the instance is not running also maps a
      `deleting` instance to `SandboxStateConflict { state: Destroying }`,
      the same result as a passed deadline. Only a process stream tells
      the two apart: a passed deadline ends it with `DeadlineExpired`, and
      a deletion ends it with `TransportFailure`
      (`crates/sandbox-agent37/src/process/reader.rs:250-255`).
    - Every embed link of the sandbox expires by the deadline, and API reads do
      not count as Agent37 activity. So nothing that the adapter sends keeps
      an abandoned instance awake.
  - Agent37 then sleeps the abandoned instance within one idle timeout of its
    last activity, and it deletes the instance one to two hours after the
    sleep. After the deadline, the instance can bill compute for up to its
    idle timeout, which is at least 300 seconds and at least one more
    lifetime. It bills its disk until the deletion.
  - The decision rejected these alternatives:
    - Refusing `OneShot`. It also blocks the shared resumable probe, because
      that probe creates a one-shot sandbox.
    - A deadline without the provider net. It bills an abandoned sandbox
      without limit.
    - A deadline with the watchdog only. It still bills compute without
      limit.
  - `docs/agent37-adapter.md`, section "Lifetimes", lines 361-411, states the
    built deadline and says: "This differs from the shared contract, in which
    the provider deadline ends the sandbox." Its "Remaining Gaps" table lists
    the deletion of a one-shot sandbox at its deadline as a gap (line 27).
- **Problem:** The shared contract and the interface doc comment say that the
  provider ends a one-shot sandbox at its deadline
  (`docs/sandbox-contract.md:90-91`, `lifetime.rs:9-11`). On Agent37, the
  adapter ends the work at the deadline, and Agent37 deletes the instance
  one to two hours after it sleeps (`docs/agent37-adapter.md`, section
  "Lifetimes"). The contract has no rule for that case and does not name
  Agent37.
- **Impact if no action:** A consumer that reads only the shared contract
  expects the resource and its bill to end at the deadline. The next adapter
  without a provider deadline has no shared rule to follow.
- **Root question:** How does the shared contract define the end of a
  one-shot sandbox when the provider cannot delete it at its deadline?
- **Options:**
  - **A.** Add a rule for adapter-built deadlines to Sandbox Lifetimes, and
    name Agent37 there. Effort: Small for the shared contract, and Medium
    with the split of the Agent37 doc that its last step needs.
    - When the provider cannot end the sandbox at its deadline, the adapter
      must end every workload process at the deadline and keep it ended.
    - After the deadline, each call reads the provider state and then sends
      no runtime, link, or capture request. It returns
      `SandboxStateConflict { state: Destroying }`, and a failed read returns
      its own error. Inspection and inventory report `Destroying`.
    - Nothing that the adapter sends after the deadline may keep the
      resource alive.
    - The adapter doc states when the provider removes the resource, how
      long it can bill, and how long its data stays.
    - Name the Agent37 maximum of 86,400 seconds in `:99-103`, and add Agent37
      to the providers of `:47-51`, with links to its contract.
    - Change the two doc comments in `lifetime.rs` to say that the provider
      or the adapter ends the sandbox at the deadline. No trait or type
      changes.
    - Remove the sentence "This differs from the shared contract" from the
      Agent37 doc. That doc has 964 lines, so the `documentation` skill
      requires its split in the same change, unless
      `plans/follow-ups/agent37-adapter-doc-split.md` lands first.
    - The edit moves lines of Sandbox Lifetimes that other items cite.
      Update each citation in the same change, as the `plans` skill
      requires:
      `plans/follow-ups/resumable-probe-one-shot-checks-untested.md:25`
      (`docs/sandbox-contract.md:109-111`),
      `plans/follow-ups/follow-ups-cite-pre-split-contract.md:164` and
      `:167` (`:90` and `:109-111`), and
      `plans/follow-ups/boat-control-create-lifetime-from-labels.md:75`
      (`:105-107`).
  - **B.** Name Agent37 in the contract as an exception that links its doc,
    with no general rule. Effort: Small. The next adapter of this kind needs
    its own exception.
  - **C.** Change nothing, and keep the conflict in the Agent37 doc only.
    Effort: Small.
  - **D.** Add an adapter method outside the shared traits that lists the
    managed instances and destroys each one-shot instance of the deployment
    past its deadline. The composition root runs it on a schedule. Effort:
    Medium. It needs a scheduler in each deployment, a public method that
    deletes, and a clock-skew margin. It can combine with A.
- **Left out:** Refusing `OneShot` on Agent37: the one-shot lifetime
  decision of 2 December 2026 rejected it, because it also blocks the
  shared resumable probe, and that reason still holds.
- **Wider fix:** A. One shared rule covers each later adapter whose provider
  cannot delete at the deadline.
- **Previous examples:** None found. E2B and Boat both delete at the
  provider deadline.
- **Related:**
  - `plans/follow-ups/agent37-live-suite-first-run.md`: a live run shows
    the real sleep and deletion times that the Agent37 doc must state.
    Neither item waits for the other.
  - `plans/follow-ups/contract-sandbox-absence-not-found.md`: both edit
    `docs/sandbox-contract.md`. Option A here makes
    `SandboxStateConflict { state: Destroying }` the result of a passed
    deadline, and a deleting Agent37 instance gives the same result. Give
    the two rules one wording. Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: option A edits the doc
    that it splits. Do the split first, or in the same change.
  - `plans/follow-ups/agent37-exec-wake-deleted-sandbox.md`: a weaker link,
    the same one-shot rules of `docs/sandbox-contract.md`. Its option E adds
    an Agent37 exception for a one-shot wake that loses processes. If the
    user chooses that option, write both contract changes together. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: its option E
    adds a shared one-shot expiry rule to `sandbox-interface`. This item adds
    a shared rule for adapters that end one-shot work themselves. Write both
    rules in one change if both are chosen. Neither item waits for the other.
- **Recommendation:** A. It states the rule once, matches what the Agent37
  adapter already does, and changes no type.
- **Action:** ask the user, because A changes a requirement of the shared
  contract, `docs/sandbox-contract.md:90-91`, and no recorded user decision
  covers that change.
