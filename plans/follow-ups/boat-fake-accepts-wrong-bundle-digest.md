# Boat fake accepts a wrong bundle digest

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Test.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 2, a problem outside
  the scope that the check of finding 107 found. Option A comes from
  finding 107, and option C from its check, both applied to the Boat fake.
  The options keep these letters.
- **Location:** `crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:31-80`,
  `crates/sandbox-boat/tests/boat_control/support/terminal_routes.rs:86`,
  `crates/sandbox-boat/src/trusted_runtime/attempt.rs:63-75`, and
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:79-97`.
- **Reason:** The Boat fake is outside the diff of the branch that found the
  gap.

- **Terms:**
  - **Bundle digest:** the SHA-256 of the bytes of the staged `bundle.json`
    of an attempt. Each loader command names it, and the production loader
    refuses a bundle whose bytes have another digest.
  - **Boat fake server:** the local TLS server under
    `crates/sandbox-boat/tests/boat_control/support/`. It answers Boat API
    and trusted-runtime requests in tests.
- **Background:**
  - The production loader reads the staged bundle, checks its owner and
    size, and refuses it with exit 49 when its SHA-256 differs from the
    digest word of the command (`loader.py:79-97`).
  - The Boat attempt computes the digest beside the bundle bytes that it
    uploads (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:63-75`).
  - The Boat fake splits each command and takes the attempt from the third
    word from the end (`runtime_routes.rs:31-55`). It stores each uploaded
    bundle by its attempt, without its digest (`runtime_routes.rs:75-80`).
    `terminal_routes.rs:86` checks only that the digest has 64 characters.
  - The review check of this gap ran a mutant in a scratch copy of commit
    `246ca1c`. A fixed digest at the Boat attempt passed all 44 Boat lib
    tests and all 164 Boat fake-server tests.
  - Review round 2 of branch `calummoore/instabox-runtime-base-ip5a` fixed
    the same gap in the InstaBox fake. It keeps the digest of the exact
    bundle bytes that it receives. It answers a command with another digest
    as the loader does, with exit 49, and it records the refusal. The
    InstaBox fake already answered a wrong payload digest in the same way.
  - The Boat fake already checks payload digests against its own SHA-256
    code (`runtime_routes.rs`).
- **Problem:** The Boat fake ignores the digest word of each loader command.
  A change that names a wrong bundle digest in a Boat helper command keeps
  every Boat test green.
- **Impact if no action:** The production loader could refuse every Boat
  helper command while the Boat fake-server probes still pass.
- **Root question:** How do the Boat tests prove that each helper command
  names the bundle that the adapter uploaded?
- **Options:**
  - **A.** Check the digest in one captured Boat helper command against the
    exact captured bundle bytes. Effort: Small.
    - Cost: it covers one call site only.
  - **C.** Make the loader dispatch of the Boat fake answer as the real loader
    does, as the InstaBox fake does since commit `f8f7956`. Effort: Small.
    - The InstaBox model: `loader_identity` parses the attempt and the digest
      of each loader command, and the fake answers a mismatch with exit 49
      and records `loader-refused`
      (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:104-116`
      and `:165-177`). `record_bundle` keeps the digest of the exact bundle
      bytes (`crates/sandbox-instabox/tests/instabox_control/support/runtime_state.rs:92-103`).
      The test
      `fake_loader_rejects_wrong_bundle_digest_for_inline_and_staged_attempts`
      (`crates/sandbox-instabox/tests/instabox_control/runtime_bundle_tests.rs:158`)
      proves it.
    - Keep the digest of the exact bytes of each uploaded bundle. Parse each
      loader command once for its attempt and digest. Answer a command whose
      attempt has no recorded digest, or whose digest differs, with exit 49,
      and record the refusal.
    - Keep every existing assertion of the fake, and see the fixed-digest
      mutant fail.
    - Cost: a regression reaches each test as a typed adapter error, not as
      an assertion at its own line.
- **Left out:**
  - An expected digest that each test declares. C checks the facts that the
    adapter itself sent, so no test needs a declaration.
  - A disposable guest that runs the real loader. It needs infrastructure
    that the default gate does not have.
  - A panic inside the fake on a wrong digest. The server task holds the
    fixture lock, so a panic there poisons that lock for the rest of the
    test.
- **Wider fix:** None here. The shared digest type of
  `plans/follow-ups/bundle-digest-not-bound-to-sent-bytes.md` removes the
  cause in the product code, and C stays as the regression check.
- **Previous examples:** Review round 2 of branch
  `calummoore/instabox-runtime-base-ip5a` fixed the same gap in the InstaBox
  fake, in commit `f8f7956`
  (`crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:104-116`).
- **Related:**
  - `plans/follow-ups/bundle-digest-not-bound-to-sent-bytes.md`: the
    structural fix of the same class for both adapters. Neither item waits
    for the other.
  - `plans/follow-ups/boat-conformance-fake-ignores-process-cwd.md`: the same
    Boat fake answers without a read of a request field, there the cwd. One
    branch can fix both. Neither item waits for the other.
  - `plans/follow-ups/tests-miss-argv-forwarding.md`: the same Boat fake
    ignores the command and the arguments. The changes do not conflict.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: a weaker
    link, the same fake lines
    (`crates/sandbox-boat/tests/boat_control/support/runtime_routes.rs:31-34`)
    and the same cause: the fake reads only the last fields of each command.
    That parse also ignores the bundle digest. The changes do not conflict.
- **Recommendation:** C. It binds every Boat loader action in every probe to
  the exact bytes that the adapter uploaded, with one change in the fake.
- **Action:** fix after merge, apply C, because the Boat fake is outside the
  diff of the branch that found the gap.
