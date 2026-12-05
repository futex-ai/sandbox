"""Bound collected terminal actions while keeping the pinned loader in process."""

import base64
import errno
import fcntl
import signal
import sys
import time

TERMINAL_ACTION_BUSY = 85
TERMINAL_ACTION_EXPIRED = 86
INPUT_FINISH_RESERVE_MS = 250


def lock_terminal_action(fd, until):
    while True:
        remaining = until - time.monotonic()
        if remaining <= 0:
            raise SystemExit(TERMINAL_ACTION_BUSY)
        try:
            fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
            return
        except BlockingIOError:
            time.sleep(min(0.01, remaining))


def expire_terminal_action(_signum, _frame):
    os._exit(TERMINAL_ACTION_EXPIRED)


def terminal_action(budget_ms, lock, loader, *arguments):
    until = time.monotonic() + int(budget_ms) / 1000
    action = arguments[5]
    if (os.geteuid() != 0 or action not in ('terminal-init', 'terminal-identity',
            'terminal-input', 'terminal-close', 'read', 'terminal-restore-cleanup')):
        raise ValueError()
    if lock != ('none' if action in ('read', 'terminal-restore-cleanup') else 'shared'):
        raise ValueError()

    with contextlib.ExitStack() as held:
        if lock == 'shared':
            parent, _ = terminal_path_parent(arguments[1] + '/terminals')
            held.callback(os.close, parent)
            lock_terminal_action(parent, until)

        signal.signal(signal.SIGALRM, expire_terminal_action)
        remaining = until - time.monotonic()
        if remaining <= 0:
            raise SystemExit(TERMINAL_ACTION_EXPIRED)
        signal.setitimer(signal.ITIMER_REAL, remaining)
        try:
            source = compile(base64.b64decode(loader, validate=True), '<terminal-loader>', 'exec')
            if action == 'terminal-input':
                *pinned, expected = arguments
                pinned[4] = bind_terminal_input(held, *pinned[:5], expected)
                # The loader starts its input clock after lock and bundle preparation.
                remaining_ms = int((until - time.monotonic()) * 1000)
                input_ms = min(int(pinned[6]), max(0, remaining_ms - INPUT_FINISH_RESERVE_MS))
                pinned[6] = str(input_ms)
            else:
                pinned = arguments
            sys.argv = [sys.argv[0], *pinned]
            exec(source, {'__name__': '__main__'})
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)


try:
    terminal_action(*sys.argv[1:])
except OSError as error:
    raise SystemExit(46 if error.errno in (errno.ELOOP, errno.ENOTDIR) else 49) from None
except Exception:
    raise SystemExit(49) from None
