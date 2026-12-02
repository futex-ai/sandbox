# Agent37 uploads carry caller data in command text

- **Severity:** Low. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Security.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. The terminal lane,
  `calummoore/agent37-adapter-terminals-hjqk`, masked terminal input after
  its review and deferred this wider fix for every other upload.
- **Location:** `crates/sandbox-agent37/src/runtime/attempt.rs:138-201`,
  `crates/sandbox-agent37/src/runtime/command.rs:7-23`,
  `crates/sandbox-agent37/src/runtime/file.rs:100-106`,
  `crates/sandbox-agent37/src/runtime/terminal_transfer.rs:32-103`,
  `crates/sandbox-agent37/src/runtime/terminal_transfer.rs:162-180`,
  `crates/sandbox-agent37/src/runtime/helpers/terminal_input_bundle.py:44-83`,
  `docs/agent37-adapter.md:455-459`.
- **Reason:** The data reaches mostly the account that receives it anyway,
  and the fix changes the upload path of every attempt and the bundle digest
  of the shared loader.

- **Terms:**
  - **Upload exec:** an Agent37 exec that runs as the controller and appends
    one base64 piece of a file to private staging. The piece travels in the
    `sh -c` command text.
  - **Bundle:** the staged JSON file of one attempt. It holds the helper
    sources and the manifest, for example the argv, the working directory,
    and the environment of a process.
  - **Workload:** the restricted account that runs caller code.
- **Background:**
  - Agent37 exec has no stdin, so every byte that the adapter sends travels
    in the command text. `command::python` quotes each argument into that
    text (`command.rs:7-23`).
  - `Attempt::upload` sends the bundle in pieces of at most 64 KiB, each as a
    base64 argument of an upload exec (`attempt.rs:154-201`). A file write
    sends each file chunk the same way (`file.rs:100-106`). Each upload exec
    also carries the unkeyed SHA-256 digest of its piece.
  - So the manifest of each process, read-only run, terminal launch, and
    image step, and each chunk of a file write, appear in the command line of
    the upload exec while it runs.
  - On a standard Linux `/proc`, `/proc/<pid>/cmdline` is readable by every
    account. The bootstrap self-check proves only that the workload cannot
    read `/proc/<pid>/environ` of root, the controller home, and the trusted
    state (`crates/sandbox-agent37/src/runtime/helpers/bootstrap_checks.py:5-11`).
    No live run has shown whether gVisor or a `vm` instance hides the command
    lines of other accounts.
  - Terminal input is masked since commit `9e5748d` and the follow-up
    commit `9191c36`. A controller exec creates a 32-byte key in private
    staging and returns it only in its reply (`terminal_transfer.rs:81-103`).
    Each chunk travels masked with a SHA-256 key stream
    (`terminal_transfer.rs:162-180`), and the staging command carries only a
    digest keyed with that key. The input bundle carries a placeholder, and a
    root wrapper writes the real size and digest into private staging
    (`terminal_input_bundle.py:44-83`).
  - The data in a process manifest and in a file write already goes to the
    workload account. The process runs as the workload, and the writer gives
    the file to the workload. Processes of one account can read each other's
    `/proc/<pid>/environ` and command lines. So the exposure reaches the
    account that gets the data anyway.
  - The exposure goes further in three cases. A workload process can read the
    data of a call that the caller keeps from other workload processes, also
    before that call delivers it. It can read the data of a call that fails
    before delivery. A process of another non-root account, which only the
    deployment template can run, can read environment values that it could
    not read from the running process.
  - `docs/agent37-adapter.md:455-459` states the exposure.
- **Problem:** Process manifests and file chunks travel in base64 in exec
  command text, which other processes in the instance can read while the
  upload runs.
- **Impact if no action:** A caller that runs work of different trust in one
  sandbox cannot keep a secret of one call from the workload processes of
  another. The severity is Low, because the data reaches the same account
  in every other case.
- **Root question:** How does caller data reach private staging without
  appearing in a command line that other processes can read?
- **Options:**
  - **A.** Change nothing, and keep the exposure in the doc. Effort: Small.
  - **B.** Mask every upload as terminal input is masked. Each attempt gets
    a private key from a controller exec reply. Each piece travels masked,
    and each digest in command text uses the key. A root step binds the real
    bundle digest in private staging before the loader runs. Effort: Medium.
    - The copied loader checks an unkeyed bundle digest from its arguments.
      A keyed digest there needs a root wrapper, as for terminal input, or a
      loader change in the shared crate.
  - **C.** Remount `/proc` with `hidepid=invisible` at bootstrap, and add a
    self-check that the workload cannot see processes of other accounts.
    Effort: Medium. The workload still sees the command lines of its own
    processes, and the gVisor support of `hidepid` is a live-only fact.
- **Left out:**
  - SSH or SFTP uploads: each workspace SSH key logs in as root on every
    instance, which the adapter rejects.
  - The `/v1/files` API: only agent templates serve it, and it reaches every
    path that the key reaches.
- **Wider fix:** B. One masked upload path covers every later kind of
  upload.
- **Previous examples:** Commits `9e5748d` and `9191c36` masked terminal
  input and removed its unkeyed digests from command text.
- **Related:**
  - `plans/follow-ups/agent37-copied-trusted-runtime.md`: a keyed bundle
    digest changes the shared loader, which that swap imports. Neither item
    waits for the other.
  - `plans/follow-ups/agent37-live-suite-first-run.md`: the first live run
    checks whether other accounts can read command lines on each instance
    type, which decides how far the exposure reaches.
- **Recommendation:** B. It reuses the tested terminal input design and
  closes the exposure for every upload.
- **Action:** fix after merge, apply B, because the data reaches the same
  account in almost every case, and the fix spans the attempt upload path
  and the shared loader.
