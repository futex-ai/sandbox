"""Run the root guard against sockets owned by real restricted accounts."""

from contextlib import contextmanager
import grp
import os
from pathlib import Path
import pwd
import signal
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory

CASE, GUARD, *EXTRA = sys.argv[1:]
PYTHON = ['/usr/bin/python3', '-I', '-S', '-c']
CONTROLLER = 'nobody'
MISSING_WORKLOAD = 'sandbox-fixture-no-such-user'
STATE = '/var/lib/sandbox-runtime'
SERVE = """
import socket
import sys
with socket.socket() as listener:
    listener.bind(('0.0.0.0', 0))
    print(listener.getsockname()[1], flush=True)
    if sys.stdin.buffer.read(1):
        listener.listen()
        print('listening', flush=True)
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


def assert_guard(port, expected, *, workload, preexec=None, controller=CONTROLLER,
                 state=STATE):
    result = subprocess.run([*PYTHON, GUARD, controller, workload, state, str(port)],
                            preexec_fn=preexec, capture_output=True, timeout=10)
    assert (result.returncode, result.stdout, result.stderr) == (expected, b'', b''), (
        port, workload, expected, result.returncode, result.stdout, result.stderr)


@contextmanager
def root_listener(family):
    with socket.socket(family) as listener:
        listener.bind(('0.0.0.0' if family == socket.AF_INET else '::', 0))
        listener.listen()
        yield listener


@contextmanager
def bound_workload_socket(preexec):
    with subprocess.Popen([*PYTHON, SERVE], preexec_fn=preexec,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        try:
            port = int(process.stdout.readline())
            yield port, process
        finally:
            close_workload_socket(process)


def start_listening(process):
    process.stdin.write(b'1')
    process.stdin.flush()
    assert process.stdout.readline() == b'listening\n'


def close_workload_socket(process):
    process.stdin.close()
    assert process.wait(timeout=10) == 0


@contextmanager
def workload_listener(preexec):
    with bound_workload_socket(preexec) as (port, process):
        start_listening(process)
        yield port


def assert_guard_after_table_change(reader, listener_port, change, expected, workload_name):
    helpers = {'__name__': 'fixture'}
    exec(compile(GUARD, '<port guard>', 'exec'), helpers)
    read_table = helpers[reader]
    snapshots = []

    def read_with_change(*args):
        if len(snapshots) == 1:
            change()
        snapshot = read_table(*args)
        snapshots.append(snapshot)
        return snapshot

    helpers[reader] = read_with_change
    with socket.socket() as unused_port:
        unused_port.bind(('0.0.0.0', 0))
        port = listener_port if reader == 'tcp_listeners_on' else unused_port.getsockname()[1]
        result = None
        try:
            helpers['port_guard'](CONTROLLER, workload_name, STATE, str(port))
        except ValueError as error:
            result = type(error)
        except SystemExit as error:
            result = error.code

    assert len(snapshots) == 2, (reader, snapshots, result)
    assert snapshots[0] != snapshots[1], (reader, listener_port, snapshots)
    assert result == expected, (reader, listener_port, workload_name, expected, result)


def check_opening_listener(reader):
    with bound_workload_socket(become_workload) as (port, process):
        assert_guard_after_table_change(reader, port, lambda: start_listening(process),
                                        ValueError, workload.pw_name)


def check_listener_uid_change(reader):
    with root_listener(socket.AF_INET) as listener:
        assert_guard_after_table_change(reader, listener.getsockname()[1],
                                        lambda: os.fchown(listener.fileno(), workload.pw_uid, -1),
                                        ValueError, workload.pw_name)


def check_closing_foreign_listener(expected, workload_name):
    with root_listener(socket.AF_INET) as listener:
        assert_guard_after_table_change('listeners', listener.getsockname()[1], listener.close,
                                        expected, workload_name)


def listener_opens():
    check_opening_listener('listeners')


def listener_changes():
    check_listener_uid_change('listeners')


def listener_closes():
    check_closing_foreign_listener(None, workload.pw_name)


def listener_closes_without_workload():
    check_closing_foreign_listener(ValueError, MISSING_WORKLOAD)


def requested_port_listener_opens():
    check_opening_listener('tcp_listeners_on')


def requested_port_listener_changes():
    check_listener_uid_change('tcp_listeners_on')


def requested_port_listener_closes():
    with bound_workload_socket(become_workload) as (port, process):
        start_listening(process)
        assert_guard_after_table_change('tcp_listeners_on', port,
                                        lambda: close_workload_socket(process),
                                        ValueError, workload.pw_name)


def workload_ports():
    assert_guard(4173, 0, workload=workload.pw_name)
    with workload_listener(become_workload) as port:
        assert_guard(port, 0, workload=workload.pw_name)


def foreign_ports():
    for family in (socket.AF_INET, socket.AF_INET6):
        with root_listener(family) as listener:
            assert_guard(listener.getsockname()[1], 65, workload=workload.pw_name)


def other_ports():
    with workload_listener(become_workload) as port, root_listener(socket.AF_INET) as foreign:
        assert port != foreign.getsockname()[1]
        assert_guard(port, 62, workload=workload.pw_name)


def missing_workload():
    assert MISSING_WORKLOAD not in {row.pw_name for row in pwd.getpwall()}
    assert_guard(4173, 0, workload=MISSING_WORKLOAD)
    with root_listener(socket.AF_INET) as listener:
        port = listener.getsockname()[1]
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
        assert_guard(4173, 62, workload=MISSING_WORKLOAD)


def terminal_supervisor():
    loader, workspace, workload_name, socket_path, *launch = EXTRA
    _, state, controller = launch[:3]
    account = pwd.getpwnam(workload_name)
    ready, finish = (Path(workspace) / name for name in ('listener-ready', 'listener-finish'))
    for fifo in (ready, finish):
        os.mkfifo(fifo, 0o600)
        os.chown(fifo, account.pw_uid, account.pw_gid)
    with TemporaryDirectory() as directory:
        profile = Path(directory) / 'profile'
        profile.write_text("printf 'ready\\n' > listener-ready\n"
                           "IFS= read -r command < listener-finish\nexit 0\n")
        profile.chmod(0o644)
        subprocess.run(['/usr/bin/mount', '--bind', profile, '/etc/profile'], check=True)
        with subprocess.Popen([*PYTHON, loader, *launch],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
            with ready.open('rb') as signal_pipe:
                assert signal_pipe.readline() == b'ready\n'
            try:
                assert_guard(4173, 0, workload=workload_name, controller=controller, state=state)
                assert_guard(4173, 62, workload=workload_name, controller=controller, state=directory)
                alias = Path(socket_path).with_suffix('.extra-link')
                os.link(socket_path, alias)
                try:
                    assert_guard(4173, 62, workload=workload_name, controller=controller, state=state)
                finally:
                    alias.unlink()
            finally:
                finish.write_text('exit\n')
                stdout, stderr = process.communicate(timeout=10)
            assert (process.returncode, stdout, stderr) == (0, b'', b'')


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
