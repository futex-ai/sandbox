# Agent37 listener guard fails on new sockets

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Medium. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Product bug.
- **Added:** 2026-12-03, from the branch
  `calummoore/agent37-sandbox-provider-jnf8`, review round 2. The check of
  finding 406 found it as a new problem. Its option E, the wider fix of that
  finding, is option B here. The fix of finding 406 changed only the doc.
- **Location:** `crates/sandbox-agent37/src/runtime/helpers/listeners.py:132-150`,
  `crates/sandbox-agent37/src/runtime/helpers/listeners.py:9-23`,
  `crates/sandbox-agent37/src/runtime/helpers/port_guard.py:35-46`,
  `crates/sandbox-agent37/src/runtime/helpers/bootstrap_checks.py:45`,
  `crates/sandbox-agent37/src/runtime/bootstrap.rs:147-161`,
  `crates/sandbox-agent37/src/backend/lifecycle.rs:170-186`,
  `crates/sandbox-agent37/tests/trusted_runtime/runtime_fixture.py:103-197`,
  `crates/sandbox-agent37/tests/trusted_runtime/local_tests.rs:94-116`,
  `docs/agent37-adapter.md:181-209`, `docs/agent37-adapter.md:811-816`.
- **Reason:** Each option changes a rule that the adapter contract states,
  and the change of a root security helper needs its own review.

- **Terms:**
  - **Listener guard:** `guard_listeners` in
    `crates/sandbox-agent37/src/runtime/helpers/listeners.py`. It runs as
    root and refuses runtime work while a process of another account holds a
    listening socket.
  - **Socket table:** the kernel lists `/proc/net/tcp`, `tcp6`, `udp`,
    `udp6`, and `unix`, which the guard reads to find listening sockets.
  - **Owner scan:** the walk over `/proc/<pid>/task/<tid>/fd` that finds the
    processes that hold each listed socket (`socket_owners`,
    `listeners.py:62-91`).
  - **Self-check failure:** exit code 63 of a trusted helper, which the
    adapter reports as the `RuntimeSelfCheck` cause of an internal error.
- **Background:**
  - The final bootstrap checks run the guard at the start of each process,
    file, and terminal attempt (`bootstrap_checks.py:45`). The port guard
    runs it in one root exec before each embed link mint
    (`port_guard.py:46`).
  - The guard reads the socket table, runs the owner scan, and reads the
    table again (`listeners.py:132-135`). With the workload account, each
    entry of the second read must equal its entry in the first read and must
    have a holder, or the guard raises `ValueError` (`:139-141`). So a
    socket that opens or changes during the scan fails. A socket that closes
    during the scan does not count. Without the account, any difference
    between the two reads raises `ValueError` (`:136-137`).
  - The guard allows three socket holders: a socket that the workload
    account holds, the root SSH server on TCP port 22022 (`is_ssh`,
    `listeners.py:94-106`), and an adapter terminal socket
    (`listeners.py:142-149`).
  - The requested-port check of the port guard reads the TCP entries of the
    requested port twice and needs the same entries, each with a holder
    (`port_guard.py:35-38`). A listener on that port that restarts during
    the check fails in the same way, with or without the account.
  - The guard counts a TCP socket in the listen state, and a UDP socket with
    no remote address, as a listener (`listeners.py:9-23`). So a workload dev
    server that restarts, or a workload process that opens an unconnected
    UDP socket, adds an entry to the table.
  - The main function of each helper turns every exception into exit code
    63 (`bootstrap_checks.py:52-56`, `port_guard.py:49-53`). The adapter maps
    that code to `RuntimeSelfCheck` (`bootstrap.rs:147-161`). The shared
    mapping turns it into `Error::Internal` (`lifecycle.rs:170-186`), whose
    text is "[sandbox_interface/error] internal error"
    (`crates/sandbox-interface/src/error.rs:293-295`). That error is not
    temporary, so a caller does not retry.
  - Each bootstrap runs within the deadline of its call, because the
    bootstrap exec gets that deadline
    (`crates/sandbox-agent37/src/runtime/attempt.rs:138-143`).
  - `docs/agent37-adapter.md`, section "Profiles And Templates", states the
    rule of today: a socket that opens or changes during the check fails the
    self-check, a socket that closes during the check does not count, and
    before the workload account exists a socket that closes also fails.
    Section "Port Ingress" states the rule of the requested-port check. On
    3 December 2026, a stubbed run of the helper code confirmed each of
    these outcomes.
  - No test opens, changes, or closes a socket between the two reads. The
    `listeners` case keeps each socket open through the check, and the
    `unix_listener_table` case covers only ambiguous rows
    (`runtime_fixture.py:103-197`). The port guard cases in
    `crates/sandbox-agent37/tests/trusted_runtime/port_guard_fixture.py`
    also keep each socket open. Each real-account case runs through a
    `probe("<case>")` test in `local_tests.rs`, as the tests at
    `local_tests.rs:94-116` do.
  - Exit codes 60 to 64 are taken (`accounts.py:8-12`), and 65 is the port
    refusal (`port_guard.py:5`).
- **Problem:** A workload socket that starts to listen during the owner scan
  is only in the second read, so `listeners.py:140` raises `ValueError`, and
  the call returns "[sandbox_interface/error] internal error". The same call
  passes a moment later, when the table is stable.
- **Impact if no action:** A consumer whose workload restarts a dev server,
  or opens UDP sockets, can see process, file, terminal, and port ingress
  calls fail now and then with an internal error. The consumer can treat a
  healthy sandbox as broken.
- **Root question:** How does the listener guard decide on a socket table
  that changes while it scans the owners?
- **Options:**
  - **A.** Keep the rule, and give a table that changed during the check a
    free exit code, such as 66. The adapter maps that code to
    `BackendUnavailable`, so the caller retries. Update the refusal list of
    `docs/agent37-adapter.md`, section "Profiles And Templates". Effort:
    Small. The guard still refuses at once, and each retry runs a new
    bootstrap.
  - **B.** Read the table, run the owner scan, and read the table again
    until two reads agree, at most three times. Decide on that stable table.
    Fail with the self-check cause only when the table does not settle. Use
    the same loop in the requested-port check. The doc then states one rule
    for bootstrap and for the mint, with or without the workload account.
    Effort: Medium.
    - Cost: more `/proc` scans in a busy sandbox, inside the call deadline.
      Before the workload account exists, a foreign socket that closes and
      stays closed then passes, as it passes today with the account.
    - Add real-account cases that open, change, and close a socket between
      the reads, with the two reads and the owner scan stubbed, as the
      `unix_listener_table` case stubs `read_proc`. Give each case its own
      `probe("<case>")` test in `local_tests.rs`.
    - Update the table rule in `docs/agent37-adapter.md`, sections
      "Profiles And Templates" and "Port Ingress".
  - **C.** Do B, and also give a table that does not settle the exit code
    of A. Effort: Medium. The error class of the guard changes, so the
    refusal list of the doc changes too.
- **Left out:**
  - Ignore a socket that is only in the second read: a foreign service that
    starts during the scan would then pass unseen.
  - Repeat the whole bootstrap in the adapter after a self-check failure:
    it repeats every bootstrap step for a fault of the guard alone, and it
    also repeats real self-check failures.
- **Wider fix:** B. One stable-table rule covers a socket that opens,
  changes, or closes, at bootstrap and at a mint, with or without the
  workload account.
- **Previous examples:** None found.
- **Related:**
  - `plans/follow-ups/agent37-offline-tests-skip-sent-commands.md`: the
    same guard. Its remaining direct cases test the three socket holders
    that the guard allows at bootstrap. Neither item waits for the other.
  - `plans/follow-ups/agent37-live-suite-first-run.md`: a live run checks
    that the guard can map each socket to its holders under gVisor, which
    each option here relies on. Neither item waits for the other.
  - `plans/follow-ups/agent37-adapter-doc-split.md`: each option edits the
    doc that it splits. Do the split first, or in the same change.
- **Recommendation:** B. It removes the internal error for a short change of
  the table and keeps the refusal of every foreign socket.
- **Action:** ask the user, because each option changes a rule that
  `docs/agent37-adapter.md` states: the error class of a self-check failure
  in A and C, and the table rule at bootstrap and at a mint in B and C.
