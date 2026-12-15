# Agent37 live suite has never run

- **Severity:** High. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Post-merge task.
- **Category:** Test.
- **Added:** 2026-12-02, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`. No Agent37 credential existed
  during that work, so nothing ran against the live API before the merge.
- **Location:** `crates/sandbox-agent37/tests/live_agent37.rs`,
  `crates/sandbox-agent37/tests/live_agent37/`,
  `docs/agent37-adapter.md:11-16`, `docs/agent37-adapter.md:941-987`,
  `crates/sandbox-agent37/README.md:274-295`, `README.md:239-245`.
- **Reason:** The run needs an Agent37 key and a paid workspace, and the
  repository rules forbid provider calls in the default tests and the gate.

- **Terms:**
  - **Live suite:** the tests in `crates/sandbox-agent37/tests/live_agent37/`.
    The `live-agent37` feature compiles them, and each one is also
    `#[ignore]`.
  - **Deployment template:** a workspace template that the deployment owns
    and that meets the template requirements of
    `docs/agent37-adapter.md`, section "Profiles And Templates".
- **Background:**
  - Each Agent37 fact of the adapter comes from Agent37's public docs of
    2 December 2026 and from statements that Agent37 gave by email. The doc
    says so at `docs/agent37-adapter.md:11-16`.
  - The live suite has ten tests. They cover lifecycle and inventory
    recovery, one-shot create and destroy, pause and resume, processes and
    files, port ingress, saved snapshots, a prepared image restore, screens,
    terminals, and the complete conformance harness. Each live test cleans up
    what it creates, and each can cost money.
  - `docs/agent37-adapter.md`, section "Assumptions That Need A Live Run"
    (lines 941-987), lists 16 facts that only a live run can settle:
    1. `GET /v1/instances` returns every instance in one answer.
    2. `metadata` keeps and echoes the adapter's string values exactly.
    3. The `env` override replaces the managed token and its two older names
       in the first process and in every exec process.
    4. On every instance type, root exec can create the workload account. The
       helpers can use `setgroups`, `setuid`, no-new-privileges, PID file
       descriptors, the boot ID, and the boot clock. The listener guard can
       map each socket to its holders. `/proc/net/unix` shows each socket in
       one row, with the bind path of a terminal socket,
       `/proc/self/fd/<N>/<name>`, as the terminal supervisor gave it. The
       guard accepts a root terminal socket only through that path, so a
       different row stops all runtime work while a terminal is open.
    5. Exec accepts a 96 KiB `command`, and 512 KB is at least 512,000 bytes.
    6. A `vm` instance reads `type: "vm"`.
    7. Every type runs its SSH server as root from `/usr/sbin/sshd` or
       `/usr/bin/sshd`. No type runs another listener or Unix socket of its
       own, also one that the workload cannot reach. Since review round 1
       on 2 December 2026, the listener guard refuses every foreign Unix
       socket, private ones included, so a systemd tree on `vm` stops all
       runtime work.
    8. An embed link host has the form `{id}-{port}-{40 hex}`, binds to its
       port, and needs no other credential. `domain_urls` holds the same
       label on each active custom domain.
    9. A template `description` of up to 333 bytes is accepted and comes
       back exactly, a failed snapshot reads `failed`, and a new name starts
       at revision 1. The adapter description holds the operation ID, the
       source, and a correlation name of up to 256 bytes. Recovery adopts a
       template only when its description names the operation of the
       request, so a changed description fails every recovery closed.
    10. `mount_path` at `/workspace` works, a restore keeps it, and the data
        disk is a separate mount there.
    11. After the one-shot deadline, a request that the edge refuses or that
        reaches no listener is not activity.
    12. An ended `background: true` command does not stay a zombie.
    13. Agent37 keeps no exec command text or output other than the
        five-minute result of a named exec.
    14. A resend of a named exec within five minutes returns the first run, on
        every type.
    15. A running `background: true` command, such as a terminal supervisor,
        does not count toward the 48 commands of an instance.
    16. A `402 insufficient_balance` answer to a snapshot request proves that
        Agent37 created no template. The adapter returns a typed billing
        capture refusal for it, and the caller then ends the request without
        recovery. If Agent37 can still create a template after that answer,
        the template is never recovered or deleted.
  - The adapter also leaves a performance question for a live run. Decision
    10 of the Agent37 adapter plan, of 2 December 2026, kept a helper cache
    for each instance as a later change. Each attempt uploads about 54 KB of
    helper sources again, about 72 KB of base64 inside its bundle, in two
    upload execs. A collected process run makes about nine execs in all.
- **Task:**
  - Run the whole live suite once with this command, from the repository
    root:

    ```bash
    AGENT37_API_KEY=... AGENT37_TEMPLATE=... AGENT37_SCREEN_TEMPLATE=... \
      cargo test -p sandbox-agent37 --features live-agent37 \
      --test live_agent37 -- --ignored --test-threads=1
    ```

  - `AGENT37_TEMPLATE` names a deployment template.
    `AGENT37_SCREEN_TEMPLATE` names a screen-capable template, and the
    screen test `live_agent37_screen_template_starts_and_resizes` fails with
    a configuration error without it. Without a screen template, add
    `--skip live_agent37_screen_template_starts_and_resizes` after
    `--test-threads=1`, and run the screen test later. The optional
    `AGENT37_TYPE` is `default`, `vm`, or `performance`, and the optional
    `AGENT37_REGION` is `us`, `eu`, or `ap-south`, with `us` as the default.
    Keep `--test-threads=1`, so that each test stays within the workspace
    memory limit.
  - Run the suite on each instance type that a deployment profile uses. The
    screen test runs on `AGENT37_TYPE`, and on `default` when it is not set
    (`crates/sandbox-agent37/tests/live_agent37/support.rs:96-108`). A live
    check on 15 December 2026 ran Xvfb, x11vnc, and Xtigervnc with a resize
    on `default`, so run the screen test on `default` too.
  - Settle each of the 16 facts above. Remove each confirmed fact from the
    doc list. Record each failed fact as a follow-up item with its evidence.
  - Measure the time of a collected process run, a file read, and a terminal
    input. Record whether a helper cache for each instance is worth its
    change of the loader.
  - Also record these live-only facts that open follow-up items need:
    whether a workload process can read `/proc/<pid>/cmdline` of other
    accounts on each type, whether a sleep during a checkpoint answers
    `409 try_again`, and when Agent37 sleeps and deletes an abandoned one-shot
    instance.
- **Impact if no action:** The adapter rests on 16 unchecked provider facts.
  A wrong fact can refuse all runtime work on one instance type, block every
  exec of an instance with open terminals, or leave a managed token usable.
- **Needs:** an Agent37 API key of a workspace with balance, a deployment
  template that meets the template requirements, including `/bin/bash`,
  `/usr/bin/pkill`, and `/usr/bin/pgrep`, a screen-capable template, and
  approval to spend money on the run. The org now has an `agent37` secret,
  and its workspace has a balance (15 December 2026).
- **Done when:**
  - The live suite has run once on each used instance type. Each test passed,
    or its failure has a follow-up item.
  - Each of the 16 facts is confirmed and removed from
    `docs/agent37-adapter.md`, or it has a follow-up item. That doc has 987
    lines, so the `documentation` skill of `futex-ai/skills` requires its
    split in the change that edits it, unless
    `plans/follow-ups/agent37-adapter-doc-split.md` lands first.
  - The measured exec times are recorded. The helper-cache question has an
    answer: a follow-up item for the cache, or a sentence in the Agent37 doc
    that the cache is not needed.
  - The sentence at `docs/agent37-adapter.md:11-16` and the sentences
    "Nobody has run them yet" in `crates/sandbox-agent37/README.md:276` and
    `README.md:242` state the date and the result of the run.
- **Related:**
  - `plans/follow-ups/agent37-exec-slot-limits-reset.md`: fact 15 decides
    how much the per-instance exec bound matters.
  - `plans/follow-ups/agent37-exec-command-text-carries-caller-data.md`: the
    `/proc` visibility check decides how far its exposure reaches.
  - `plans/follow-ups/agent37-sleep-confirm-after-failed-checkpoint.md`: its
    option A needs the `409 try_again` answer during a checkpoint.
  - `plans/follow-ups/agent37-one-shot-deadline-contract.md`: the measured
    sleep and deletion times belong in the Agent37 doc that its option A
    requires.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: the split moves lines
    11-16 and the section "Assumptions That Need A Live Run", which Done
    when edits. Neither item waits for the other.
  - `plans/follow-ups/agent37-listener-guard-fails-on-new-sockets.md`: fact
    4, that the listener guard can map each socket to its holders, holds
    under each of its options.
