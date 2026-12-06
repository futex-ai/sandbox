# InstaBox Terminals, Images, And Screens

These requirements apply to InstaBox terminals, image preparation, and
screens. They are part of the [InstaBox adapter contract](instabox-adapter.md).
That page states the configuration, creation, lifetimes, and snapshots that
these capabilities use. The [InstaBox runtime contract](instabox-runtime.md)
states the workload boundary, the built-in desktop, suspend and resume,
processes, files, and port ingress that these capabilities use.

## Terminals

Terminal shells run as the workload, and the
[terminal contract](sandbox-terminal-screen-contract.md) applies in full. Each
terminal has one detached trusted root supervisor, which the adapter starts
through exec. The adapter does not use the InstaBox terminal WebSocket, SSH,
or mosh, because each logs in as the controller and gives no input
acknowledgment. It does not use a resident root agent, because it uses the
trusted helpers that it shares with Boat instead of a resident root service.

Exec stdin takes at most 1 MiB. So input of at most 786,432 bytes (768 KiB)
travels inline as base64 on the stdin of the trusted input helper. That is the
largest input whose base64 form fits the 1 MiB stdin limit. Such input never
waits on disk before delivery. Larger input, up to the shared 4 MiB, travels
through private controller staging. The adapter does not stage every input,
because InstaBox stdin removes the reason to stage, and typed input can hold
passwords. It keeps the shared 4 MiB limit instead of a lower InstaBox limit,
so that consumers meet the same limit as on E2B and Boat.

In one exec, an output read checks the terminal record, opens the transcript
under the same storage lock, and exports the requested range. So the state,
the size, and the bytes of one read come from one check of the terminal. A
read with a wait waits for new output inside that exec. The exec holds one
slot of the shared pool for up to the wait, at most 30 seconds. The adapter
does not poll with a series of short execs, because each poll sends several
requests to the shared pool.

Every InstaBox terminal has its identity record, so the selector-only fallback
of the terminal contract does not apply. A read whose transcript is gone fails
with `NotFound` for the terminal, in every terminal state.

The input helper removes staged input after delivery and after a failure that
it detects. When neither the input helper nor the adapter's cleanup can run,
for example because the machine is suspended after the upload, the bytes stay
in private controller staging. Today only machine deletion removes them, and a
saved snapshot of that machine can contain them. The same is true for a
transcript range that the adapter exported and could not clean up.

After a resume that boots fresh, an old terminal reports `Exited` with its
retained transcript, and no new process can match its identity.

Restored cleanup stops the terminal supervisors and removes all terminal
storage. It also stops `sandbox-drive-*` helpers, unmounts `/drives/me`, and
removes `/tmp/sandbox-drive`, as on E2B and Boat.

Create, recovery, input, and close each have a 45-second budget. An inspection
has 20 seconds, an output read has the wait plus 20 seconds, and restored
cleanup has 300 seconds. The adapter does not use shorter budgets, because
each trusted helper call needs several InstaBox execs, and each exec takes
about 2 seconds or more.

## Image Preparation

Preparation requires a platform owner and validates every staged file and
command before provider access. Image sources are `IdleAutoPause` machines.
The first provider request reads the source. A browser-session source fails
first, with the same typed error that snapshot capture gives,
`RuntimeConsumerRequired`, whatever its lifetime. Another source whose labels
do not give the `IdleAutoPause` lifetime fails with a state conflict and the
`Failed` state. Preparation sends no runtime request to a refused source.
Setup and verification run as the workload in non-login shells.

The scrub runs every shared scrub step and stops the processes with the
configured image process names. It stops every workload process before the
measurement, because a live InstaBox snapshot does not pause the source and a
later write can land in the snapshot. It removes every port-token record, so a
prepared image holds no private-port token. The scrub fails when the workload
can read or owns the port-agent credential. It removes only completed adapter
staging.

The scrub zeroes every byte of `/data/swapfile`, because a snapshot carries
that file and it can hold paged-out secrets. When the file is active swap, the
scrub turns it off before it zeroes the file, so that no later page-out writes
memory into it. Preparation fails when the file stays active swap or when the
scrub cannot zero it. A missing swapfile passes only when it is not active
swap.

The size measurement runs as root and never returns a partial total. It
measures the root filesystem and `/data`, because a snapshot carries both. When
`/data` is on the root filesystem, the measurement does not count it twice.

## Screens

Screens use the E2B design, which [Boat](boat-runtime.md#screens) also uses.
The sandbox starts from a screen-capable snapshot. A template helper at the
configured screen-helper path runs as the workload. Consumers reach the screen
through port ingress. Every resize runs under the trusted supervisor and
accepts only the three proven outcomes of the
[E2B contract](e2b-terminals-images-and-screens.md#screens). A resize that
fails before the trusted supervisor can start the helper returns the typed
error of that failure and needs no cleanup, as that contract says. A refusal
that InstaBox confirms for the step that lets the supervisor start counts as
such a failure.

A screen template must not use X display `:1`. Each runtime call holds that
display with root-owned X lock files, as
[Built-In Desktop](instabox-runtime.md#built-in-desktop) says, so an X server
cannot start there. The runtime refusal of Built-In Desktop applies to the
servers of a screen template too. The bridges of a screen template must use
ports that [port ingress](instabox-runtime.md#port-ingress) accepts: 1024 to
65535, except 5901 and 6768. They must listen on a non-loopback address,
because port ingress requires that of every app.

The adapter never uses the built-in desktop for screens. Its VNC server has no
password and runs as the controller. Its sizes of 800 to 2,560 by 600 to 1,600
pixels are also narrower than the shared viewport range. Capability discovery
reports dynamic resize only when the template helper reports the shared
viewport range, so a template that reports the range of the built-in desktop
gets no dynamic resize.
