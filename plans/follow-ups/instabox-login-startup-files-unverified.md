# Login checks miss files that profiles load

- **Severity:** High. **Effort:** Large. **Confidence:** High. **Harder later:** Yes.
- **Kind:** Needs decision.
- **Category:** Security.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, finding 1, and
  review round 2, finding 63, a repeat of finding 1. Options D and E come
  from the check of finding 1. Option F is option D of the check of
  finding 63.
- **Location:** `crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py`
  (`verify_workload` and `collect_profile_paths`),
  `crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs` (`command`,
  which passes the list of login files to the helper),
  `crates/sandbox-instabox/src/runtime_conventions.rs` (`template_version`),
  `crates/sandbox-instabox/tests/runtime_boundary.rs`
  (`writable_profile_file_or_parent_refuses_even_through_a_symlink`),
  `crates/sandbox-instabox/tests/runtime_boundary/fixture.py` (the `profile`
  scenarios), and `docs/instabox-runtime.md`, section Workload Boundary.
- **Reason:** The recommended option adds a refusal and a protocol rule, and
  it needs a live check on InstaBox with credentials.

- **Terms:**
  - **Controller:** the InstaBox login user, `Machine.guestUser`. It runs
    every provider exec and has passwordless sudo.
  - **Workload:** the restricted account `sandbox-workload` that runs caller
    code.
  - **Boundary helper:** `boundary.py`, the root Python script that each
    bootstrap runs before any caller work.
  - **Login startup:** the files that the controller's `bash -lc` login
    shell reads before each exec command.
- **Background:**
  - InstaBox runs every exec as the controller with `bash -lc`. The login
    profile runs first, also for `argv`. InstaBox applies the `envs` and
    `cwd` fields of the request after the profile. The InstaBox OpenAPI
    document of 3 December 2026
    (`https://instabox.sh/docs/api-reference/openapi.yaml`) states this
    under the exec route.
  - The section Workload Boundary of `docs/instabox-runtime.md` says:
    "InstaBox runs the controller's login profile before every exec, also
    for `argv`. So the workload must not be able to write any file that this
    login shell reads, or its code could run as the controller."
  - Each process and file call starts with one bootstrap exec. That exec
    runs the boundary helper as root before any caller work.
  - `bootstrap::command` gives the helper a fixed list: `/etc/profile`,
    `/etc/bash.bashrc`, `/etc/environment`, `/data/home/.bash_profile`,
    `/data/home/.bash_login`, `/data/home/.profile`, `/data/home/.bashrc`,
    and the directory `/etc/profile.d`.
  - `verify_workload` collects each listed path, each entry of
    `/etc/profile.d`, each parent directory, and each symlink target
    (`collect_profile_paths`). A child process then drops to the workload
    identity. It refuses work with exit 67 when the workload can write, or
    owns, any collected path.
  - The helper also refuses work with exit 66 when `/data/home` is not a
    `0700` directory that the controller owns. So the workload cannot write
    a file in the controller home by an absolute path.
  - Review round 2 of the same branch fixed a gap in that protection: the
    supervisor entered the caller's directory as root before it dropped to
    the workload identity. Now the workload child enters its directory after
    the drop, so no workload process holds a directory below `/data/home`.
  - The real-account test
    `writable_profile_file_or_parent_refuses_even_through_a_symlink` has four
    scenarios. `profile` makes an entry of the listed directory writable.
    `profile-owner` gives that entry to the workload. `profile-parent` makes
    the parent of the listed files writable. `profile-target` turns the
    listed `/etc/profile` into a symlink through a writable directory.
  - The workload can write `/workspace` and the shared temporary directories
    `/tmp`, `/var/tmp`, and `/dev/shm`.
  - The adapter also accepts machines from snapshots and from imported custom
    images. Their login startup can differ from the template.
  - Each check that the adapter runs inside an exec runs after the login
    startup of that exec. A controller SSH or terminal session, a package
    install, or an InstaBox feature can change the startup between two
    calls. The next exec then runs the changed startup before any check.
    Code that this startup runs can also use the passwordless sudo of the
    controller to remove the evidence before the check runs.
  - `bash -lc` also reads the file that `BASH_ENV` names, after the profile
    files. A local run of bash 5.2 showed this.
  - All options keep the requirement that the adapter or the provider gives
    this guarantee, not the image owner. The protocol doc above states it.
  - The fix gets harder later. Each custom or restored image that consumers
    adopt adds to the images that a refusal, such as option A, refuses.
- **Problem:** The boundary helper checks only the listed files, the entries
  of `/etc/profile.d`, their parents, and their symlink targets. It misses a
  file that one of these scripts loads with a shell command, such as
  `. /workspace/env.sh`. Its check also runs after the login startup of its
  own exec, so it cannot stop a startup that changed between two calls.
- **Impact if no action:** The workload can write a file that the next
  login startup loads, and InstaBox then runs it as the controller. The
  controller has passwordless sudo, so the workload can get root, the
  port-agent credential, and the trusted state.
- **Root question:** How does the adapter keep each file that the login
  startup of an exec reads out of workload write access at the moment that
  this startup runs?
- **Options:**
  - **A.** Admit only a verified login startup. Effort: Medium.
    - Keep a verified set for the configured template version, for example
      the SHA-256 digest of each startup file and of the files that each of
      them loads. The version is `template_version` of
      `InstaboxRuntimeConventions`, which `with_template_version` sets.
    - The boundary helper refuses work when a startup file is outside that
      set. It checks each file that the set loads for workload write access.
    - A needs a rule for a deployment with no template version, because the
      version is optional. The set must also reach the root helper, which
      gets only the fixed arguments of `bootstrap::command` today.
    - A needs the digests first. Only a read of a live template machine with
      InstaBox credentials gives them.
    - Cost: it refuses custom and restored images whose login startup
      differs, also images that the adapter accepts today. Its check still
      runs after the startup of its own exec, so a startup that changed
      between two calls runs once before the refusal.
  - **B.** Install a minimal controller login startup through a trusted image
    preparation path. Bind it to the prepared image, and check it on create
    and restore. Effort: Large.
    - Cost: each existing custom image needs a separate preparation, and the
      image preparation of the InstaBox adapter is not built yet.
  - **C.** Run the controller's login startup in a filesystem view that
    shows no location that the workload can write. Effort: Large.
    - Cost: it needs InstaBox support or a verified namespace design. No
      check has shown the kernel features on InstaBox.
  - **D.** Ask InstaBox for an exec form that runs a command with no shell
    startup file: no `-l`, no `.bashrc`, and no `BASH_ENV`. Send every
    adapter exec in that form when it exists. Effort: Large.
    - D drops the shared assumption that every exec runs the login startup
      first. That assumption holds for the current InstaBox API.
    - Cost: it depends on a provider change with no date. SSH and terminal
      logins of the controller still run the image's startup.
  - **E.** At each bootstrap, as root, replace the controller's login startup
    with root-owned adapter files of fixed content. Effort: Large.
    - Write `/etc/profile`, and a `~/.bash_profile` that bash reads instead
      of `.bash_login` and `.profile`. These files load nothing outside
      root-owned directories. Keep the image's originals aside.
    - Refuse work only when the replacement does not hold, as the desktop
      disable does.
    - E drops the shared assumption that the adapter leaves the image's
      startup files in place. No doc or decision states that assumption.
    - E keeps custom images usable. The user decision of 3 December 2026 on
      a desktop started later made the same kind of choice. It chose a
      runtime disable of the desktop over a refusal of templates with it.
    - Cost: it changes the controller environment of SSH and terminal
      sessions, and it can stop InstaBox features that a startup script
      gives. It needs a live check that exec still works.
  - **F.** Own and seal the startup. Effort: Large.
    - The InstaBox root step `boundary.py`
      (`crates/sandbox-instabox/src/trusted_runtime/helpers/boundary.py`)
      does this work. `bootstrap::command`
      (`crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:18-67`)
      runs it as root after the shared bootstrap. The shared `bootstrap.py`
      also runs on Boat, so the work does not go there.
    - When the InstaBox state root `/data/.sandbox-instabox`
      (`crates/sandbox-instabox/src/trusted_runtime/layout.rs:12`) has no
      seal record, `boundary.py` applies E. Its files also clear `BASH_ENV`.
    - `boundary.py` then seals the two files, for example with the immutable
      file attribute. A later controller session then cannot change the
      startup of the next exec. `boundary.py` records the seal in a
      root-owned file below the state root.
    - When the record exists, `boundary.py` refuses work if the content or
      the seal does not hold. It does not repair them, because the startup
      of that exec already ran. The desktop rule refuses a running desktop
      and does not stop it, for the same reason.
    - The seal can also follow A, when the user prefers to keep the image's
      startup.
    - Cost: the costs of E. Tools that replace a sealed file fail. A
      controller with sudo can still remove the seal on purpose. The image
      scrub of the InstaBox adapter must handle the sealed files and the
      record. A live check must show that the InstaBox disks support and
      keep the attribute, also across snapshot and restore, and that exec
      still works. F adds a refusal and a protocol rule.
- **Left out:**
  - A text search of the startup files for shell includes. It fails the
    goal, because a script can choose a path at run time, for example the
    file that `BASH_ENV` names.
  - A longer fixed list of paths. It fails the goal, because a custom profile
    can still load a file that no list names. A list also misses files that
    bash reads at other times, such as `~/.bash_logout` at the end of an SSH
    or terminal login.
  - A traced controller login at each bootstrap, which records each path
    that startup opens and then checks it. It fails the goal. One run misses
    branches that depend on the environment, the time, or a later login, and
    the image may have no tracer.
  - A check through another InstaBox route before the startup of an exec.
    The file routes read files the same way as exec, their reply gives no
    owner, and they cannot test access as the workload.
  - A check at create time. `docs/sandbox-contract.md:219-221` forbids a
    fallible read before a create, and the snapshot file route refuses
    `/data` paths, which hold the controller home.
  - Exec request fields, such as a `HOME` value in `envs`. InstaBox applies
    them after the login profile, so they cannot change the startup.
  - A sudo rule that permits only the adapter's commands. Workload code
    would still run as the controller, which owns the port-agent credential.
  - Private workload storage alone, for example `/workspace` at mode `0700`.
    It fails the goal, because a profile can still load workload files from
    `/tmp`, `/var/tmp`, and `/dev/shm`. Option C holds the complete form.
  - A resident root watcher that stops the workload when a startup input
    changes. It fails the goal, because a workload write directly after the
    change can come before the watcher acts.
  - A doc rule that makes the image owner responsible. The requirement of
    the section Workload Boundary stays. The user decision of 3 December
    2026 on a desktop started later also rejected a document-only rule for
    the other entry to the same controller account.
- **Wider fix:** C. The controller's startup then runs in a view that shows
  no location that the workload can write, so no list of startup paths is
  needed. It is blocked, because no check has shown the kernel features or
  the provider support on InstaBox.
- **Previous examples:**
  - The real-account test
    `changed_bundle_and_hostile_python_startup_cannot_execute_untrusted_source`
    (`crates/sandbox-runtime-assets/tests/trusted_runtime/race_tests.rs:75`)
    covers the same trust boundary inside Python. The helpers start with
    `python3 -I -S`, so caller-controlled Python startup cannot run. InstaBox
    runs the shell startup before that interpreter starts.
  - The user decision of 3 December 2026 on a desktop started later closed
    the other controller entry, the built-in desktop, with a runtime disable.
- **Related:**
  - `plans/follow-ups/instabox-workload-confinement-wider-fix.md`: option C
    here is part of that wider fix. That item waits for a live check of
    kernel support. This item does not wait for it.
  - `plans/follow-ups/instabox-desktop-listener-rule.md`: the same helper and
    the same real-account fixture. Its fix changes `vnc_running`, and this
    fix changes `verify_workload` or adds a seal step, so the changes do not
    conflict. Neither item waits for the other.
  - `plans/follow-ups/boat-tests-skip-product-helper-launcher.md`: the same
    command and the same test. `bootstrap::command` starts the boundary
    helper through `image::root_command`
    (`crates/sandbox-instabox/src/trusted_runtime/bootstrap.rs:27-51`), and
    option D of that item changes the launch form of that command. `check`
    in `crates/sandbox-instabox/tests/runtime_boundary.rs` keeps its own
    launch form, which option C of that item can move to the product
    builder. This item changes the list of login files in that command and
    the `profile` scenarios of that test. Whichever change lands second
    keeps the other. Neither item waits for the other.
  - `plans/follow-ups/instabox-port-ingress-desktop-rule-scope.md`: the same
    helper. Its option E moves the desktop steps of `verify` into their own
    root entry, and this fix changes `verify_workload` or adds a seal step,
    so the changes do not conflict. Neither item waits for the other.
- **Recommendation:** F. The first recommendation was A. F closes both the
  files that startup loads and a change between two calls. It is the only
  option that does so without a provider change or a namespace design, and
  it keeps imported images usable. It still needs a live check of the
  immutable attribute. C best protects the codebase when InstaBox supports
  that isolation.
- **Action:** ask the user, because F adds a refusal and a protocol rule
  that no requirement covers, and it needs a live check on InstaBox with
  credentials.
