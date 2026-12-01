"""Start a resize helper and advance the supervisor clock after child readiness."""

import ctypes
import json
import os
from pathlib import Path
import subprocess
import sys


CLOCK_PROLOGUE = """
import os
import sys
import time

step = int(sys.argv[1]) / 1000 + 1.0
clock = 0.0

def readiness_monotonic():
    global clock
    if clock == 0.0:
        if not os.path.exists('resize-ready'):
            return 0.0
        open('clock-advanced', 'x').close()
    clock += step
    return clock

time.monotonic = readiness_monotonic
"""


CHILD = """
import json
import os
from pathlib import Path
import sys

helper = int(sys.argv[1])
assert os.getppid() == helper
assert os.getpgrp() == helper
ready = Path('resize-started')
ready.write_text(json.dumps([helper, os.getpid(), os.getuid()]))
ready.rename('resize-ready')
os.read(0, 1)
"""


def run(supervisor, workspace):
    """Reap the fixture child and report whether the supervisor killed it."""
    pr_set_child_subreaper = 36
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(pr_set_child_subreaper, 1, 0, 0, 0) != 0:
        raise OSError(ctypes.get_errno(), 'set child subreaper')

    helper = f"""
import os
import subprocess
import sys

child = subprocess.Popen([sys.executable, '-I', '-S', '-c', {CHILD!r}, str(os.getpid())])
# Preserve the child's wait status for the fixture subreaper.
observed = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOWAIT)
status = observed.si_status if observed.si_code == os.CLD_EXITED else -observed.si_status
os._exit(status)
"""
    python = [sys.executable, '-I', '-S', '-c']
    argv = python + [CLOCK_PROLOGUE + supervisor, '12000'] + python + [helper]
    with subprocess.Popen(argv, cwd=workspace, stdin=subprocess.PIPE) as process:
        try:
            supervisor_status = process.wait(timeout=10)
        finally:
            process.stdin.close()
            if process.poll() is None:
                process.kill()

    directory = Path(workspace)
    helper_pid, child_pid, uid = json.loads((directory / 'resize-ready').read_text())
    helper_status = reap(helper_pid)
    child_status = reap(child_pid)
    print(json.dumps({
        'supervisor_status': supervisor_status,
        'clock_advanced': (directory / 'clock-advanced').exists(),
        'helper_reaped_by_supervisor': helper_status is None,
        'child_status': child_status,
        'uid': uid,
    }))


def reap(pid):
    try:
        _, status = os.waitpid(pid, 0)
    except ChildProcessError:
        return None
    return os.waitstatus_to_exitcode(status)
