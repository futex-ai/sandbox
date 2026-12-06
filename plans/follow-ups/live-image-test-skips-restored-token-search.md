# Live image test skips a restored token search

- **Severity:** Low. **Effort:** Medium. **Confidence:** Medium. **Harder later:** No.
- **Kind:** Needs decision.
- **Added:** 2026-12-04, from branch `calummoore/instabox-live-tests-7gkj`,
  review round 2, finding 8 (its wider fix). A fresh check of this item on
  the same day changed its kind from Fix after merge to Needs decision.
- **Location:** `crates/sandbox-instabox/tests/live_instabox/image_tests.rs:54`,
  `:83-96`, and `:118-135` (the source checks and `private_publication_id`),
  `crates/sandbox-instabox/tests/live_instabox/support.rs:47-58` (`LiveCase`)
  and `:61-101` (`LiveCase::new`, which builds the runtime transport at
  `:86-88`), and `crates/sandbox-instabox/src/runtime/exec.rs:9-23`
  (`ExecResult`, the crate-private decoder of the exec reply) and `:34-37`
  (`confirmed_exit_code`).
- **Reason:** The recommended search is a test for the class and needs
  InstaBox credentials and a paid run, so it waits for the user.

- **Terms:**
  - **Port-token record:** the root-only file in the trusted state of a
    machine, under `/data/.sandbox-instabox/ports`, that holds the `ibp_`
    token and the publication ID of one private port.
  - **Image scrub:** the preparation step that removes private state, the
    port-token records included, before a snapshot of the prepared source.
  - **Restored machine:** a new machine that a live test creates from the
    snapshot of a prepared source.
  - **Runtime transport:** the public InstaBox exec interface
    `InstaboxRuntimeTransport`
    (`crates/sandbox-instabox/src/transport/runtime.rs:129-138`). The live
    suite wraps the production transport as `LiveTransport`.
- **Background:**
  - The image contract says that the scrub removes every port-token record,
    so a prepared image holds no private-port token
    (`docs/instabox-terminals-images-and-screens.md:69-70`). A snapshot of a
    sandbox carries its record (`docs/instabox-runtime.md:164-165`).
  - The ignored live test `live_instabox_prepared_image_restores_file`
    publishes port 49152 on the source. Before the preparation, a second
    port-ingress call must return the same credential, and the test keeps
    the private publication ID that InstaBox lists (`image_tests.rs:54`).
  - After the capture, the test requires the same publication ID, and then a
    port-ingress call on the source must return a new credential
    (`image_tests.rs:83-96`). The adapter rotates only when no record names
    the listed publication. So a new credential with the same publication
    shows that the source held no record after the capture.
  - The test then restores a new machine and reads only the prepared file
    there. It does not look at the restored disks for the token.
  - `LiveCase::new` builds the runtime transport
    (`crates/sandbox-instabox/tests/live_instabox/support.rs:86-88`) and
    gives it to the adapter (`:91-95`). The `LiveCase` struct does not keep
    it (`:47-58`).
  - A live test can send one exec through public items of the crate.
    `RuntimeRequest` (`crates/sandbox-instabox/src/transport/runtime.rs:81-88`)
    holds a `RuntimeRoute::Exec` with the machine ID
    (`crates/sandbox-instabox/src/transport/runtime_route.rs:17-20`) and an
    `ExecCommand` from `ExecCommand::new` (`runtime.rs:45-56`).
    `InstaboxRuntimeTransport::exec` (`runtime.rs:129-131`) sends it and
    returns the raw reply.
  - `ExecCommand::new` refuses a command over 64 KiB (`runtime.rs:28`) and
    stdin over 1 MiB (`:30`). One exec runs for at most 600 seconds (`:32`).
  - Every exec runs as the login user, which has passwordless `sudo`, also
    on a machine restored from a snapshot (`docs/instabox-runtime.md:21-24`).
  - The adapter decodes the exec reply with the crate-private `ExecResult`.
    It reads `exitCode`, `timedOut`, `signal`, and `oomKilled`, and a reply
    without `oomKilled` reads as no OOM kill (`exec.rs:9-23`).
    `confirmed_exit_code` accepts an exit code only with no timeout, no
    signal, and no OOM kill (`exec.rs:34-37`).
- **Problem:** The live evidence that a prepared image holds no port token
  comes from the source and from the documented snapshot behaviour. No check
  looks at the restored machine, and no check finds a copy of the token
  outside the store.
- **Impact if no action:** If a snapshot kept state that the source no
  longer shows, or a token copy reached another file, a paid run could still
  pass.
- **Root question:** How can the paid image test show that a restored image
  holds the original token nowhere, with a check that cannot pass by
  another cause?
- **Options:**
  - **A.** Change nothing. The source check rules out the second rotation
    cause, and the documented snapshot behaviour links the source to the
    image. Effort: Small.
  - **B.** Search the restored image for the token itself. Effort: Medium.
    - Keep the source checks.
    - `LiveCase` keeps the runtime transport that `LiveCase::new` builds.
    - On the restored machine, before any publish there, send one root exec
      with `InstaboxRuntimeTransport::exec`, `RuntimeRoute::Exec`, and
      `ExecCommand::new`.
    - The exec reads the original credential from stdin. It searches the
      regular files of the root filesystem and of `/data` for it, and it
      returns only its exit status.
    - A test helper decodes `exitCode`, `timedOut`, `signal`, and
      `oomKilled` from the reply, with the rule of `confirmed_exit_code`.
    - Assert the "no match" status. Fail on a read error, a timeout, a
      signal, or an OOM kill.
    - Cost: the test helper is a second decoder of the exec reply, outside
      the crate. The search adds machine time to each paid run, and nobody
      has measured that time on a restored InstaBox machine. The token
      travels only on stdin, never in a command line or in output.
  - **C.** Let the adapter answer whether a record is present: a read-only
    entry of `port_tokens.py` behind a `#[doc(hidden)]` public method of
    `InstaboxSandboxBackend`, which the live test calls on the restored
    machine. Effort: Medium. Cost: it adds a public adapter item that only
    tests use and that no requirement covers, so it needs the user. It also
    does not find a token copy outside the store.
- **Left out:** A publish on the restored machine stays out, because it
  cannot show an inherited record. That record names a publication that the
  new machine does not list, so the adapter publishes exactly as with no
  record.
- **Wider fix:** B. It needs no store path, no record format, and no rotation
  rule, so it keeps working when any of them changes.
- **Previous examples:** The Boat live image test greps the controller
  startup file `/home/user/.bashrc` on the source for the text `ASCII_TOKEN`
  (`crates/sandbox-boat/tests/live_boat/image_tests.rs:82-104`). It runs
  that check after the preparation and before the capture (`:52`). It fails
  on a match and on a reply that is not a normal exit with status 1. It does
  not look at the restored machine.
- **Related:**
  - `plans/follow-ups/instabox-port-token-store-name-defined-twice.md`: the
    same store and the same live image test. Its option D gives the store one
    owner, which guards the store in the gate. B here checks the image in a
    paid run. Neither item waits for the other.
  - `plans/follow-ups/image-source-accepts-calls-until-capture.md`: options
    that conflict. Its option C makes port ingress refuse an image source,
    and its option D makes port publish refuse a prepared source. Under C,
    every port-ingress call of the live image test on its source fails
    (`image_tests.rs:35-45` and `:88-92`). Under D, the call after the
    capture fails (`:88-92`). Then option A here and the source checks of B
    lose their evidence. Under C, B also has no original credential to
    search for, and the adapter writes no port-token record on an image
    source, so most of this item becomes unnecessary. The answer there
    changes the options here, so the user can answer both items together.
  - `plans/follow-ups/instabox-exec-result-exit-code-public.md`: the same
    rule. That item makes each InstaBox exec caller read an exit status only
    through the confirmed-exit rule of `ExecResult`. It records that the fix
    of 4 December 2026 removed a second decoder of the exec reply from the
    terminal launcher. B here adds a second decoder in the live test,
    outside the crate, and that decoder must keep the same rule. Neither
    item waits for the other.
  - `plans/follow-ups/instabox-image-scrub-races-port-publish.md`: a weaker
    link, the same requirement and the same symptom, a prepared image that
    holds a port token. That race needs a port publish during the scrub, or
    after it and before the capture ends. The live image test sends no such
    publish, so B cannot catch that race. Neither item waits for the other.
- **Recommendation:** B. It checks the image itself and survives a change of
  the store layout.
- **Action:** ask the user, because B is a test for the class and needs
  credentials and a paid run, and the outcome rules reserve both for the
  user.
