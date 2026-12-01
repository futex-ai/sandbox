# sandbox-runtime-assets

`sandbox-runtime-assets` holds the trusted Linux helpers that provider adapters
run inside a sandbox. Most helpers run as root. The image capture wrapper and
the screen resize supervisor run as the workload. The crate also holds the Rust
codecs for the commands, requests, and replies of these helpers. It is an
internal workspace crate and is not published. Only adapter crates depend on
it. Applications depend on `sandbox-interface`, and a composition root depends
on the adapter that it selects. `sandbox-boat` uses the whole crate.
`sandbox-e2b` uses only the atomic file writer and its reconciler. This crate
depends on `sandbox-interface` and on no adapter crate.

## Responsibilities

- Hold the trusted Python helpers: attempt bootstrap, the bundle loader,
  attempt abandonment, the process supervisor, file export and staged writes,
  the terminal supervisor, image maintenance, and the screen resize supervisor.
- Hold the atomic regular-file writer and its reconciler.
- Check the runtime layout of an adapter before a command or a bundle uses it.
- Build the isolated helper commands and the digest-bound request bundle.
- Check the helper replies: process events, file exports, terminal identity
  records, image results, and exit codes.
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
shared, or privileged groups, or that can use sudo. The adapter then uploads a
`manifest::Bundle` as `bundle.json` to the staging directory of the attempt.
The bundle holds the attempt ID, the workload account, the `Manifest`, the
helper sources, and the layout values that the helpers read. The
`command::loader` command checks the owner and the SHA-256 digest of the
bundle, loads the helpers from the bundle, and runs one action.
`command::terminal_launch` checks a terminal discovery tag and builds the
loader command that starts the terminal supervisor. The `command::abandon`
command removes the staging and state of an attempt that did not finish.

The root commands of `command` and `image::root_command` run
`/usr/bin/python3 -I -S` through `sudo -n` and `env -i`. Each command carries
its entry helper in base64. The bundle loader takes the other helpers from the
bundle. Caller argv, working directory, environment, and file paths travel in
the private bundle, not in the command text.

The codecs check each helper reply before an adapter uses it:

- `process::EventDecoder` accepts the supervisor events only in this order:
  hello, started with the workload PID, output, exited, and success.
  `lines::Lines` joins partial event lines across reads and limits their
  length.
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
  root image commands, and parses the size and capture results.
- `exit_codes` names the exit codes and the input acknowledgment of the helpers.

`REGULAR_FILE_WRITE` replaces a regular file through held directory
descriptors. It verifies the SHA-256 digest that the caller computed before it
claims an atomic commit fence. `REGULAR_FILE_CLEANUP` revokes an unclaimed
writer or finishes the exact replacement. The bundle loader runs both for staged
writes and their reconciliation. E2B runs both with its own arguments.
`trusted_runtime::screen_resize` builds the trusted supervisor arguments from
the adapter's budget, helper path, and viewport. It classifies the supervisor's
exit and checks the exact resize acknowledgment.

This crate sends no provider request and holds no credential.

## Quick Start

```bash
cargo build -p sandbox-runtime-assets
cargo test -p sandbox-runtime-assets --test trusted_runtime
cargo test -p sandbox-boat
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
need Linux, passwordless `sudo`, Python 3.10 or later at `/usr/bin/python3`, and
`/usr/bin/unshare`. A host without them fails the tests. The tests contact no
provider and need no credential.

`cargo test -p sandbox-runtime-assets --lib` runs the layout, terminal record,
and resize codec unit tests. `cargo test -p sandbox-boat` tests the codecs
through the Boat callers. `cargo test -p sandbox-e2b regular_file` tests the
writer and the reconciler through E2B. The Boat target
`cargo test -p sandbox-boat --test trusted_runtime` includes the fixture
modules of this crate through `#[path]` and tests the Boat image token helper.
Run it after you change a fixture module.

Adapter values reach the helpers only through the layout, the bundle, or
command arguments. Do not write the path or name of one adapter into a helper.
Each helper argument, bundle field, reply format, and exit code has a Rust
counterpart in this crate. Change both in the same commit. E2B passes its own
arguments to the writer and the reconciler, so a change to their arguments or
exit codes also needs an E2B change. Provider transport and wiring belong in
the adapter.

### Key Code

- `src/trusted_runtime/layout.rs` checks `LayoutParameters` and returns a `RuntimeLayout`.
- `src/trusted_runtime/command.rs` builds the bootstrap, loader, terminal launch, and abandon commands.
- `src/trusted_runtime/manifest.rs` defines `Manifest`, `Bundle`, `TerminalSelector`, and the helper `source_map`.
- `src/trusted_runtime/staged.rs` checks staged payloads and file exports against their size and digest.
- `src/trusted_runtime/process.rs` and `src/trusted_runtime/lines.rs` decode the supervisor event lines in order.
- `src/trusted_runtime/terminal_record.rs` decodes terminal records and builds terminal tags and transcript paths.
- `src/trusted_runtime/screen_resize.rs` builds resize arguments and checks the supervisor outcome and acknowledgment.
- `src/trusted_runtime/image.rs` composes the image helper source, defines its steps, and parses its results.
- `src/trusted_runtime/exit_codes.rs` names the exit codes of the helpers.
- `src/trusted_runtime/helpers/` holds the Python helpers that the adapters run in the sandbox.
- `src/lib.rs` exposes `REGULAR_FILE_WRITE` and `REGULAR_FILE_CLEANUP`, the atomic writer and reconciler.
- `tests/trusted_runtime/mod.rs` runs the helpers with real controller and workload accounts.

### Related Docs

- [File safety](../../docs/sandbox-file-safety.md).
- [Processes](../../docs/sandbox-process-contract.md).
- [Terminals and screens](../../docs/sandbox-terminal-screen-contract.md).
- [Snapshots and image preparation](../../docs/sandbox-image-contract.md).
- [Boat runtime](../../docs/boat-runtime.md).
- [Boat adapter](../../docs/boat-adapter.md).
- [E2B adapter](../../docs/e2b-adapter.md).
