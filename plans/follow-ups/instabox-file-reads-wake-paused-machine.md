# File reads can wake an idle-suspended InstaBox machine

- **Severity:** Medium. **Likelihood:** Common. **Effort:** Small. **Confidence:** Medium. **Harder later:** Yes.
- **Kind:** Fix after merge.
- **Category:** Product bug.
- **Added:** 2026-12-03, from branch
  `calummoore/instabox-runtime-base-ip5a`, review round 1, a new problem from
  the check of finding 57. Review round 2 fixed the wake of read-only exec in
  the branch, so this item keeps only the file-read question. The activity
  question is in `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`.
- **Location:** `crates/sandbox-instabox/src/files/attempt.rs:17-44`
  (`prepare`, which passes `AccessPolicy::WakeOnUse` at `:24`),
  `crates/sandbox-instabox/src/backend/access_gate.rs` (`AccessPolicy`,
  `open_runtime`, and `check_runtime`), `docs/instabox-runtime.md`, section
  Suspend And Resume, the runtime access bullet of
  `crates/sandbox-instabox/README.md`,
  `crates/sandbox-interface/src/read_only.rs` (`read_only_file`), and
  `crates/sandbox-interface/src/capability_files.rs` (`read_file`).
- **Reason:** Cal chose option B on 5 December 2026. The work is outside
  the purpose of the InstaBox adapter branch, so a branch after its merge
  applies it.

- **Terms:**
  - **Access gate:** `open_runtime`, the exact machine read that each process
    and file call runs before its first runtime request.
  - **Access policy:** the `AccessPolicy` value that each caller of the gate
    passes. `ReadyOnly` admits only a ready machine. `WakeOnUse` also admits
    a suspended machine that InstaBox wakes on use.
  - **Wake on use:** InstaBox resumes a suspended machine when a runtime
    request reaches it.
  - **`SandboxReadOnly`:** the shared trait for "lifecycle-invisible reads
    from existing sandboxes" (`crates/sandbox-interface/src/read_only.rs`).
- **Background:**
  - Review round 2 of the same branch gave the access gate a required policy
    with no default. Read-only exec passes `ReadyOnly`, so the gate refuses
    a machine that its read finds suspended. Since fix round 1 of the
    InstaBox screens on 4 December 2026, a screen resize with an
    initialization deadline passes `ReadyOnly` too. Other collected runs and
    streams pass `WakeOnUse`. Each process caller sets its policy in the
    `StreamOptions` of the process entry
    (`crates/sandbox-instabox/src/process/execution.rs:32-38`).
  - Both file calls, the read and the write, prepare their attempt in
    `prepare` (`crates/sandbox-instabox/src/files/attempt.rs:17-44`). That
    function sets `WakeOnUse` in its body (`:24`), so it takes no policy
    from its caller.
  - The gate reads the machine once, in `check_runtime`
    (`crates/sandbox-instabox/src/backend/access_gate.rs:45-66`), before the
    first exec. Nothing holds the machine state between that read and the
    exec. So a suspend in that window can still let a `ReadyOnly` exec wake
    the machine, as
    `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`
    records.
  - Under `WakeOnUse`, the gate admits a `suspended` machine whose newest
    operation is a succeeded suspend with the trigger `memory_pressure`, or
    with `idle` on an `IdleAutoPause` machine. The first exec of the file
    read then wakes the machine.
  - `SandboxFiles::read_file` states no lifecycle rule (`capability_files.rs`).
    `SandboxReadOnly::read_only_file` reads a file "in an owned,
    already-running sandbox without resume or lifetime extension".
  - No type in this repository implements `SandboxReadOnly`. Only the trait
    and a mock contract test
    (`crates/sandbox-interface/tests/read_only_file_contract.rs`) use it. A
    consumer that builds `read_only_file` on a backend has only
    `SandboxFiles::read_file` for it. This item assumes that consumers do so.
  - The section Suspend And Resume of `docs/instabox-runtime.md` says:
    "InstaBox wakes a machine that it suspended for idleness, and a one-shot
    machine that it suspended for low host memory, when a runtime call uses
    it." That rule covers file calls.
  - An orchestrator design call of 1 December 2026 says: "A runtime call on
    a machine that InstaBox suspended for idleness lets InstaBox wake it,
    because that is the purpose of `IdleAutoPause`. Only a manual suspend
    refuses runtime calls." Review round 2 narrowed it for read-only exec
    only.
  - E2B file reads never resume. `read_file` uses `read_only_connection`
    (`crates/sandbox-e2b/src/backend/files.rs`), which reads the sandbox
    with `GET /sandboxes/{id}` only. `read_access` requires `running` with
    `autoResume=false`, and it refuses other states with retryable
    `BackendUnavailable` (`crates/sandbox-e2b/src/control/sandbox_access.rs`).
    The same read access serves read-only exec, a screen resize with a
    deadline (`crates/sandbox-e2b/src/backend/screen_resize.rs:111-121`),
    and every connect of a one-shot sandbox. An E2B resize without a
    deadline uses `mapping::connection` (`:123`).
  - A Boat file read on a stopped sandbox gets a typed state error from the
    Boat gate, because Boat does not wake a sandbox on use.
  - An idle suspend is the normal resting state of an `IdleAutoPause`
    sandbox, the default lifetime of interactive sandboxes. So a read-only
    file read on such a sandbox is normal use.
  - The fix gets harder later. After the adapter ships, a consumer can read
    a file from an idle-paused sandbox to continue work and rely on the
    wake. B then breaks each such consumer.
- **Problem:** A file read on an idle-suspended or memory-suspended machine
  passes the waking gate, and its first exec wakes the machine. A consumer
  that builds `read_only_file` on `read_file` then breaks the promise of no
  resume.
- **Impact if no action:** A lifecycle-invisible file read can resume a
  paused sandbox and start to use compute again. E2B and Boat refuse the same
  read, so consumers see different results on InstaBox.
- **Root question:** How does an InstaBox file read keep the no-resume
  promise of `read_only_file`, while the other runtime calls keep their wake
  on use?
- **Options:**
  - **A.** Keep `WakeOnUse` for file reads. State in the section Suspend And
    Resume that a file read may wake a suspended machine, so a consumer that
    needs a lifecycle-invisible read must check the state first. Effort:
    Small.
    - Cost: a suspend between the consumer check and the read still wakes the
      machine, and InstaBox differs from E2B and Boat.
  - **B.** Pass `ReadyOnly` for file reads, and keep `WakeOnUse` for file
    writes. A file read on a suspended machine then fails with
    `SandboxStateConflict` and the inspection state, and it sends no exec.
    Effort: Small.
    - Give `prepare` of `crates/sandbox-instabox/src/files/attempt.rs` an
      access policy parameter, as `StreamOptions` does for the process
      entry. The read passes `ReadyOnly`, and the write passes `WakeOnUse`.
    - B keeps the window between the gate read and the first exec. A
      suspend in it can still let the read wake the machine. Only the exec
      flag of `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`
      closes that window.
    - Add one sentence to the section Suspend And Resume and to the runtime
      access bullet of the crate README. Add a regression test for an idle
      suspend and a memory-pressure suspend that asserts the typed refusal
      and only `GET` requests.
    - The model for the test is
      `read_only_exec_refuses_wake_on_use_suspends_with_the_inspection_state`
      (`crates/sandbox-instabox/tests/instabox_control/runtime_read_only_tests.rs:19`),
      which review round 2 added for read-only exec. It uses the helpers
      `logged`, `logs`, `one_shot`, and `refuses` of
      `crates/sandbox-instabox/tests/instabox_control/runtime_access_tests.rs:22-67`.
      `refuses` calls `stream_process`, so the file test needs a form that
      calls `read_file`.
    - Cost: a consumer that reads a file from an idle-paused sandbox to
      continue work gets a refusal, and it must resume the sandbox first.
  - **C.** Add a lifecycle field to `BackendReadFileRequest`, so that a
    consumer can ask for a ready-only read, and ordinary reads keep the
    wake. Effort: Large.
    - Cost: a change of the shared interface, of E2B, Boat, and each
      consumer.
- **Left out:**
  - A second state read in the file route before the exec. B gives the same
    refusal with the gate read that already exists, so B is better on every
    point.
  - A suspend after a file read woke the machine. It adds an adapter
    lifecycle change that the read-only trait forbids.
  - A provider flag that refuses a machine that is not running. The final
    read uses exec, so it is the exec flag of
    `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`.
- **Wider fix:** C. A field on the request lets each read state its
  lifecycle need, so no adapter must guess it from the call. It is blocked,
  because it changes the shared interface.
- **Previous examples:** Review round 2 of the same branch gave read-only
  exec the `ReadyOnly` policy for the same reason. Fix round 1 of the
  InstaBox screens gave it to a screen resize with an initialization
  deadline, because bounded initialization must not resume a sandbox. E2B
  never resumes for any file read.
- **Related:**
  - `plans/follow-ups/instabox-read-only-calls-count-as-activity.md`: the
    other read-only question of the same capability: activity on a running
    machine. The two decisions are independent, and neither item waits for
    the other.
  - `plans/follow-ups/instabox-wake-evidence-outage-reports-failed.md`: the
    same access gate. Under B, a refused file read takes its state from the
    evidence result that that item decides. Neither item waits for the
    other.
  - `plans/follow-ups/instabox-one-shot-idle-suspend-reads-failed.md`: a
    weaker link, the same `WakeOnUse` gate rule and the same paragraph of
    `docs/instabox-runtime.md`. Under its option B, `WakeOnUse` also admits
    a one-shot machine that InstaBox suspended for `idle`, so a file read
    can wake it unless file reads get `ReadyOnly`. Neither item waits for
    the other.
  - `plans/follow-ups/instabox-exec-refusal-mapping-not-shared.md`: the same
    function, `prepare` in `crates/sandbox-instabox/src/files/attempt.rs`.
    B here gives it an access policy parameter, and option E there changes
    its error mapping (`:32-43`). The changes do not conflict. Neither item
    waits for the other.
  - `plans/follow-ups/instabox-terminal-wake-allowance.md`: a weaker link,
    the same access policy. That item gives a terminal call that wakes a
    machine more time. Its option C, one wake exec before the budget of a
    call, can serve the `WakeOnUse` paths with a budget that the adapter
    sets, also file calls that keep waking under this item. Process calls
    are not among them, because their absolute budget begins before the
    sandbox connection. Neither item waits for the other.
  - `plans/follow-ups/instabox-one-shot-deadline-not-carried.md`: the same
    functions, `open_runtime` and `check_runtime`. Its option B carries the
    one-shot deletion deadline from admission into each call. Neither item
    waits for the other.
- **Recommendation:** B. It keeps the promise of `read_only_file` with one
  policy parameter of the file preparation, except in the short window
  between the gate read and the exec, and it matches E2B and Boat.
- **Decision:** Cal decided on 5 December 2026 to apply option B, the
  recommendation. A branch after the merge of PR #34 applies it.
- **Action:** fix after merge, apply B, because Cal chose it on 5
  December 2026 and the work is outside the purpose of the InstaBox
  adapter branch.
