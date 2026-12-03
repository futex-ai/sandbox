"""Report the screen helper's exit or the confirmed stop of its group."""

import os
import signal
import subprocess
import sys
import time


def supervise():
    """Return the reserved helper-end or group-stop status used by Rust."""
    watched = {
        signal.SIGTERM, signal.SIGINT, signal.SIGHUP, signal.SIGQUIT,
        signal.SIGALRM, signal.SIGCHLD,
    }
    signal.pthread_sigmask(signal.SIG_BLOCK, watched)
    signal.signal(signal.SIGCHLD, signal.SIG_DFL)
    cutoff = time.monotonic() + int(sys.argv[1]) / 1000
    helper = subprocess.Popen(
        sys.argv[2:],
        start_new_session=True,
        preexec_fn=lambda: signal.pthread_sigmask(signal.SIG_SETMASK, []),
    )

    while True:
        remaining = cutoff - time.monotonic()
        if remaining <= 0:
            break
        received = signal.sigtimedwait(watched, min(remaining, 0.05))
        if received is not None and received.si_signo != signal.SIGCHLD:
            break
        observed = os.waitid(os.P_PID, helper.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
        if observed is None:
            continue
        if time.monotonic() >= cutoff:
            break
        return 0 if helper.wait() == 0 else 3

    try:
        os.killpg(helper.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    helper.wait()
    return 124


try:
    status = supervise()
except Exception:
    status = 1
sys.exit(status)
