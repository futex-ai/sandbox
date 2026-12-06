# Live setups default or print unreadable settings

- **Severity:** High. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Outside the scope.
- **Added:** 2026-12-04, from branch `calummoore/instabox-live-tests-7gkj`,
  review round 2: the Boat copy is in the review's list of problems outside
  the scope, and the E2B copy is a new problem of the finding check of
  finding 6. A fresh check of this item on the same day added the E2B key
  and screen-template reads and raised the severity from Medium to High.
- **Location:** `crates/sandbox-boat/tests/live_boat/support.rs:52-55`
  (`BOAT_API_KEY` and `BOAT_API_BASE`), and
  `crates/sandbox-e2b/tests/live_e2b.rs:24`, `:45`, `:57`, and `:77`
  (`E2B_API_KEY`), `:25` and `:46` (`E2B_TEMPLATE_ID`), and `:78-79`
  (`E2B_SCREEN_TEMPLATE_ID`).
- **Reason:** The fix changes the Boat and E2B live suites, and the branch
  that found the problem changes only the InstaBox live suite.

- **Terms:**
  - **Live setup:** the code of an ignored live test target that reads its
    settings from environment variables and builds the adapter for a paid
    run against the real provider.
- **Background:**
  - Each live suite reads a required key and optional overrides from the
    environment. Its screen test reads one more required setting.
  - The READMEs document two overrides: `BOAT_API_BASE` in
    `crates/sandbox-boat/README.md:374`, and `E2B_TEMPLATE_ID` in the root
    `README.md:231-232`, section "Optional Live E2B Tests".
  - The Boat setup reads `BOAT_API_BASE` with
    `env::var("BOAT_API_BASE").unwrap_or_else(|_| "https://boat.dev/api/v1".to_owned())`
    (`crates/sandbox-boat/tests/live_boat/support.rs:54-55`). `env::var`
    returns `NotUnicode` for a present value that is not UTF-8, and the
    fallback then uses the default origin.
  - The Boat setup reads `BOAT_API_KEY` with
    `map_err(|_| io::Error::other("BOAT_API_KEY is required"))` (`:52-53`), so
    a present key that is not UTF-8 reports a missing key.
  - The E2B live tests read `E2B_TEMPLATE_ID` with
    `unwrap_or_else(|_| "base".to_owned())` (`crates/sandbox-e2b/tests/live_e2b.rs:25`
    and `:46`), so an unreadable template ID selects the `base` template.
  - The four E2B live tests read `E2B_API_KEY` with
    `std::env::var("E2B_API_KEY").expect("E2B_API_KEY is required")`
    (`live_e2b.rs:24`, `:45`, `:57`, and `:77`). The screen test reads
    `E2B_SCREEN_TEMPLATE_ID` in the same way (`:78-79`).
  - `Result::expect` panics with the text `"{msg}: {err:?}"`.
    `VarError::NotUnicode(OsString)` derives `Debug`. So a present key that
    is not UTF-8 prints its bytes in the panic text.
  - The InstaBox live setup had the same fallbacks. Its review graded them
    Medium, because the run can spend money on a default that the operator
    did not choose. Its fix reads each setting through one reader,
    `optional_setting`
    (`crates/sandbox-instabox/tests/live_instabox/support.rs:104-113`). The
    reader returns no value for an absent variable. For a value that is not
    UTF-8, it returns an error that names the variable and holds no part of
    the value.
- **Problem:** The Boat and E2B live setups replace a present but unreadable
  setting with a default. The Boat setup reports an unreadable key as a
  missing key. The E2B live tests print a present but unreadable key in their
  panic text.
- **Impact if no action:** A paid Boat or E2B run can use the default origin
  or template in place of an unreadable value that the operator set. An E2B
  key with a byte that is not UTF-8 appears in the test output and in each
  log that keeps it.
- **Root question:** How does each live setup refuse a present but
  unreadable setting, without its value, so that a paid run never uses a
  default instead?
- **Options:**
  - **A.** Copy the InstaBox reader into the Boat and E2B live suites, and
    read every live setting through it. Effort: Small.
    - Copy `optional_setting`
      (`crates/sandbox-instabox/tests/live_instabox/support.rs:104-113`). The
      InstaBox screen test matches the same two cases inline
      (`crates/sandbox-instabox/tests/live_instabox/screen_tests.rs:12-18`),
      and the Boat screen test does too
      (`crates/sandbox-boat/tests/live_boat/screen_tests.rs:12-18`).
    - Boat: read `BOAT_API_KEY` and `BOAT_API_BASE` through the reader in
      `LiveCase::new` (`crates/sandbox-boat/tests/live_boat/support.rs:52-55`).
    - E2B: put the reader in `crates/sandbox-e2b/tests/live_e2b/support.rs`.
      Read `E2B_API_KEY`, `E2B_TEMPLATE_ID`, and `E2B_SCREEN_TEMPLATE_ID`
      through it in the four tests of `crates/sandbox-e2b/tests/live_e2b.rs`.
    - A required setting keeps the message "is required" only for an absent
      variable, as `INSTABOX_API_KEY` does
      (`crates/sandbox-instabox/tests/live_instabox/support.rs:62-63`). A
      test fails with the reader error, which names only the variable.
    - The default applies only to an absent variable, and every refusal
      comes before the first provider request.
  - **B.** Remove the `BOAT_API_BASE` and `E2B_TEMPLATE_ID` overrides. Read
    each remaining setting, `BOAT_API_KEY`, `E2B_API_KEY`, and
    `E2B_SCREEN_TEMPLATE_ID`, with an explicit `match` on `env::VarError`.
    Its `NotUnicode` arm names the variable and drops the value. Effort:
    Small. Cost: a run against another origin or template needs a code edit,
    and the README text of both overrides changes.
  - **C.** Put one reader in `sandbox-interface`, shared by the three live
    suites. `sandbox-interface` already holds the public conformance harness
    that only tests use (`crates/sandbox-interface/src/conformance.rs`,
    `crates/sandbox-interface/README.md:16`), so the reader can live there.
    Effort: Small. Cost: the reader is a public item that only tests use, and
    no requirement covers it, so it needs the user.
- **Left out:** A new test-support crate for the reader. C is better on every
  point, because it reuses a crate that the live suites already depend on.
- **Wider fix:** C. One reader then gives every live suite the same refusal.
  It needs the user, so the Action applies A.
- **Previous examples:** The InstaBox live setup read its key and overrides
  with the same fallbacks. Commit `b2dcb99` added the suite with them, and
  the round 2 review fix of branch `calummoore/instabox-live-tests-7gkj`
  removed them.
- **Related:**
  - `plans/follow-ups/boat-live-cleanup-hides-unresolved-creates.md`: the
    same review round and the same Boat live suite. Its option C puts shared
    live-test code in `sandbox-interface`, as option C here does. Neither
    item waits for the other.
  - `plans/follow-ups/e2b-live-command-needs-screen-template.md`: the same
    code. It covers `crates/sandbox-e2b/tests/live_e2b.rs:75-80`, which holds
    the key and screen-template reads that A changes. Its option C moves the
    screen test to a new integration target. Whichever change lands second
    keeps the reader in the moved test. Neither item waits for the other.
- **Recommendation:** A. It keeps the documented overrides, refuses an
  unreadable setting before any provider request, and never prints its
  value. C best protects the codebase, but it needs the user.
- **Action:** fix after merge, apply A, because it changes the Boat and E2B
  live suites, which the branch that found the problem does not change.
