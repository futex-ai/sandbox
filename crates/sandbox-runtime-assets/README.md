# sandbox-runtime-assets

`sandbox-runtime-assets` holds the trusted Linux helpers that provider adapters
run inside a sandbox. Most helpers run as root. The image capture wrapper and
the screen resize supervisor run as the workload. The crate also holds the Rust
codecs for the commands, requests, and replies of these helpers. It is an
internal workspace crate and is not published. Only adapter crates depend on
it. Applications depend on `sandbox-interface`, and a composition root depends
on the adapter that it selects. `sandbox-boat` uses every part except the
adapter options, the `attach` codec, and the screen capability decoder.
`sandbox-instabox` uses the layout, the attempt commands with the adapter
options, the bundle, the exit codes, and the process, file, terminal record,
`attach`, and `image` codecs. It uses the image maintenance source with its
own extension, the image capture wrapper, and the screen resize supervisor
with its codec and the screen capability decoder. It also runs its own
boundary helper through `image::root_command`. `sandbox-e2b` uses only the
atomic file writer and its reconciler. This crate depends on
`sandbox-interface` and on no adapter crate.

## Responsibilities

- Hold the trusted Python helpers: attempt bootstrap, the bundle loader,
  attempt abandonment, the process supervisor and its event-log reader, file
  export and staged or inline writes, the terminal supervisor, image
  maintenance, and the screen resize supervisor.
- Hold the atomic regular-file writer and its reconciler.
- Check the runtime layout of an adapter before a command or a bundle uses it.
- Build the isolated helper commands and the digest-bound request bundle.
- Check the helper replies: process events, event-log frames, file exports,
  terminal identity records, image results, screen capability replies, and
  exit codes.
- Keep provider transport, credentials, deadlines, and wiring out of this crate.
  Each adapter owns them.

## What This Crate Does

`LayoutParameters` holds the values of one adapter: the controller account, its
home, the staging root below that home, the root state directory, the
workspace, the terminal record schema ID, the terminal
supervisor process name, and the prefix of the atomic-write temporary
directory. `RuntimeLayout::new` checks these values. It is a `const fn`, so an
adapter can check a fixed layout at compile time. The command builders, the
bundle, and the terminal record decoder accept only a checked `RuntimeLayout`.
Terminal storage is the `terminals` directory below the checked root state.
`RuntimeLayout::terminal_storage_path` gives adapters the same path for
transcript reads.

`layout::DRIVE_PATHS` holds the provider-neutral contract paths `/drives/me`
and `/tmp/sandbox-drive`. Every adapter runs drive cleanup. The shared image
scrub and restored terminal cleanup use those paths.

One helper request is an attempt with a 32-character hexadecimal ID. The
`command::bootstrap` command makes the controller home private and creates the
private staging and root state of the attempt. It creates the workspace when it
is missing. When the workload account is missing, bootstrap creates it only if
its name is `sandbox-workload` (`layout::DEFAULT_WORKLOAD_USER`). Bootstrap
refuses a workload that is root or the controller, that has supplementary,
shared, or privileged groups, or that can use sudo. The adapter then puts a
`manifest::Bundle` as `bundle.json` in the staging directory of the attempt,
with a provider upload or from exec stdin.
The bundle holds the attempt ID, the workload account, the `Manifest`, the
helper sources, and the layout values that the helpers read. The
`command::loader` command checks the owner and the SHA-256 digest of the
bundle, loads the helpers from the bundle, and runs one action.
`command::terminal_launch` checks a terminal discovery tag and builds the
loader command that starts the terminal supervisor. The `command::abandon`
command removes the staging and state of an attempt that did not finish.

An adapter can select these options. Boat selects none of them, so its
commands use the defaults.

- `command::bootstrap_with_controller_ancestor` adds the `controller-ancestor`
  argument to the bootstrap. With it, a directory above the root state can
  belong to the controller instead of root. The root state itself must still
  belong to root and have mode `0700`.
- `command::detached_supervise` runs the `supervise` action in its detached
  mode. The supervisor starts a new session and records its PID, start time,
  and boot ID. It writes its events to a private root-owned `events.log` in the
  attempt state instead of stdout. The launcher exits after the hello event, so
  the supervisor outlives the provider command. When the log would pass
  384 MiB, the supervisor kills the workload process group and ends.
- With the detached mode, `attach::command` builds the `attach` action. It
  reads the event log from an exact byte offset for at most 540 seconds
  (`attach::MAX_BUDGET`), so that one read fits in a provider exec limit of
  600 seconds. The helper prints one JSON frame on each line. A `data` frame
  holds up to 32 KiB of log bytes in base64. One terminal frame ends each
  read: `end` when the supervisor finished and the log is drained,
  `reconnect` when the budget ended, and `lost` when the supervisor stopped
  before it finished.
- `command::assemble_inline` runs the `assemble` action in its `stdin` mode.
  The helper reads the payload as base64 from stdin, at most 1 MiB of base64.
  It checks the exact decoded size and the caller's SHA-256 digest from the
  manifest before it stores the root-owned payload. The default mode assembles
  the uploaded chunks.
- `command::terminal_launch_detached` runs the command of
  `command::terminal_launch` through `setsid -f` with null standard streams.
  The supervisor starts in a new session. The provider command returns at
  once, and the supervisor outlives it. The Python argv and the tag check stay
  the same.
- `Bundle::with_terminal_controller_ancestor` applies the rule of
  `command::bootstrap_with_controller_ancestor` to terminal storage. With it,
  the terminal helpers accept a controller-owned directory above the root
  state only when no group and no other user can write that directory. The
  root state and the terminal storage must still belong to root. The root
  state must also have mode `0700`. Restored drive cleanup keeps the root-only
  rule.
- With `command::loader`, the `terminal-input` action accepts the argument
  `stdin:<budget_ms>`. In that form, the helper reads the input as base64 from
  stdin, at most 1 MiB of base64. It checks the exact decoded size and the
  caller's SHA-256 digest from the manifest before delivery. The input never
  waits on disk. The default `<budget_ms>` form reads the staged input file and
  then removes it.
- With `command::loader`, the `terminal-identity` action accepts an optional
  read argument, `<offset>:<max_bytes>:<budget_ms>`. The offset and
  `max_bytes` are 0 to 256 MiB. The budget is 0 to 30,000 milliseconds, and a
  budget of 0 gives one check. While the terminal is ready and its transcript
  holds no byte past the offset, the helper waits. It checks again every 0.25
  seconds. It releases the storage lock between checks. The helper stops
  waiting when the transcript passes the offset, when the terminal is no
  longer ready, or when the budget ends. At that final check, while it holds
  the shared storage lock, it resolves the record and opens
  `<terminal ID>.log` without following a symlink. After it releases the
  lock, it prints the record line, which is the same as without the argument.
  Then it exports at most `max_bytes` from the offset out of the open
  descriptor into staging chunks. It prints the header of a file export as a
  second line. A record without its transcript ends with exit 44 and empty
  stdout.

The `terminate` action kills the workload process group only when the PID, the
start time, the supervisor, and the boot ID in the process record all match.
When the record is from an earlier boot, `terminate` succeeds without a kill,
because that PID can now belong to another process. This check is not an
option, so Boat's `terminate` uses it too.

The root commands of `command` and `image::root_command` run
`/usr/bin/python3 -I -S` through `sudo -n` and `env -i`. Each command carries
its entry helper in base64. The bundle loader takes the other helpers from the
bundle. Caller argv, working directory, environment, and file paths travel in
the private bundle, not in the command text. An adapter can also run its own
helper as root with `image::root_command`, as InstaBox does for its boundary
check.

The codecs check each helper reply before an adapter uses it:

- `process::EventDecoder` accepts the supervisor events only in this order:
  hello, started with the workload PID, output, exited, and success.
  `lines::Lines` joins partial event lines across reads and limits their
  length.
- `attach::Decoder` checks the frames of one `attach` read. It accepts a frame
  only when its version, attempt ID, and offset match, and a `data` frame only
  with 1 byte to 32 KiB of data. After one terminal frame, it accepts no more.
  It gives the offset where the next read starts. An adapter then decodes the
  data bytes with `process::EventDecoder`.
- `staged::StagedPayload` gives the size and digest that a helper checks before
  it uses uploaded bytes. `staged::ReadResult` checks the header of a file
  export, each chunk length, and the final digest. A staged chunk holds at most
  4 MiB.
- `terminal_record::decode` accepts an identity record only when its schema ID,
  terminal ID, tag, and any expected operation and process selector match.
  It returns the terminal ID and selector together with the reported state.
  `TerminalIdentity` gives the transcript name and its path under the checked
  terminal directory.
- `image` adds an adapter extension to the image maintenance source, builds the
  root image commands, and parses the size and capture results. The
  `image::MEASURE` entry takes the roots to measure as arguments. With no
  root, it measures `/`, as Boat uses it. InstaBox passes `/` and `/data`.
  Each root must exist and be a canonical absolute path with no symlink
  component. The entry passes every root to one `du` run and returns its
  total. With two or more roots, `du` counts each file once. So a root inside
  another root, or a bind mount of a measured directory, does not count
  twice. With one root, such as the default `/` that Boat measures, `du`
  counts a same-device bind mount twice: once at the mount and once at its
  source.
- `exit_codes` names the exit codes and the input acknowledgment of the helpers.

`REGULAR_FILE_WRITE` replaces a regular file through held directory
descriptors. It verifies the SHA-256 digest that the caller computed before it
claims an atomic commit fence. `REGULAR_FILE_CLEANUP` revokes an unclaimed
writer or finishes the exact replacement. The bundle loader runs both for staged
writes and their reconciliation. E2B runs both with its own arguments.
`trusted_runtime::screen_resize` builds the trusted supervisor arguments from
the adapter's budget, helper path, and viewport. It classifies the supervisor's
exit and checks the exact resize acknowledgment. Its `capabilities` function
decodes the capability reply of the screen helper. It gives dynamic resize only
for a JSON object with `version` 1, `features.dynamic_resize` true, and the
exact shared viewport bounds. Unknown fields pass. Every other reply, a JSON
array included, gives no dynamic resize.

This crate sends no provider request and holds no credential.

## Quick Start

```bash
cargo build -p sandbox-runtime-assets
cargo test -p sandbox-runtime-assets --test trusted_runtime
cargo test -p sandbox-boat
cargo test -p sandbox-instabox
cargo test -p sandbox-e2b regular_file
```

The `trusted_runtime` tests need passwordless `sudo`. See
[Development](#development).

An adapter checks its layout one time and builds its commands from it:

```rust
use sandbox_runtime_assets::trusted_runtime::{
    command,
    layout::{DEFAULT_WORKLOAD_USER, LayoutParameters, RuntimeLayout},
};

// An invalid value stops the build, because the check runs at compile time.
const LAYOUT: RuntimeLayout<'static> = match RuntimeLayout::new(LayoutParameters {
    controller: "user",
    controller_home: "/home/user",
    staging_root: "/home/user/.sandbox-example",
    state_root: "/var/lib/sandbox-example",
    workspace: "/workspace",
    terminal_schema: "sandbox-example-terminal-identity-v1",
    terminal_process_name: "example-term",
    write_temp_prefix: ".sandbox-example-write-",
}) {
    Ok(layout) => layout,
    Err(_) => panic!("invalid trusted runtime layout"),
};

fn main() {
    let attempt = "0123456789abcdef0123456789abcdef";
    let bootstrap = command::bootstrap(&LAYOUT, DEFAULT_WORKLOAD_USER, attempt);
    let bundle_path = command::staged_path(&LAYOUT, attempt, "bundle.json");
    println!("{bootstrap}\n{bundle_path}");
}
```

## Development

`cargo test -p sandbox-runtime-assets --test trusted_runtime` runs the
production helpers on the local host, as root or as the workload. The current
user is the controller. The tests select an existing restricted account as the
workload and use disposable directories. They change no system account. They
need Linux, passwordless `sudo`, Python 3.10 or later at `/usr/bin/python3`,
`/usr/bin/unshare`, and `/usr/bin/setsid`. A host without them fails the
tests. The tests contact no provider and need no credential.

`cargo test -p sandbox-runtime-assets --lib` runs the layout, terminal record,
terminal launch, resize, capability, and `attach` codec unit tests.
`cargo test -p sandbox-boat` tests the codecs through the Boat callers.
`cargo test -p sandbox-instabox` tests the detached `supervise`, `attach`, and
inline `assemble` calls, the terminal and image commands, and the `attach`,
terminal record, and `image` codecs through the InstaBox callers on a local
TLS fake server. That fake server does not run the helpers.
`cargo test -p sandbox-e2b regular_file` tests the writer and the reconciler
through E2B. The Boat target
`cargo test -p sandbox-boat --test trusted_runtime` includes the fixture
modules of this crate through `#[path]` and tests the Boat image token helper.
Run it after you change a fixture module.

The InstaBox target `cargo test -p sandbox-instabox --test runtime_image` runs
the InstaBox image extension as root through the image loader of this crate.
That extension calls functions of the image maintenance source. Run that
target after you change an image helper.

Adapter values reach the helpers only through the layout, the bundle, or
command arguments. Do not write the path or name of one adapter into a helper.
Each helper argument, bundle field, reply format, and exit code has a Rust
counterpart in this crate. Change both in the same commit. E2B passes its own
arguments to the writer and the reconciler, so a change to their arguments or
exit codes also needs an E2B change. Provider transport and wiring belong in
the adapter.

Put a provider-neutral helper or codec in this crate. Do not copy it into an
adapter. Earlier copies drifted apart, and one copy keeps each fix in step for
every adapter. Only a provider-only step, such as the Boat image token helper,
stays in its adapter.

### Key Code

- `src/trusted_runtime/layout.rs` checks `LayoutParameters` and returns a `RuntimeLayout`.
- `src/trusted_runtime/command.rs` builds the bootstrap, loader, detached supervise, inline assemble, terminal launch, detached terminal launch, and abandon commands.
- `src/trusted_runtime/attach.rs` builds the `attach` command and checks its frames in offset order.
- `src/trusted_runtime/manifest.rs` defines `Manifest`, `Bundle`, `TerminalSelector`, and the helper `source_map`.
- `src/trusted_runtime/staged.rs` checks staged payloads and file exports against their size and digest.
- `src/trusted_runtime/process.rs` and `src/trusted_runtime/lines.rs` decode the supervisor event lines in order.
- `src/trusted_runtime/terminal_record.rs` decodes terminal records and builds terminal tags and transcript paths.
- `src/trusted_runtime/screen_resize.rs` builds resize arguments, checks the supervisor outcome and acknowledgment, and decodes the screen capability reply.
- `src/trusted_runtime/image.rs` composes the image helper source, defines its steps, and parses its results.
- `src/trusted_runtime/exit_codes.rs` names the exit codes of the helpers.
- `src/trusted_runtime/helpers/` holds the Python helpers that the adapters run in the sandbox.
- `src/lib.rs` exposes `REGULAR_FILE_WRITE` and `REGULAR_FILE_CLEANUP`, the atomic writer and reconciler.
- `tests/trusted_runtime/mod.rs` runs the helpers with real controller and workload accounts.
- `tests/trusted_runtime/detached_process_tests.rs` and `inline_file_tests.rs` run the detached supervisor, `attach`, the log limit, the boot-ID check of `terminate`, and inline assembly with real accounts.
- `tests/trusted_runtime/terminal_inline_tests.rs`, `terminal_wait_tests.rs`, `terminal_controller_storage_tests.rs`, and `terminal_detached_tests.rs` run inline terminal input, the waiting identity read with its export, terminal storage below a controller-owned directory, and the generated detached launch command with real accounts.
- `src/trusted_runtime/_tests_/screen_capabilities_tests.rs` tests the capability decoder with the exact shared viewport range, extra fields, and refused reply shapes and values.

### Related Docs

- [File safety](../../docs/sandbox-file-safety.md).
- [Processes](../../docs/sandbox-process-contract.md).
- [Terminals and screens](../../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../../docs/sandbox-image-contract.md).
- [Boat runtime](../../docs/boat-runtime.md).
- [Boat adapter](../../docs/boat-adapter.md).
- [InstaBox runtime](../../docs/instabox-runtime.md).
- [InstaBox terminals, images, and screens](../../docs/instabox-terminals-images-and-screens.md).
- [InstaBox adapter](../../docs/instabox-adapter.md).
- [E2B adapter](../../docs/e2b-adapter.md).
- [E2B files and processes](../../docs/e2b-files-and-processes.md).
- [E2B terminals, images, and screens](../../docs/e2b-terminals-images-and-screens.md).
