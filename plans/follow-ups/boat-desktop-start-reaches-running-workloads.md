# Boat desktop start may reach running workloads

- **Severity:** High. **Effort:** Small. **Confidence:** Low. **Harder later:** No.
- **Kind:** Outside the scope.
- **Category:** Security.
- **Added:** 2026-12-01, from the branch
  `calummoore/instabox-sandbox-provider-egfl`. The options check of the
  InstaBox adapter plan's open decision on a later desktop start found it.
- **Location:** `docs/boat-runtime.md:239-240`,
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/common.py:184-191`
  (`handoff`),
  `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_accounts.py:24-30`
  (`image_handoff`).
- **Reason:** The check needs Boat credentials and a paid Boat test sandbox,
  and the InstaBox branch changes no Boat behaviour for it.

- **Terms:**
  - **Controller:** the provider login user. It has passwordless sudo and
    runs the adapter's trusted helpers.
  - **Workload:** the restricted non-root account that runs caller
    processes, terminal shells, and image setup. On Boat it is
    `sandbox-workload` by default.
  - **Drop helper:** the shared trusted helper code that Boat runs to switch
    a new process from root to the workload: `handoff` for processes and
    terminals, and `image_handoff` for image work.
  - **Built-in desktop:** the provider's own graphical desktop, which a user
    starts from the provider dashboard or API. It is not the adapter's screen
    stack.
  - **InstaBox:** a second sandbox provider (<https://instabox.sh>), for which
    the branch above adds an adapter beside Boat.
- **Background:**
  - `docs/boat-runtime.md:239-240` says that Boat's built-in desktop runs as
    the controller account, so the adapter does not use it.
  - `handoff` (`common.py:184-191`) and `image_handoff`
    (`image_accounts.py:24-30`) clear the groups, set the workload's group
    and user, and set Linux no-new-privileges. `handoff` also sets the umask.
    Neither gives the workload its own `/tmp`, network, or abstract socket
    space. So a workload can reach the controller's `/tmp` sockets, abstract
    sockets, and loopback ports.
  - Since 1 December 2026, the workload stop of the image scrub also selects
    each process in a user namespace that the workload owns, signals it
    through its pidfd, and confirms its exit (`image_namespace_owned_by`,
    `crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_processes.py:38-55`,
    `:100-103`). It walks the owner chain with the `NS_GET_OWNER_UID` and
    `NS_GET_PARENT` requests. The test
    `image_quiesce_confirms_exit_in_a_workload_owned_user_namespace`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/image_process_tests.rs:61-71`)
    covers it. Files that a subordinate ID owns still stay, because
    `image_clean_workload` removes only the temporary entries that the
    workload UID owns
    (`crates/sandbox-runtime-assets/src/trusted_runtime/helpers/image_scrub.py:71-79`).
    - That change touches only how the image scrub selects processes. It
      does not put the workload launches in a dedicated cgroup or a PID
      namespace. So it does not overlap with option B.
  - `docs/boat-runtime.md:57` lists Boat's own ports 22, 6080, 8090, 8911,
    and 47984 to 48010. A Boat desktop or VNC server may use some of them.
  - On 1 December 2026 a live check of InstaBox found this class there. Its
    built-in desktop ran an X server with no auth on display `:1`, with the
    socket `/tmp/.X11-unix/X1` writable by all, and a VNC server on
    127.0.0.1:5901 with no password, both as the controller. A non-root
    account opened the display with `xdpyinfo -display :1`, also through the
    abstract socket `@/tmp/.X11-unix/X1`, and read the VNC banner
    `RFB 003.008` with security type 1 (None). So every workload process that
    ran when the desktop started could drive a controller session with sudo.
  - No doc, test, or check says whether Boat's built-in desktop has the same
    shape.
- **Problem:** If Boat's built-in desktop is reachable from the workload
  without a credential, a desktop start gives every running workload process
  the controller's sudo. Nobody has checked it.
- **Impact if no action:** A workload on Boat could gain root after someone
  starts the built-in desktop. That breaks the workload isolation that
  `docs/boat-adapter.md` states.
- **Root question:** Can a running Boat workload act as the controller
  through a built-in desktop that someone starts later?
- **Options:**
  - **A.** Run a one-time live check on a Boat test sandbox:
    1. Start a long-lived process as the workload, for example `sleep 600`
       through the adapter's process capability.
    2. Start the built-in desktop from the Boat dashboard or API.
    3. As the workload, list `/tmp/.X11-unix/`, run `xdpyinfo` on each
       display found, try the matching abstract sockets, and read the banner
       of each loopback port from `ss -ltn`, including the ports in
       `docs/boat-runtime.md:57`.
    4. Record the result in `docs/boat-runtime.md`, Screens.

    Its cost: Boat credentials and a few minutes of a paid sandbox. Effort:
    Small.
  - **B.** Without a check, give every Boat workload its own mount and
    network namespace in the drop helper, with a private `/tmp`, outbound
    routing, and port forwarding for port ingress. Its cost: new network
    code, changes to Boat ingress and screens, and a possible break of a Boat
    feature that is already safe. Effort: Large.
- **Left out:** A doc note only. It does not answer whether the workload can
  reach the desktop. Fewer than three approaches are real until the check
  shows a problem.
- **Wider fix:** B. It holds for any controller service that starts later,
  not only the desktop.
- **Previous examples:** The InstaBox finding of 1 December 2026 described
  above. No Boat case found.
- **Related:**
  - `plans/follow-ups/e2b-resize-group-stop-waits-for-helper-only.md` cites
    the same `handoff` lines as proof of the Boat workload boundary. B would
    change that boundary.
- **Recommendation:** A. A short check shows whether Boat has the problem
  before any fix changes Boat behaviour.
- **Action:** ask the user, because option A needs Boat credentials and a
  paid test sandbox.
