# Boat deletion proofs accept positional JSON arrays

- **Severity:** High. **Likelihood:** Rare. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 2. The check of
  finding 401 listed it outside the scope, because that branch changes no
  Boat code.
- **Location:** `crates/sandbox-boat/src/control/deletion.rs:34-92`,
  `crates/sandbox-boat/src/control/payload.rs:105-133`,
  `crates/sandbox-boat/src/control/refusal.rs:92-93`,
  `crates/sandbox-boat/src/control/snapshots.rs:75-100`,
  `crates/sandbox-boat/tests/boat_control/acknowledgment_tests.rs:55`,
  `docs/boat-adapter.md:233-239`.
- **Reason:** The Agent37 branch that found it does not change Boat code,
  and each fix adds a new refusal of Boat replies that pass today.

- **Terms:**
  - **Deletion proof:** the provider reply that lets an adapter report a
    deletion as complete, so that the caller drops its reference.
  - **Positional reply:** a JSON array that a decoder that `serde` derives
    for a Rust struct maps to the struct fields in their declared order,
    with no field names.
- **Background:**
  - `docs/boat-adapter.md:233-239` says that destruction "completes only
    after a confirmed completed response or terminal 404".
  - Sandbox deletion decodes each `200` or `202` body into
    `DeletionEnvelope`, with the fields `ok`, `type`, and `operation`, and
    the nested `DeletionOperation`, with `id`, `kind`, `targetId`, and
    `status` (`deletion.rs:34-75`). It completes when `ok` is true, the type
    is `deletion.operation` or `sandbox.deleting`, the operation kind is
    `sandbox`, the target is the requested ID, the operation ID is a
    37-character `bdop_` ID that stays the same across repeated replies, and
    the status is `completed` (`deletion.rs:36-56`, `:86-92`).
  - Saved snapshot deletion decodes each `200` body into `SavedDeleted`,
    with `ok`, `type`, `name`, and `status` (`payload.rs:105-112`). It
    completes when `ok` is true, the type is `snapshot.saved.deleted`, the
    name is the requested name, and the status is `deleted`
    (`snapshots.rs:91-99`).
  - Both structs derive `Deserialize` with no `flatten` field and no
    object-only form. `payload::decode` passes the body straight to
    `serde_json::from_slice` (`payload.rs:121-126`). The create reply uses
    the same function through `decode_mutation` (`payload.rs:128-133`,
    `crates/sandbox-boat/src/control/sandboxes.rs:47`). Boat error replies
    decode outside it (`refusal.rs:92-93`). A derived struct
    decoder also accepts a JSON array and reads the fields by position. So
    `[true,"snapshot.saved.deleted","<name>","deleted"]` decodes as a
    deletion of that snapshot. The sandbox route accepts the same shape,
    with a nested array for the operation.
  - Review round 2 of the Agent37 branch on 3 December 2026 probed the
    Agent37 deletion struct of the same kind, with the locked `serde`
    1.0.229 and `serde_json` 1.0.154. It decoded
    `["box0000001",null,true]` as a deletion of instance `box0000001`. A
    probe of the same day, outside the repository, used copies of the two
    Boat structs with the same attributes and versions. It decoded
    `[true,"deletion.operation",["bdop_0123456789abcdef0123456789abcdef","sandbox","bx_22222222","completed"]]`
    as a completed deletion of sandbox `bx_22222222`, and
    `[true,"snapshot.saved.deleted","exact-name","deleted"]` as a deletion
    of the snapshot `exact-name`.
  - Commit `244d4bb` of 3 December 2026 fixed the Agent37 adapter. Its
    decoder refuses a reply whose first non-blank byte is not `{`, and then
    decodes the original bytes, so that a repeated key still fails
    (`crates/sandbox-agent37/src/reply.rs:1-23`).
  - A one-variant untagged enum whose variant holds the named fields itself
    (a struct variant) refuses an array and still accepts added fields, as
    `crates/sandbox-agent37/src/trusted_runtime/screen_resize.rs:59-67`
    uses it. A variant that wraps the struct (a newtype variant) still
    accepts an array. A probe of 3 December 2026 with the same versions
    showed both results.
  - The existing Boat test
    `wrong_deletion_target_status_or_saved_ack_never_confirms_completion`
    (`acknowledgment_tests.rs:55`) sends a wrong target, a wrong status, and
    a wrong kind. Each of these replies is an object. No test sends an
    array.
- **Problem:** Both Boat deletion decoders accept a positional JSON array:
  the probe decoded `[true,"snapshot.saved.deleted","exact-name","deleted"]`
  as a deletion of the snapshot `exact-name`. A reply with no named field
  can then complete a sandbox or snapshot deletion.
- **Impact if no action:** The caller can drop its reference without proof
  that Boat deleted the resource. The sandbox or the saved snapshot can
  stay and keep billing.
- **Root question:** How does a Boat deletion reply prove the deletion with
  named fields only?
- **Options:**
  - **A.** Make `payload::decode` refuse a body whose first non-blank byte is
    not `{`, then decode the original bytes. Each Boat control reply that
    `payload::decode` reads must then be an object, the create reply
    included. Error replies keep their own decoder. Add one array case for
    each deletion route to the acknowledgment test. Effort: Small. A later
    Boat route with a documented top-level array needs its own decoder.
  - **B.** Give only the two deletion structs an object-only form: a
    one-variant untagged enum whose variant holds the named fields, not a
    variant that wraps the struct. Add the same two cases. Effort: Small.
    Other Boat replies keep accepting arrays.
  - **C.** Move the object-only decoder of the Agent37 adapter into a shared
    crate and use it in both adapters. Effort: Medium. It adds a shared
    module that the adapters must agree on.
- **Left out:**
  - Decode through `serde_json::Value` first: `Value` keeps only the last of
    two repeated keys, so it defeats repeated-key checks.
  - A read of the resource after each success reply: it adds a request to
    each deletion, and a pending deletion proves nothing.
- **Wider fix:** A. One object rule then covers each Boat control reply that
  `payload::decode` reads, also the deletion proof of a later route.
- **Previous examples:** The Agent37 deletion decoder accepted the same
  array shape until commit `244d4bb` of 3 December 2026. The copied
  trusted helpers accept a JSON array as a read header and as a supervisor
  event line too:
  `plans/follow-ups/copied-helper-defects-found-by-agent37.md`.
- **Related:**
  - `plans/follow-ups/shared-deletion-proof-rule.md`: its option A makes
    named fields part of the shared deletion proof. Boat meets that rule
    only after this fix. Neither item waits for the other.
  - `plans/follow-ups/copied-helper-defects-found-by-agent37.md`: the same
    class, a derived decoder that accepts an array, in the copied read
    header and supervisor event decoder. Neither item waits for the other.
  - `plans/follow-ups/boat-create-confirms-unseen-settings.md`: the same
    decoder. Option A here makes the create reply, which
    `payload::decode` reads through `decode_mutation`, refuse an array. The
    changes do not conflict. Neither item waits for the other.
- **Recommendation:** A. It costs the same as B and closes the class for
  each Boat control reply that `payload::decode` reads.
- **Action:** ask the user, because A and B add a new refusal of Boat
  replies that the adapter accepts today.
