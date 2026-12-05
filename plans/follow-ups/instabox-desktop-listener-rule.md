# Doc and code differ on refused VNC listeners

- **Severity:** High. **Effort:** Small. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Security.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, check of
  finding 2. Option B here is option D of that check. The docs pass of the
  same round found the gap between the doc and the code.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py`
  (`vnc_running` and `boundary_entry`), `docs/instabox-runtime.md`, section
  Built-In Desktop, `docs/instabox-terminals-images-and-screens.md`, section
  Screens, the bootstrap bullet of
  `crates/sandbox-instabox/README.md`, which names "loopback port 5901",
  `crates/sandbox-instabox/tests/runtime_boundary.rs:41-60` (the listener
  tests), and `crates/sandbox-instabox/tests/runtime_boundary/fixture.py:79-84`
  (the `tcp-` scenarios).
- **Reason:** Cal chose option D on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Controller:** the InstaBox login user. It runs the built-in desktop and
    has passwordless sudo.
  - **Workload:** the restricted account that runs caller code. It shares
    the network namespace of the controller.
  - **VNC:** the remote desktop protocol. The built-in desktop serves it with
    no password.
  - **Boundary helper:** `boundary.py`, the root Python script that each
    bootstrap runs before any caller work.
- **Background:**
  - On 1 December 2026 the user chose option B for the built-in desktop:
    "Each bootstrap refuses runtime work while the built-in desktop runs or a
    VNC server listens on loopback." The live check of the same day showed
    that `/usr/local/bin/instabox-desktop` runs
    `Xvnc :1 -rfbport 5901 -localhost -SecurityTypes None` as the login user.
  - On 3 December 2026 the user chose option B for a desktop started later.
    Each bootstrap also disables the desktop as root, and refuses work when
    the disable does not hold. The user rejected a kernel fence and a
    workload namespace. The namespace stays the wider fix.
  - The section Built-In Desktop of `docs/instabox-runtime.md` says: "A
    runtime call fails before caller work starts while the built-in desktop
    runs or a VNC server listens on loopback." The bootstrap bullet of
    `crates/sandbox-instabox/README.md` says that the helper refuses work
    when "a server listens on loopback port 5901".
  - The boundary helper has eleven refusal exits, 60 to 70. Three of them
    refuse a running desktop:
    - display `:1` has an X socket (exit 60)
    - a listener on port 5901 binds a loopback or wildcard address (exit 61)
    - a `tigervncserver@` unit is active (exit 62)
  - Then the helper holds display `:1` with root-owned X lock files, and it
    masks the `tigervncserver@` units.
  - `vnc_running` reads `/proc/net/tcp` and `/proc/net/tcp6`. It refuses a
    listening row on port 5901 with one of these addresses: an address in
    `127.0.0.0/8`, `::1`, `0.0.0.0`, `::`, or the IPv4-mapped form of an
    IPv4 loopback or wildcard address. It reads only the second and fourth
    fields of a row.
  - The fix of review round 1 widened the check to the whole loopback range.
    Before that fix, it named only `127.0.0.1`, `0.0.0.0`, `::1`,
    `::ffff:127.0.0.1`, and `::`.
  - The real-account tests already have rows for `127.0.0.2` and
    `::ffff:127.0.0.2`. The test `non_loopback_vnc_listener_allows_workload_boundary`
    expects a pass for a port 5901 listener on the non-loopback address
    `192.0.2.1`. The fixture writes rows with four fields only.
  - In the kernel tables, the eighth field of a row is the UID of the socket
    owner. `boundary_entry` turns any unexpected error, such as a short row,
    into exit 70, which also refuses work.
  - The workload shares the network namespace of the controller. So it can
    connect to a listener on any address of the machine, not only on
    loopback.
  - Two requirements touch these ports. Port ingress is built. The section
    Port Ingress of `docs/instabox-runtime.md` refuses ports 5901 and 6768
    with `InvalidPort` before any provider request, because InstaBox
    reserves them. Screens are built too. The section Screens of
    `docs/instabox-terminals-images-and-screens.md` says that the screen
    helper runs as the workload and that a screen template must not use
    display `:1`, as an orchestrator call of 3 December 2026 says. It also
    says that the runtime refusal of the section Built-In Desktop applies to
    the servers of a screen template too. So the answer to this item also
    decides which VNC servers a screen template can run, for example on
    display `:2`.
  - The fix gets harder later. Screen templates can now run their own VNC
    servers. A template that runs one as root or as the login user on a
    port from 5900 to 5999, for example 5902, passes the check today. C or
    D can then refuse every runtime call on that template. So each such
    template that users adopt before the fix adds work to it.
  - The `live-instabox` feature compiles the live tests in
    `crates/sandbox-instabox/tests/live_instabox/`. A live test needs that
    feature, `#[ignore]`, and the `INSTABOX_API_KEY` credential. On 4
    December 2026 every test of the general live command passed. No live
    test lists the listeners of a machine.
  - The severity is High, because the harm of the gap is controller access:
    a workload that reaches a passwordless controller VNC server acts as the
    controller, which has passwordless sudo.
- **Problem:** The doc refuses work while "a VNC server listens on loopback",
  but the code refuses only port 5901 on loopback and wildcard addresses. A
  VNC server on another loopback port, such as 5900 or 5902, passes. A VNC
  server on a non-loopback address of the machine also passes, although the
  workload can reach it.
- **Impact if no action:** A passwordless VNC server that runs as the
  controller or as root on such a port or address lets the workload act as
  that account. The controller has passwordless sudo, so the workload can
  get root.
- **Root question:** Which listeners must the boundary check refuse, so that
  the workload cannot reach a controller VNC server, and the doc and the code
  state one rule?
- **Options:**
  - **A.** Narrow the doc to the checked rule: an X socket on display `:1`,
    an active `tigervncserver@` unit, or a listener on port 5901 on a
    loopback or wildcard address. Change the section Built-In Desktop and
    the README bullet to that rule. Effort: Small.
    - The Screens section of `docs/instabox-terminals-images-and-screens.md`
      does not change, because it links the section Built-In Desktop and
      does not restate its rule.
    - Cost: it narrows the words of the user decision of 1 December 2026. A
      VNC server on another port, or on a non-loopback address, stays
      reachable.
  - **B.** Refuse every listener on port 5901, whatever its address. Change
    the section Built-In Desktop and the README bullet to "listens on any
    address of the machine". Change the expected result of the `192.0.2.1`
    row to a refusal. Effort: Small.
    - The Screens section does not change, as in A. Port ingress already
      refuses port 5901, so no bridge of a screen template uses it.
    - Cost: a VNC server on another port still passes.
    - Risk: an InstaBox service on port 5901 at a non-loopback address would
      make the check refuse every runtime call.
  - **C.** Refuse a listener on ports 5900 to 5999 on a loopback or wildcard
    address when root or the login user owns it. Effort: Small.
    - Take the owner from the UID field of each row. Make the fixture write
      full kernel rows with that field.
    - A VNC server of the workload, such as one that a screen helper starts
      on display `:2`, then does not block runtime calls.
    - Change the section Built-In Desktop and the README bullet to that
      rule.
    - Add one sentence to the Screens section of
      `docs/instabox-terminals-images-and-screens.md`: a VNC server that the
      screen helper starts as the workload does not block runtime calls.
    - Cost: a listener on a non-loopback address still passes.
    - Risk: a root-owned InstaBox service on such a port would make the check
      refuse every runtime call.
  - **D.** B and C together: refuse a listener on ports 5900 to 5999 on any
    address of the machine when root or the login user owns it. Effort:
    Small.
    - Take the owner from the UID field, and make the fixture write full
      kernel rows. Change the expected result of the `192.0.2.1` row, and add
      rows for another port, another owner, and a workload-owned listener.
    - Change the section Built-In Desktop and the README bullet to that
      rule, and add the sentence of C to the Screens section.
    - Risk: a root-owned InstaBox service on such a port, on any address,
      would make the check refuse every runtime call.
  - Before B, C, or D lands, a live run should show whether such a service
    exists. No test lists the listeners today, so the run needs a new
    ignored live test that lists the listeners on ports 5900 to 5999 with
    their owners. The user decided on 1 December 2026 that one run of the
    live InstaBox tests takes place before the merge of the InstaBox adapter.
- **Left out:**
  - Keep the code and the doc as they are. It fails the goal, because the
    doc and the code state different rules.
  - A connect probe from the workload identity. D refuses the same reachable
    listeners without a connection to a controller service. A probe that
    cannot connect for any reason also lets the check pass.
  - A probe of the VNC greeting on each listener, to find a VNC server on any
    port. It connects to controller services, a server can delay its
    greeting, and a failed probe lets the check pass.
  - A refusal of every listener that the workload does not own, on every
    port. It fails the goal, because a root service such as SSH then makes
    the check refuse every runtime call.
  - A root firewall rule that rejects workload connections to the VNC ports.
    On 3 December 2026 the user rejected the kernel fence that held such a
    rule. The section Built-In Desktop records that the adapter uses no
    kernel fence.
  - A workload namespace. The user kept it as the wider fix on 3 December
    2026. It needs a live check of kernel support, and
    `plans/follow-ups/instabox-workload-confinement-wider-fix.md` holds it.
- **Wider fix:** D. It needs no list of address forms, so no address form can
  slip through, and the port range covers the usual VNC displays. The
  workload namespace closes every controller service, but it is blocked.
- **Previous examples:**
  - Commit `b859518` records a live check of whether a running Boat workload
    could reach the Boat built-in desktop. Boat's display requires X
    authorization.
  - The fix of review round 1 replaced five fixed address strings with one
    classification of the whole loopback range.
- **Related:**
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    helper and the same real-account fixture. Its fix changes
    `verify_workload` or adds a seal step, and this fix changes
    `vnc_running`, so the changes do not conflict. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: the wider
    fix of the same class. Its network namespace keeps the workload away from
    every controller listener. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: the same
    section, Built-In Desktop, and the same helper. Its option D narrows the
    desktop rule to runtime calls that start caller work, and its option E
    moves the desktop steps, `vnc_running` included, into their own root
    entry. Make the doc changes of the two items together. Neither item waits
    for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    test files, `crates/sandbox-instabox/tests/runtime_boundary.rs` and its
    `fixture.py`. Its option C can move `check` (`runtime_boundary.rs:8-33`)
    to the product launcher, and options B, C, and D here change the
    listener tests (`:41-60`) and the `tcp-` scenarios (`fixture.py:79-84`).
    Whichever change lands second keeps the other. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-screen-live-test-never-run.md`: the answer
    here decides which VNC servers an InstaBox screen template may run, so
    that task builds its template after this decision or checks it against
    the answer.
- **Recommendation:** D. It refuses each controller listener that the
  workload can reach on the usual VNC ports. It ignores the workload's own
  servers, and it costs as little as B or C.
- **Decision:** Cal decided on 5 December 2026 to apply option D, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply D, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
