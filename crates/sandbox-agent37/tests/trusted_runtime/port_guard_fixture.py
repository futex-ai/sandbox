"""Run the root guard against sockets owned by real restricted accounts."""

from contextlib import contextmanager
import grp
import os
import pwd
import signal
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory

CASE, GUARD = sys.argv[1:]
PYTHON = ['/usr/bin/python3', '-I', '-S', '-c']
CONTROLLER = 'nobody'
MISSING_WORKLOAD = 'sandbox-fixture-no-such-user'
SERVE = """
import socket
import sys
with socket.socket() as listener:
    listener.bind(('0.0.0.0', 0))
    listener.listen()
    print(listener.getsockname()[1], flush=True)
    sys.stdin.buffer.read(1)
"""


def select_workload():
    accounts = pwd.getpwall()
    for row in sorted(accounts, key=lambda account: account.pw_uid):
        if row.pw_uid == 0 or row.pw_name == CONTROLLER:
            continue
        if any(other != row and (other.pw_uid == row.pw_uid or other.pw_gid == row.pw_gid)
               for other in accounts):
            continue
        group = grp.getgrgid(row.pw_gid)
        if group.gr_name == row.pw_name and not group.gr_mem \
                and os.getgrouplist(row.pw_name, row.pw_gid) == [row.pw_gid]:
            return row
    raise ValueError('a restricted workload account is required')


def assert_guard(port, expected, *, workload, preexec=None):
    result = subprocess.run([*PYTHON, GUARD, CONTROLLER, workload, str(port)],
                            preexec_fn=preexec, capture_output=True, timeout=10)
    assert (result.returncode, result.stdout, result.stderr) == (expected, b'', b''), (
        port, workload, expected, result.returncode, result.stdout, result.stderr)


@contextmanager
def root_listener(family):
    with socket.socket(family) as listener:
        listener.bind(('0.0.0.0' if family == socket.AF_INET else '::', 0))
        listener.listen()
        yield listener.getsockname()[1]


@contextmanager
def workload_listener(preexec):
    with subprocess.Popen([*PYTHON, SERVE], preexec_fn=preexec,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        try:
            port = int(process.stdout.readline())
            yield port
        finally:
            process.stdin.close()
            if process.wait(timeout=10) != 0:
                raise ValueError('workload listener failed')


def workload_ports():
    assert_guard(4173, 0, workload=workload.pw_name)
    with workload_listener(become_workload) as port:
        assert_guard(port, 0, workload=workload.pw_name)


def foreign_ports():
    for family in (socket.AF_INET, socket.AF_INET6):
        with root_listener(family) as port:
            assert_guard(port, 65, workload=workload.pw_name)


def other_ports():
    with workload_listener(become_workload) as port, root_listener(socket.AF_INET) as foreign:
        assert port != foreign
        assert_guard(port, 62, workload=workload.pw_name)


def missing_workload():
    assert MISSING_WORKLOAD not in {row.pw_name for row in pwd.getpwall()}
    assert_guard(4173, 0, workload=MISSING_WORKLOAD)
    with root_listener(socket.AF_INET) as port:
        assert port != 4173
        assert_guard(port, 65, workload=MISSING_WORKLOAD)
        assert_guard(4173, 62, workload=MISSING_WORKLOAD)
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(b'\0sandbox-fixture-listener')
        listener.listen()
        assert_guard(4173, 62, workload=MISSING_WORKLOAD)
    with TemporaryDirectory() as directory, socket.socket(socket.AF_UNIX) as listener:
        os.chmod(directory, 0o755)
        path = os.path.join(directory, 'listener.sock')
        listener.bind(path)
        os.chmod(path, 0o777)
        listener.listen()
        assert_guard(4173, 0, workload=MISSING_WORKLOAD)


def malformed_port():
    for port in ('04173', '+4173', '4173 ', '0', '65536', '４１７３'):
        assert_guard(port, 63, workload=workload.pw_name)


def unsafe_identity():
    assert_guard(4173, 63, workload=workload.pw_name, preexec=become_workload)
    for name in (CONTROLLER, 'root'):
        assert_guard(4173, 61, workload=name)


def become_workload():
    os.setgroups([])
    os.setgid(workload.pw_gid)
    os.setuid(workload.pw_uid)


signal.alarm(30)
workload = select_workload()
globals()[CASE]()
print(CASE)
