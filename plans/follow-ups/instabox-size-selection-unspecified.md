# InstaBox protocol omits the size selection rules

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-control-plane-5t45`, review finding 15.
- **Location:** `docs/instabox-adapter.md:71` (Creation And Recovery, the
  bullet "The configured template and the selected size, or the selected
  snapshot.") and `:191-194` (Saved Snapshots, the `sizeLocked` rule),
  `crates/sandbox-instabox/src/size.rs:37-61` (`InstaboxSize::provider_name`
  and `FromStr`), `crates/sandbox-instabox/src/backend/validation.rs:156-165`
  (`select_size`), and `crates/sandbox-instabox/README.md:68-75` (Behaviour
  At The Boundary).
- **Reason:** The recommended text makes the size name format and the
  refusal of every resource-amount selection protocol requirements, and the
  user reviews each new requirement.

- **Terms:**
  - **Provider size:** a `SandboxSizeSelection::ProviderSize` name. Account
    capacity returns one name for each size that the account offers, except
    the sizes with GPUs (`backend/capacity.rs:35`).
  - **Resource amounts:** a `SandboxSizeSelection::Resources` selection,
    which gives vCPU, memory, and disk amounts.
  - **`spec_not_allowed`:** the InstaBox refusal code for a machine size, an
    idle time, or a restore that the plan of the account does not allow.
- **Background:** The shared contract lets a create select a provider size or
  request vCPU, memory, and disk amounts, and keeps a typed refusal for an
  unsupported size or resource request (`docs/sandbox-contract.md:59-63`).
  The shared type calls a provider size an "opaque size name interpreted only
  by the selected provider" (`crates/sandbox-interface/src/capacity.rs:6-7`).
  The InstaBox adapter names each size `<vcpus>vcpu-<memMiB>mib`, for example
  `4vcpu-8192mib`, in account capacity and in the `sandbox.size` label of a
  create that sends a size. Create parses a `ProviderSize` with the canonical
  `FromStr` of `InstaboxSize` and sends it without a check against the
  account. It refuses every other name and every `Resources` selection with
  `UnsupportedSizeSelection` before provider access. A template create
  without a selection sends the profile size, and a snapshot create sends a
  size only when the request selects one.
- **Problem:** The crate README states the name format and the refusal of
  resource amounts (`crates/sandbox-instabox/README.md:68-75`), but Creation
  And Recovery in `docs/instabox-adapter.md` says only "the selected size".
  Saved Snapshots states one more size rule: a create from a `sizeLocked`
  snapshot gets the size of its source, and InstaBox refuses another size
  with `spec_not_allowed` (`:191-194`). A well-formed name that the account
  does not offer is sent, and InstaBox refuses it with `spec_not_allowed`.
  Until the open decision on the InstaBox refusal codes `spec_not_allowed`,
  `template_not_allowed`, `template_job_only`, and `template_limit` is
  answered, the adapter treats that refusal as delivery-ambiguous.
- **Screenshot:** The rendered InstaBox adapter contract showed the Creation
  And Recovery bullet "The configured template and the selected size, or the
  selected snapshot." in a box. The bullet names no size rule.
- **Impact if no action:** A caller that reads only the protocol can send a
  resource-amount selection that the adapter refuses, or guess an invalid
  provider name.
- **Root question:** Which size selections does an InstaBox create accept,
  and what does each other selection return?
- **Options:**
  - **A.** Put the name format and the typed refusal in the protocol, and
    keep a usage example and a link in the crate README. Cost: the text says
    that every unaccepted selection gets a local typed refusal, which is
    false for a well-formed name that the account does not offer.
    Effort: Small.
  - **B.** Support resource amounts through a configured size catalogue with
    disk amounts. Cost: new configuration and validation, and the catalogue
    can drift from the account. Effort: Large.
  - **C.** A, corrected. In Creation And Recovery, replace the size part of
    the source bullet with these rules: a template create sends the selected
    size, or the profile size; a snapshot create sends a size only when the
    request selects one, and the `sizeLocked` rule of Saved Snapshots stays;
    a `ProviderSize` names a size as `<vcpus>vcpu-<memMiB>mib`, the form of
    each account capacity offer, and create sends it without a check against
    the account; InstaBox refuses a size that the account does not offer
    with `spec_not_allowed`, and the refusal table gives that result; every
    other name and every resource-amount selection fail with
    `UnsupportedSizeSelection` before provider access. Add a Remaining Gaps
    row for resource-amount selection with its reasons: the size fixes the
    disk, so a create can name only that disk; a read of the account sizes
    before create breaks the shared rule against a fallible read before
    create; a configured size list can drift. The crate README links to the
    protocol. Cost: the name format becomes a requirement that the code must
    keep, although the shared type calls the name opaque. Effort: Small.
  - **D.** C without the name format, so that callers treat account capacity
    names as opaque, as the shared type says. Cost: a caller cannot build a
    name for a size that capacity did not list. Effort: Small.
- **Left out:** A read of the account sizes before create breaks the shared
  rule against a fallible read before create
  (`docs/sandbox-contract.md:186-188`). Sending the requested amounts as
  exact fields fails, because the size fixes the disk. A README-only rule
  leaves the protocol without it.
- **Wider fix:** None, because the `documentation` skill already puts
  caller-visible requirements in the protocol doc.
- **Previous examples:** `plans/follow-ups/adapter-docs-omit-size-selection-rules.md`
  records the same gap in the E2B and Boat protocol docs.
- **Related:**
  - `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md` describes
    the open decision on the four refusal codes, which decides the
    `spec_not_allowed` result. C links to the refusal table, so this item
    does not wait for that decision.
  - `plans/follow-ups/adapter-docs-omit-size-selection-rules.md` holds the
    same gap in the E2B and Boat docs.
  - `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`
    changes Saved Snapshots, which holds the `sizeLocked` rule.
  - `docs/instabox-adapter.md` has 310 lines, past the 250-line target of
    the `documentation` skill, so the first change that edits its body
    splits it into linked pages. The effort grades leave that split out.
    These items also change that doc:
    `plans/follow-ups/instabox-restore-failure-result.md`,
    `plans/follow-ups/instabox-failed-resume-loses-retry-timing.md`,
    `plans/follow-ups/instabox-refusals-ignore-reason.md`,
    `plans/follow-ups/instabox-quota-exceeded-names-no-limit.md`,
    `plans/follow-ups/instabox-one-shot-lifetime-unverified.md`,
    `plans/follow-ups/instabox-snapshot-recovery-adopts-foreign-snapshot.md`,
    and `plans/follow-ups/instabox-large-snapshot-inventory.md`.
- **Recommendation:** C. It gives each selection its true result, and the
  name format is also the format of the `sandbox.size` label that recovery
  reads for a create that sends a size. Use D if the name must stay opaque.
- **Action:** ask the user, because C makes the size name format and the
  refusal of every resource-amount selection new protocol requirements.
