"""Terminate a workload that survives the loss of its detached supervisor."""

import contextlib
import json
import os
import pathlib
import select
import signal
import subprocess
import sys
import time

loader, staging, state, controller, attempt, digest, action, *group = sys.argv[1:]
directory = pathlib.Path(state, attempt)

REQUIRE_PIDFD = '''
import os, sys
loader = sys.argv.pop(1)
def numeric_signal(*args):
    raise AssertionError('a numeric group signal was attempted')
os.killpg = numeric_signal
exec(compile(loader, '<production-loader>', 'exec'))
'''


def wait_for_exit(pidfd, timeout):
    poll = select.poll()
    poll.register(pidfd, select.POLLIN)
    return bool(poll.poll(timeout))


def wait_for_record(path):
    deadline = time.monotonic() + 5
    while not path.exists() and time.monotonic() < deadline:
        time.sleep(0.01)
    return path.read_text()


supervisor = json.loads((directory / 'supervisor.json').read_text())
supervisor_fd = os.pidfd_open(supervisor['pid'])
child_fd = None
member_fd = None
try:
    child = json.loads(wait_for_record(directory / 'child.json'))
    assert child['supervisor'] == supervisor['pid']
    child_fd = os.pidfd_open(child['pid'])
    if group:
        member = int(wait_for_record(pathlib.Path(group[0])))
        assert os.getpgid(member) == child['pid']
        member_fd = os.pidfd_open(member)
    signal.pidfd_send_signal(supervisor_fd, signal.SIGKILL)
    assert wait_for_exit(supervisor_fd, 5000)
    assert not wait_for_exit(child_fd, 0), 'workload did not survive'
    assert member_fd is None or not wait_for_exit(member_fd, 0), 'group member did not survive'
    command = [sys.executable, '-I', '-S', '-c']
    arguments = [loader, staging, state, controller, attempt, digest]
    check = [REQUIRE_PIDFD] if group else []
    result = subprocess.run([*command, *check, *arguments, action], capture_output=True, timeout=5)
    assert result.returncode == 0, (result.returncode, result.stderr)
    assert wait_for_exit(child_fd, 5000), 'terminate did not stop the surviving workload'
    assert member_fd is None or wait_for_exit(member_fd, 5000), 'group member is still running'
    assert not (directory / 'finished').exists()
    cleaned = subprocess.run([*command, *arguments, 'clean'], capture_output=True, timeout=5)
    assert cleaned.returncode == 0, (cleaned.returncode, cleaned.stderr)
    assert not directory.exists() and not pathlib.Path(staging, attempt).exists()
finally:
    for pidfd in (member_fd, child_fd, supervisor_fd):
        if pidfd is not None:
            with contextlib.suppress(ProcessLookupError):
                signal.pidfd_send_signal(pidfd, signal.SIGKILL)
            os.close(pidfd)
