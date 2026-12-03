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

loader, staging, state, controller, attempt, digest, action = sys.argv[1:]
directory = pathlib.Path(state, attempt)


def wait_for_exit(pidfd, timeout):
    poll = select.poll()
    poll.register(pidfd, select.POLLIN)
    return bool(poll.poll(timeout))


supervisor = json.loads((directory / 'supervisor.json').read_text())
supervisor_fd = os.pidfd_open(supervisor['pid'])
child_fd = None
try:
    deadline = time.monotonic() + 5
    record = directory / 'child.json'
    while not record.exists() and time.monotonic() < deadline:
        time.sleep(0.01)
    child = json.loads(record.read_text())
    assert child['supervisor'] == supervisor['pid']
    child_fd = os.pidfd_open(child['pid'])
    signal.pidfd_send_signal(supervisor_fd, signal.SIGKILL)
    assert wait_for_exit(supervisor_fd, 5000)
    assert not wait_for_exit(child_fd, 0), 'workload did not survive'
    command = [sys.executable, '-I', '-S', '-c', loader, staging, state, controller, attempt, digest]
    result = subprocess.run([*command, action], capture_output=True, timeout=5)
    assert result.returncode == 0, (result.returncode, result.stderr)
    assert wait_for_exit(child_fd, 5000), 'terminate did not stop the surviving workload'
    assert not (directory / 'finished').exists()
    cleaned = subprocess.run([*command, 'clean'], capture_output=True, timeout=5)
    assert cleaned.returncode == 0, (cleaned.returncode, cleaned.stderr)
    assert not directory.exists() and not pathlib.Path(staging, attempt).exists()
finally:
    for pidfd in (child_fd, supervisor_fd):
        if pidfd is not None:
            with contextlib.suppress(ProcessLookupError):
                signal.pidfd_send_signal(pidfd, signal.SIGKILL)
            os.close(pidfd)
