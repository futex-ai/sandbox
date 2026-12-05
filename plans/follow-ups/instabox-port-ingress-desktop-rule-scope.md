# Port ingress skips the desktop check

- **Severity:** Medium. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Fix after merge.
- **Category:** Security.
- **Added:** 2026-12-04, from the branch
  `calummoore/instabox-port-ingress-86of`, review round 1, finding 1, with
  the options D and E of its finding check. It also holds the open
  implementation item B of the lane orchestrator of Milestone 12, on the
  words of the desktop rule, which asks the same question. Updated
  2026-12-05, from branch `calummoore/instabox-terminal-budgets-8jhk`,
  review round 1, finding 3: `CLEANUP_TIMEOUT` is 5 seconds since a design
  call of that day.
- **Location:** `docs/instabox-runtime.md`, section Built-In Desktop,
  `crates/sandbox-instabox/src/backend/ingress/mod.rs:24-70`
  (`port_ingress`), `crates/sandbox-instabox/src/trusted_runtime/port_tokens.rs:168-217`
  (`PortTokens::call`, the only exec of port ingress),
  `crates/sandbox-instabox/src/trusted_runtime/attempt.rs:60-123`
  (`Attempt::prepare`),
  `crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py:241-268`
  (`verify`), `crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:28-53`
  (the bootstrap lock path and the arguments of the boundary helper),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/bootstrap.py:107-119`
  (`initialization_lock`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/manifest.rs:20-114`
  (`Manifest`), and the TLS fixture that parses the helper commands:
  `crates/sandbox-instabox/tests/instabox_control/support/runtime_routes.rs:81-122`,
  `crates/sandbox-instabox/tests/instabox_control/support/runtime_state.rs:73`
  (`boundary_exit`), and
  `crates/sandbox-instabox/tests/instabox_control/support/port_tokens.rs`.
- **Reason:** Cal chose option D on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Controller:** the InstaBox login user. It runs every provider exec and
    has passwordless sudo.
  - **Workload:** the restricted account that runs caller code.
  - **Built-in desktop:** the InstaBox desktop on display `:1`. Its VNC
    server runs as the controller with no password.
  - **Boundary helper:** `boundary.py`, the root Python script that runs
    after the shared bootstrap and before any caller work.
  - **Desktop block:** the stopped and masked `tigervncserver@` units and the
    root-owned X lock files of display `:1`, which make the desktop `start`
    of the InstaBox API fail.
- **Background:**
  - Port ingress returns an HTTPS upstream and a cookie credential for one
    private port of an InstaBox machine.
  - The section Built-In Desktop of `docs/instabox-runtime.md` says: "A
    runtime call fails before caller work starts while the built-in desktop
    runs or a VNC server listens on loopback." It also says: "Before caller
    work, each runtime call also disables the desktop as root." And: "A
    runtime call fails when the disable does not hold."
  - The user decisions say "each bootstrap", not "each runtime call". On
    1 December 2026 the user chose: "Each bootstrap refuses runtime work
    while the built-in desktop runs or a VNC server listens on loopback." On
    3 December 2026 the user chose that each bootstrap also disables the
    desktop as root, and refuses work when the disable does not hold. That
    decision kept one workload namespace for each sandbox as the wider fix.
  - Process and file calls start caller work only through
    `Attempt::prepare`, the only constructor of an attempt. It runs the
    shared bootstrap and the boundary helper in one exec before any caller
    work. `crates/sandbox-instabox/src/process/execution.rs:85` and
    `crates/sandbox-instabox/src/files/attempt.rs:32` call it.
  - Port ingress reads the machine, and it lists and publishes ports through
    the control API. Its only exec runs the root token helper,
    `port_tokens.py`, which keeps the port-token record. So port ingress
    starts no caller work and runs no desktop check.
  - Port ingress refuses ports 5901 and 6768 with `InvalidPort` before any
    provider request.
  - The live check of 1 December 2026 showed that the desktop runs
    `Xvnc :1 -rfbport 5901 -localhost -SecurityTypes None` as the
    controller. So its VNC server listens on loopback only.
  - The section Port Ingress of the same doc says: "The app must listen on a
    non-loopback address." So the InstaBox port proxy reaches no loopback
    listener, and port ingress cannot publish the desktop.
  - The desktop check never stops a running desktop. A call that finds the
    desktop running fails, because a workload may already have used it.
  - `verify` in `boundary.py` needs the workload account and the bootstrap
    lock file. Only the shared bootstrap creates them. Its desktop steps,
    `x_running`, `vnc_running`, `inactive_units`, `hold_display`, and
    `mask_units`, need neither the workload account nor an attempt.
  - The bootstrap lock is `/data/.sandbox-instabox/bootstrap-lock`
    (`bootstrap.rs:28`). The shared bootstrap creates it as a root-owned
    file with mode `0600` (`bootstrap.py:110-111`). `verify` opens it
    without creating it, checks that root owns it, and holds it with `flock`
    through the desktop steps (`boundary.py:252-268`).
  - The desktop steps get their arguments from the boundary command of
    `bootstrap.rs:29-53`: `/tmp`, `/proc/net/tcp`, `/proc/net/tcp6`,
    `/proc/net/unix`, and `/usr/bin/systemctl`.
  - The TLS fixture is the local HTTPS fake server of the integration tests.
    It acts out each helper from the exact exec command. It routes a command
    that contains ` port_token_entry ` to its fake token store. It routes a
    command that contains ` boundary_entry ` to its fake bootstrap, which
    expects the bootstrap form and an attempt ID (`runtime_routes.rs:100-122`).
  - The fake bootstrap exits with the code in `boundary_exit`
    (`runtime_state.rs:73`, `runtime_routes.rs:121`). A test sets it to a
    refusal code. For example,
    `crates/sandbox-instabox/tests/instabox_control/file_fault_tests.rs:18`
    sets `60` and expects `Internal` for a file call.
  - The finding check lowered the severity from High to Medium. Ingress
    starts no workload, and every start of a workload still runs the check.
    So the harm is a gap between the doc and the code, not controller access.
- **Problem:** The doc requires each runtime call to refuse a running desktop
  and to install the desktop block before caller work. Port ingress is a
  runtime call, but it runs neither step. It can read or store a port token
  while the desktop runs.
- **Impact if no action:** The doc and the code state different rules. A
  later review can flag port ingress again, or a later change can add a
  check to each ingress call that adds no protection. A consumer that uses
  only port ingress gets no refusal while the desktop runs.
- **Root question:** Which runtime calls must refuse a running desktop and
  install the desktop block, so that the doc and the code agree and no
  workload reaches the controller desktop?
- **Options:**
  - **A.** Run the existing bootstrap and boundary helper before each
    ingress call, and clean up the temporary attempt. It adds one exec, an
    attempt directory, and its cleanup to each call. It creates the workload
    account on a machine that uses only ingress. The TLS fixture must accept
    the new command. A refusal test sets `boundary_exit` and checks that
    ingress then sends no publish request. Effort: Medium.
    - The attempt must carry a manifest, because `Attempt::prepare` takes a
      `Manifest` (`attempt.rs:64`). Its variants are process, file, and
      terminal operations, and none fits port ingress.
    - So A also needs a new variant that starts no work in
      `crates/sandbox-runtime-assets`, which Boat uses too, or a prepare path
      without a bundle.
  - **B.** Move the boundary preparation out of the attempt staging, and
    require its result at the ingress, process, and file entry points. It
    changes the shared InstaBox runtime path. It also needs the workload
    account on a machine that uses only ingress. The TLS fixture must accept
    the new command. A refusal test sets `boundary_exit` and checks that
    ingress then sends no publish request. Effort: Medium.
  - **C.** Confine the workload in its own namespace, and change the
    runtime contract to describe that boundary. It needs guest support, and
    it changes the recorded design. Effort: Large.
  - **D.** Narrow the rule of the section Built-In Desktop to runtime calls
    that start caller work, as the user decisions say ("each bootstrap").
    Add one sentence: port ingress runs no desktop check, because it starts
    no caller work and cannot publish the desktop port. Keep the code. Cost:
    when the desktop block fails, a consumer that uses only ingress gets no
    refusal. Effort: Small.
  - **E.** Move the desktop steps of `boundary.py` into their own root entry.
    Run that entry once in each ingress call, before the first claim of the
    token record, in the same exec as the token helper. So a refusal takes no
    lease. Create the bootstrap lock as the shared bootstrap does: a
    root-owned `0600` file at the same path. Hold it with `flock` through the
    desktop steps, as `verify` does. Pass the desktop arguments of
    `bootstrap.rs:29-53`. It needs no workload account, no attempt directory,
    and no cleanup exec. The fake token store must act out the new entry, and
    a refusal test can reuse `boundary_exit`. Costs: several `systemctl` runs
    inside the 60-second ingress budget, an ingress refusal whose error no
    requirement states, and a new command shape for the TLS fixture. Effort:
    Medium.
- **Left out:**
  - Keep the doc and the code as they are. It fails the goal, because the
    doc and the code state different rules.
  - A check of the template when the sandbox is created. It misses a desktop
    that starts later or that runs on a restored machine.
  - A taint record that a refusing bootstrap writes and ingress reads. It
    misses a desktop that no bootstrap saw, and it installs no block.
  - A desktop status read through the control API in the access check. It
    installs no block, and it misses a VNC server that InstaBox does not
    manage.
  - A provider setting that turns off the desktop. InstaBox has none.
- **Wider fix:** C. One workload namespace closes every controller service,
  not only the desktop. `plans/follow-ups/instabox-workload-confinement-wider-fix.md`
  holds it, and the user kept it as the wider fix on 3 December 2026.
- **Previous examples:** `plans/follow-ups/instabox-desktop-listener-rule.md`:
  the doc and the boundary helper state different rules for the refused VNC
  listeners.
- **Related:**
  - `plans/follow-ups/instabox-desktop-listener-rule.md`: the same section,
    Built-In Desktop, and the same helper. Option D here changes the words of
    the section, and that item can change the words of the listener rule in
    it. Option E here moves `vnc_running` into the new entry, and that item
    changes `vnc_running`. Make the two doc changes together. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: the wider
    fix, option C here. This item does not wait for it.
  - `plans/follow-ups/instabox-login-startup-files-unverified.md`: the same
    helper, `boundary.py`. Option E here moves the desktop steps out of
    `verify`, and that item changes `verify_workload`. The changes do not
    conflict. Neither item waits for the other.
  - `plans/follow-ups/instabox-attempt-cleanup-owner-and-reclaim.md`: option
    A here adds a temporary attempt to each ingress call, and that item
    fixes the cleanup of an attempt whose owner stops. Neither item waits
    for the other.
  - `plans/follow-ups/instabox-late-port-rotation-revokes-newer-token.md`:
    the same code, the error and release path of `port_ingress` at
    `crates/sandbox-instabox/src/backend/ingress/mod.rs:64-68`. A desktop
    refusal under option E takes no lease, so the lease hold of that item
    must not treat it as a publish with an unknown result. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-port-ingress-error-results-unspecified.md`:
    option E here adds an ingress refusal whose error no requirement states.
    When the user chooses E, that item must also give the result of this
    refusal. Neither item waits for the other.
  - `plans/follow-ups/bundle-digest-not-bound-to-sent-bytes.md`: a weaker
    link, the same function, `Attempt::prepare`. Its option D changes how
    that function binds the bundle digest, and option B here moves the
    boundary preparation out of it. Whichever item lands second keeps the
    change of the other. Neither item waits for the other.
  - `plans/follow-ups/reconcile-limits-too-short.md`: a weaker link, the same
    limit, `CLEANUP_TIMEOUT` of `bounded_cleanup` in `attempt.rs`. That limit
    bounds the cleanup of the temporary attempt of option A here. Each option
    of that item keeps the 5 seconds of InstaBox for `clean`. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-ingress-fake-copies-token-store-rules.md`: the
    same file, `support/port_tokens.rs`. Option E here makes the fake token
    store act out a new root entry, and option C there replaces the copied
    rules of that fake with scripted replies. Whichever item lands second
    keeps the change of the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-ingress-publish-window-not-carried.md`: a
    weaker link. Option E here runs the desktop steps in the exec of the
    first claim, which starts after the 30-second publish window starts. So
    the desktop steps use part of that window. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-port-token-store-name-defined-twice.md`: the
    same exec, `PortTokens::call`. Option E here runs a new root entry in the
    same exec as the token helper. Option D there, which includes its option
    A, passes the store name as an argument to every entry of the token
    helper in that exec. Whichever change lands second keeps the other.
    Neither item waits for the other.
- **Recommendation:** D. Every start of caller work already runs the check.
  Ingress starts no workload, refuses port 5901, and reaches only
  non-loopback listeners. A workload that reached the desktop already acts as
  the controller. So a check on ingress adds no protection. When the user
  keeps the rule for every runtime call, E meets it at less cost than A or B.
  C best protects the codebase, because one namespace closes every controller
  service.
- **Decision:** Cal decided on 5 December 2026 to apply option D, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply D, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
