# Bundle digest is not bound to sent bytes

- **Severity:** Medium. **Effort:** Medium. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Test.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 2, finding 107. The
  final call fixed the InstaBox fake in the branch with option C of the check
  of finding 107 and split off option D of that check. Option E also comes
  from that check. The options keep these letters.
- **Location:** `crates/sandbox-runtime-assets/src/trusted_runtime/command.rs:49-105`
  (`loader`, `detached_supervise`, `assemble_inline`, and `terminal_launch`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/attach.rs:31-50`
  (`command`), `crates/sandbox-runtime-assets/src/trusted_runtime/staged.rs:11-26`
  (`StagedPayload`), `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`
  (`Attempt::prepare`), `crates/sandbox-boat/src/trusted_runtime/attempt.rs:63-75`,
  `crates/sandbox-runtime-assets/tests/trusted_runtime/fixture.rs:106-115`,
  and `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/loader.py:64-82`.
- **Reason:** The fix changes the shared `loader` and `terminal_launch`
  builders and the Boat attempt, which the branch that found the gap kept
  unchanged.

- **Terms:**
  - **Bundle:** the staged `bundle.json` of an attempt, with the helper
    sources and the manifest.
  - **Bundle digest:** the SHA-256 of the bundle bytes. Each loader command
    names it, and the loader refuses a bundle whose bytes have another digest.
  - **Loader builders:** the functions of the shared crate that build the
    shell command of each trusted helper action.
- **Background:**
  - The loader checks the digest of the bundle bytes against the digest word
    of each command, and it exits 49 when they differ (`loader.py:64-82`).
  - Each adapter computes the digest beside the bytes that it sends. InstaBox
    does it in `Attempt::prepare`, and Boat does it in its attempt
    constructor (`crates/sandbox-boat/src/trusted_runtime/attempt.rs:63-75`).
  - The loader builders take the digest as a plain `&str`: `command::loader`,
    `detached_supervise`, `assemble_inline`, `terminal_launch`
    (`command.rs:49-105`), and `attach::command` (`attach.rs:31-50`).
  - The branch that found the gap added three of these five builders:
    `detached_supervise` and `attach::command`, in the new file `attach.rs`,
    in commit `6ce8785`, and `assemble_inline` (`command.rs:80-82`) in commit
    `bcd85fc`. It kept `loader`, `terminal_launch`, and the Boat attempt
    unchanged.
  - The fix gets harder later. Each new caller of the `&str` builders adds a
    call site that D must change. The branch that found the gap added three
    such builders and their InstaBox callers.
  - `StagedPayload::new` already binds a size and a digest to the payload
    bytes of a file write (`staged.rs:11-26`). Nothing binds the bundle
    digest in the same way.
  - The review check of this gap ran mutants in scratch copies of commit
    `246ca1c`. A fixed digest in the InstaBox `Attempt` passed all 18 lib
    tests and all 181 fake-server tests of the crate. A fixed digest in the
    Boat attempt passed all 44 Boat lib tests and all 164 Boat fake-server
    tests.
  - Review round 2 fixed the InstaBox fake. It keeps the digest of the exact
    bundle bytes that it receives, from stdin and from the staged upload. It
    answers a command with another digest as the loader does, with exit 49.
    The Boat fake keeps the gap, which
    `plans/follow-ups/boat-fake-accepts-wrong-bundle-digest.md` records.
  - The shared real-account fixture builds its bundles from raw JSON bytes
    (`fixture.rs:106-115`).
  - On 1 December 2026 the user chose one shared copy of the provider-neutral
    helpers, because "one copy keeps fixes in step".
- **Problem:** No type ties the digest that a helper command names to the
  bundle bytes that the adapter sends. A wrong digest fails only in a real
  sandbox, and a fake catches it only when it checks the digest itself.
- **Impact if no action:** A change can make the production loader refuse
  every helper command while the adapter tests of a fake that ignores the
  digest stay green, as the Boat fake does today.
- **Root question:** How does each adapter name, in every helper command,
  only the digest of the bundle bytes that it sent?
- **Options:**
  - **D.** Bind the digest to the sent bytes in the shared crate. Effort:
    Medium.
    - Add a type to `sandbox-runtime-assets` that holds the encoded bundle
      bytes and a digest value that only it makes from those bytes.
    - The loader builders take that digest value instead of `&str`, and each
      adapter sends the bytes of the same value.
    - The type needs a constructor from bytes, because the real-account
      fixture builds bundles from raw JSON.
    - Cost: it changes the public builder signatures, the Boat attempt, and
      the shared tests. It does not catch the digest of the bundle of another
      attempt, which the fake check catches.
  - **E.** Run the exec commands of the fake-server probes in a disposable
    guest, a container or a VM with the InstaBox layout, `sudo`, and the
    shared helpers. Then the real loader checks each digest. Effort: Large.
    - Cost: it needs infrastructure that the default gate does not have.
- **Left out:**
  - A digest check in each fake alone. It catches a wrong digest only in the
    tests that a fake runs, and only for an adapter whose fake checks it.
    The branch keeps it for InstaBox as the regression check, and
    `boat-fake-accepts-wrong-bundle-digest.md` ports it to Boat.
  - A run of the real bootstrap on the test host. It writes the real X lock
    files of display `:1`, masks host units, and creates the workload
    account, which a test must never do on that host.
  - Commands that carry no digest. The digest is the only end-to-end binding
    between the bundle of an adapter and its commands.
- **Wider fix:** D. A type that cannot hold the digest of other bytes removes
  the wrong case for every loader action, every delivery path, and both
  adapters.
- **Previous examples:** `StagedPayload::new` binds the digest of a file
  payload to its bytes. Review round 2 of the same branch found the gap in
  the InstaBox fake.
- **Related:**
  - `plans/follow-ups/boat-fake-accepts-wrong-bundle-digest.md`: the same
    gap in the Boat fake. D removes the cause in the product code, and that
    item adds the fake check as a regression check. Neither item waits for
    the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    file, `command.rs`. Its option D replaces the launcher builder `python`,
    and D here changes the signatures of the loader builders. Whichever item
    lands second keeps the change of the other. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: a
    weaker link, the same function, `Attempt::prepare` of
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`. D changes how
    it builds the bundle digest, and option E of that item makes it return
    an armed owner. The changes do not conflict.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: a weaker
    link, the same function, `Attempt::prepare` of
    `crates/sandbox-instabox/src/trusted_runtime/attempt.rs`. Its option B
    moves the boundary preparation out of that function, and D here changes
    how it binds the bundle digest. Whichever item lands second keeps the
    change of the other. Neither item waits for the other.
- **Recommendation:** D. It makes a wrong digest impossible to build, for
  both adapters, with no new infrastructure.
- **Action:** fix after merge, apply D, because D changes the shared
  `loader` and `terminal_launch` builders and the Boat attempt, which the
  branch that found the gap kept unchanged.
