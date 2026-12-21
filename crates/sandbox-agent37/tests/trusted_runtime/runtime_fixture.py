import base64
from contextlib import contextmanager
import ctypes
import fcntl
import grp
import hashlib
import json
import os
from pathlib import Path
import pwd
import shlex
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import time

CASE, HOST_USER, ACCOUNTS, CONTROLLER, PREFLIGHT, LISTENERS, WATCHDOG, CHECKS, CHUNK, SPOOL, \
    SUPERVISOR, READER, WORKLOAD_EXEC, PINNED_BOOTSTRAP, PINNED_LOADER, PINNED_ABANDON, \
    PINNED_COMMON, PINNED_PROCESS, PINNED_FILES, FILE_ACTION, WRITER, RECONCILER, RESIZE_PROCESS, \
    RESIZE_SUPERVISOR = sys.argv[1:]
PYTHON = ['/usr/bin/python3', '-I', '-S', '-c']
ID = '0123456789abcdef0123456789abcdef'


def library(*sources):
    namespace = {'__name__': 'fixture'}
    for source in sources:
        exec(compile(source, '<helper>', 'exec'), namespace)
    return namespace


def account(name):
    return pwd.getpwnam(name)


def select_workload():
    accounts = pwd.getpwall()
    for candidate in sorted(accounts, key=lambda row: row.pw_uid):
        if candidate.pw_uid == 0 or candidate.pw_name in ('nobody', HOST_USER):
            continue
        if any(row != candidate and (row.pw_uid == candidate.pw_uid or row.pw_gid == candidate.pw_gid)
               for row in accounts):
            continue
        group = grp.getgrgid(candidate.pw_gid)
        if group.gr_name in (candidate.pw_name, 'nogroup') and not group.gr_mem \
                and os.getgrouplist(candidate.pw_name, candidate.pw_gid) == [candidate.pw_gid]:
            return candidate
    raise ValueError('a restricted workload account is required')


def actor(source, *args, user=None, **kwargs):
    become = None if user is None else lambda: library(ACCOUNTS)['become_workload'](user)
    return subprocess.Popen([*PYTHON, source, *map(str, args)], preexec_fn=become,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, **kwargs)


def run(source, *args, user=None, **kwargs):
    with managed_actor(source, *args, user=user, **kwargs) as process:
        stdout, stderr = process.communicate(timeout=10)
        return process.returncode, stdout, stderr


@contextmanager
def managed_actor(source, *args, **kwargs):
    with actor(source, *args, **kwargs) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)


def chunks(root, controller, workload):
    path = root / 'private'
    path.mkdir(mode=0o700)
    os.chown(path, controller.pw_uid, controller.pw_gid)
    data = b'\x00a\xffb\n'
    digest = hashlib.sha256(data).hexdigest()

    def append(offset, part, checksum=digest):
        return run(CHUNK, path, offset, len(data), checksum,
                   base64.b64encode(part).decode(), user=controller)

    assert append(0, data[:2]) == (0, b'', b'')
    assert (path / 'bundle.partial').is_file() and not (path / 'bundle.json').exists()
    assert append(3, data[3:]) == (51, b'', b'')
    assert append(2, b'XXX') == (51, b'', b'')
    assert not (path / 'bundle.json').exists()
    (path / 'bundle.partial').unlink()
    assert append(0, data[:2]) == (0, b'', b'')
    assert append(2, data[2:]) == (0, b'', b'')
    bundle = path / 'bundle.json'
    assert bundle.read_bytes() == data
    assert bundle.stat().st_uid == controller.pw_uid
    assert stat.S_IMODE(bundle.stat().st_mode) == 0o600
    assert run("import sys; open(sys.argv[1], 'rb').read()", bundle, user=workload)[0] == 1


def listeners(root, controller, workload):
    guard = library(ACCOUNTS, LISTENERS)['guard_listeners']
    state = root / 'state'
    state.mkdir(mode=0o700)

    def result():
        try:
            guard(workload, str(state))
        except SystemExit as error:
            return error.code
        return 0

    assert result() == 0
    for family, kind, address in (
        (socket.AF_INET, socket.SOCK_STREAM, ('0.0.0.0', 0)),
        (socket.AF_INET, socket.SOCK_DGRAM, ('0.0.0.0', 0)),
        (socket.AF_INET6, socket.SOCK_STREAM, ('::', 0)),
        (socket.AF_UNIX, socket.SOCK_STREAM, '\0runtime-fixture'),
        (socket.AF_UNIX, socket.SOCK_STREAM, '\0agent37-init'),
        (socket.AF_UNIX, socket.SOCK_DGRAM, '\0runtime-datagram'),
        (socket.AF_UNIX, socket.SOCK_STREAM, str(root / 'visible socket')),
        (socket.AF_INET, socket.SOCK_STREAM, ('0.0.0.0', 22022)),
    ):
        with socket.socket(family, kind) as server:
            server.bind(address)
            if kind == socket.SOCK_STREAM:
                server.listen()
            if family == socket.AF_UNIX and not address.startswith('\0'):
                os.chmod(address, 0o777)
            assert result() == 62, (family, kind, address)

    hidden = root / 'hidden'
    hidden.mkdir(mode=0o700)
    visible = root / 'visible'
    visible.mkdir(mode=0o755)
    symlink = hidden / 'directory'
    symlink.symlink_to(visible, target_is_directory=True)
    mounted = hidden / 'mounted'
    mounted.mkdir()
    libc = ctypes.CDLL(None, use_errno=True)
    assert libc.mount(os.fsencode(visible), os.fsencode(mounted), None, 4096, None) == 0, ctypes.get_errno()
    directory = os.open(visible, os.O_RDONLY | os.O_DIRECTORY)
    try:
        for address, move_to in (
            (symlink / 'symlinked', None),
            (hidden / '..' / 'dot-dot', None),
            (Path(f'/proc/self/fd/{directory}/descriptor'), None),
            (hidden / 'renamed', visible / 'renamed'),
            (mounted / 'bind-mounted', None),
            (hidden / 'private', None),
        ):
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as server:
                server.bind(os.fspath(address))
                server.listen()
                os.chmod(address, 0o777)
                if move_to is not None:
                    address.rename(move_to)
                assert result() == 62, address
    finally:
        os.close(directory)
        assert libc.umount2(os.fsencode(mounted), 2) == 0

    serving = """
import socket,sys
listener = socket.socket()
listener.bind(('0.0.0.0', 0))
listener.listen()
print('ready', flush=True)
sys.stdin.read()
"""
    with actor(serving, user=workload, stdin=subprocess.PIPE) as process:
        assert process.stdout.readline() == b'ready\n'
        assert result() == 0
        process.communicate(timeout=10)
        assert process.returncode == 0


def platform_listeners(root, _controller, _workload):
    helpers = library(ACCOUNTS, LISTENERS)
    root_ids = (0, 0, 0, 0)

    def task(name, executable):
        path = root / name
        path.mkdir()
        (path / 'exe').symlink_to(executable)
        return str(path)

    init = task('init', '/.agent37/bin/agent37-init')
    sshd = task('sshd', '/.agent37/bin/sshd')
    other = task('other', '/usr/bin/python3')
    is_init, is_ssh = helpers['is_platform_init'], helpers['is_ssh']
    assert is_init({(0, root_ids, init)}, 'unix', b'@agent37-init')
    assert not is_init({(0, root_ids, init)}, 'unix', b'@agent37-init-other')
    assert not is_init({(0, root_ids, init)}, 'tcp', b'@agent37-init')
    assert not is_init({(0, root_ids, init), (0, root_ids, other)}, 'unix', b'@agent37-init')
    assert not is_init({(0, (1000,) * 4, init)}, 'unix', b'@agent37-init')
    assert not is_init({(1000, root_ids, init)}, 'unix', b'@agent37-init')
    assert is_ssh({(0, root_ids, sshd)}, 'tcp', 22022, 0)
    assert not is_ssh({(0, root_ids, sshd)}, 'tcp', 22, 0)
    assert not is_ssh({(0, root_ids, other)}, 'tcp', 22022, 0)


def vm_first_process(root, _controller, _workload):
    helpers = library(PREFLIGHT)
    first_process = helpers['first_process']
    helpers['proc_uids'] = lambda pid: (0, 0, 0, 0)

    def process(table, pid, executable, parent, start):
        path = table / str(pid)
        path.mkdir()
        (path / 'exe').symlink_to(executable)
        fields = ['S', str(parent)] + ['0'] * 17 + [str(start)]
        (path / 'stat').write_bytes(f'{pid} (x) y) '.encode() + ' '.join(fields).encode())

    gvisor = root / 'gvisor'
    gvisor.mkdir()
    process(gvisor, 1, '/usr/bin/sleep', 0, 1)
    assert first_process(str(gvisor)) == 1
    vm = root / 'vm'
    vm.mkdir()
    process(vm, 1, '/.agent37/bin/agent37-vm-guest', 0, 1)
    process(vm, 104, '/.agent37/bin/sshd', 1, 5)
    process(vm, 108, '/usr/bin/sleep', 1, 9)
    process(vm, 222, '/usr/bin/timeout', 1, 400)
    process(vm, 300, '/usr/bin/sleep', 108, 7)
    (vm / 'self').mkdir()
    assert first_process(str(vm)) == 108
    helpers['proc_uids'] = lambda pid: (1000,) * 4
    assert first_process(str(vm)) == 1
    helpers['proc_uids'] = lambda pid: (0, 0, 0, 0)
    empty = root / 'empty'
    empty.mkdir()
    process(empty, 1, '/.agent37/bin/agent37-vm-guest', 0, 1)
    process(empty, 104, '/.agent37/bin/sshd', 1, 5)
    try:
        first_process(str(empty))
    except ValueError:
        pass
    else:
        raise AssertionError('a vm without an entrypoint must fail')


def unix_listener_table(_root, _controller, _workload):
    helpers = library(ACCOUNTS, LISTENERS)
    read_proc = helpers['read_proc']
    header = b'Num RefCount Protocol Flags Type St Inode Path\n'
    row = b'0000000000000000: 00000002 00000000 00010000 0001 01 12345 '

    def observed(content):
        helpers['read_proc'] = lambda path, limit: (
            header + content if path == '/proc/net/unix' else read_proc(path, limit))
        try:
            return helpers['listeners']()
        except ValueError:
            return None

    assert observed(row + b'/private/listener\n') == {
        12345: ('unix', b'/private/listener', None),
    }
    assert observed(row + b'/private/listener\n' + row + b'/duplicate\n') is None, (
        'an ambiguous Unix listener row must fail the self-check')


def watchdog(root, controller, workload):
    helpers = library(ACCOUNTS, WATCHDOG)
    with managed_actor("import signal; signal.pause()", user=controller) as supervisor, \
            managed_actor("import os,signal; os.setsid(); signal.pause()", user=workload) as first:
        (root / 'bootstrap-lock').touch(mode=0o600)
        deadline = int(time.time()) + 3
        helpers['ensure_watchdog'](str(root), workload.pw_uid, deadline)
        helpers['ensure_watchdog'](str(root), workload.pw_uid, deadline)
        assert first.wait(timeout=10) == -signal.SIGKILL
        with managed_actor("import os,signal; os.setsid(); signal.pause()", user=workload) as late:
            assert late.wait(timeout=10) == -signal.SIGKILL
        assert supervisor.poll() is None
        supervisor.terminate()
        supervisor.wait(timeout=10)


def poll(root, _controller, _workload):
    state = root / 'private'
    state.mkdir(mode=0o700)
    attempt = state / ID
    attempt.mkdir(mode=0o700)
    data = b'event\n' * 24 + bytes(range(33, 126)) * 7_800
    loader = shlex.join([*PYTHON, "import sys; sys.stdout.buffer.write(b'event\\n'*24+bytes(range(33,126))*7800)"])
    with managed_actor(SPOOL + SUPERVISOR, state, ID, 10_000, '', loader, '/bin/false', '/bin/false') as writer:
        received = bytearray()
        for index in range(45):
            code, stdout, stderr = run(SPOOL + READER, state, ID, len(received))
            assert (code, stderr) == (0, b'')
            answer = json.loads(stdout)
            assert answer['offset'] == len(received)
            chunk = base64.b64decode(answer['data'], validate=True)
            assert len(chunk) <= 65_536
            assert chunk.count(b'\n') <= 16
            received.extend(chunk)
            if answer['status'] != 'running':
                assert answer['status'] == 'ended'
                break
        assert received == data
        assert 0 < (attempt / 'events').stat().st_size <= 512 * 1024 + 17
        assert run(SPOOL + READER, state, ID, len(data) + 1) == (49, b'', b'')
        (attempt / 'events').unlink()
        attempt.rmdir()
        assert writer.wait(timeout=10) == 0


def bootstrap(root, controller, workload):
    source = ACCOUNTS + CONTROLLER
    assert run(source, controller.pw_name, 'disabled')[0] == 60
    status, stdout, stderr = run(source, controller.pw_name, 'disabled', user=controller)
    assert (status, stderr) == (0, b'')
    assert json.loads(stdout) == {'home': controller.pw_dir}
    assert run(source, controller.pw_name, 'wrong', user=controller)[0] == 63
    host = account(HOST_USER)
    workspace = root / 'workspace mount'
    workspace.mkdir()
    state = root / 'state'
    state.mkdir(mode=0o700)
    args = [controller.pw_name, controller.pw_dir, workload.pw_name, state, workspace, 'disabled']
    assert run(PREFLIGHT, *args)[0] == 63
    assert run(PREFLIGHT, host.pw_name, host.pw_dir, *args[2:])[0] == 61

    def final_checks(deadline=''):
        return run(CHECKS, controller.pw_name, workload.pw_name, state, workspace, deadline)

    assert final_checks()[0] == 63
    os.chown(workspace, controller.pw_uid, controller.pw_gid)
    libc = ctypes.CDLL(None, use_errno=True)
    path = os.fsencode(workspace)
    assert libc.mount(path, path, None, 4096, None) == 0, ctypes.get_errno()
    try:
        result = run(PREFLIGHT, *args)
        assert result == (0, b'', b''), ('mounted workspace preflight', result)
        assert workspace.stat().st_uid == 0, 'preflight left the controller owning the workspace'
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
            listener.bind(('127.0.0.1', 0))
            listener.listen()
            result = final_checks()
            assert result == (62, b'', b''), ('root TCP listener', result)

        result = final_checks()
        assert result == (0, b'', b''), ('final checks after listener closed', result)
        assert (workspace.stat().st_uid, workspace.stat().st_gid) == (workload.pw_uid, workload.pw_gid)

        state.chmod(0o711)
        try:
            result = final_checks()
            assert result == (63, b'', b''), ('workload can traverse trusted state', result)
        finally:
            state.chmod(0o700)

        (state / 'bootstrap-lock').touch(mode=0o600)
        deadline = int(time.time()) + 60
        assert final_checks(deadline) == (0, b'', b'')
        lock = state / 'watchdog-lock'
        assert lock.is_file(), 'final checks did not start the one-shot watchdog'
        with lock.open('rb') as record:
            assert record.read() == f'{workload.pw_uid}:{deadline * 1_000_000_000}\n'.encode()
            try:
                fcntl.flock(record, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                pass
            else:
                raise AssertionError('the one-shot watchdog does not hold its lock')
    finally:
        assert libc.umount2(path, 2) == 0


def cwd(root, controller, workload):
    hidden = root / 'hidden'
    hidden.mkdir(mode=0o700)
    os.chown(hidden, controller.pw_uid, controller.pw_gid)
    nested = hidden / 'public-child'
    nested.mkdir(mode=0o755)
    assert run(WORKLOAD_EXEC, nested, '/bin/pwd', user=workload) == (126, b'', b'')
    assert run(WORKLOAD_EXEC, root, '/bin/pwd', user=workload) == (0, os.fsencode(root) + b'\n', b'')


def pipeline(root, controller, workload):
    home, state, workspace = [root / part for part in ('home', 'state', 'workspace')]
    home.mkdir(mode=0o700)
    os.chown(home, controller.pw_uid, controller.pw_gid)
    stage = home / '.private'
    assert run(PINNED_BOOTSTRAP, home, stage, state, workspace, controller.pw_name, workload.pw_name, ID) == (0, b'', b'')
    sources = {
        key: base64.b64encode(src.encode()).decode()
        for key, src in [('common', PINNED_COMMON), ('process', PINNED_PROCESS), ('files', PINNED_FILES)]
    }
    args = ['-I', '-S', '-c', WORKLOAD_EXEC, str(workspace), '/usr/bin/python3', '-I', '-S', '-c',
            "import os; os.write(1, bytes([255,0])+os.getcwd().encode()); os.write(2, os.environb[b'EXPLICIT'])"]
    bundle = json.dumps({
        'version': 1, 'attempt': ID, 'workspace': str(workspace), 'sources': sources,
        'workload_user': workload.pw_name, 'manifest': {
            'operation': 'process', 'command': '/usr/bin/python3', 'args': args,
            'cwd': '/', 'envs': {'EXPLICIT': 'private'}, 'timeout_ms': 10_000,
        },
    }).encode()
    digest = hashlib.sha256(bundle).hexdigest()
    assert run(CHUNK, stage / ID, 0, len(bundle), digest,
               base64.b64encode(bundle).decode(), user=controller) == (0, b'', b'')
    loader_args = [PINNED_LOADER, str(stage), str(state), controller.pw_name, ID, digest]

    def shell(source, arguments):
        return shlex.join(['/usr/bin/sudo', '-n', '/usr/bin/env', '-i', *PYTHON, source, *arguments])

    abandon = shell(PINNED_ABANDON, [str(stage), str(state), ID])
    with managed_actor(SPOOL + SUPERVISOR, state, ID, 10_000, '', shell(loader_args[0], [*loader_args[1:], 'supervise']),
               shell(loader_args[0], [*loader_args[1:], 'terminate']), abandon) as writer:
        events = []
        pending = b''
        offset = 0
        for index in range(15):
            code, stdout, stderr = run(SPOOL + READER, state, ID, offset)
            assert (code, stderr) == (0, b'')
            reply = json.loads(stdout)
            data = base64.b64decode(reply['data'], validate=True)
            offset += len(data)
            pending += data
            while b'\n' in pending:
                line, pending = pending.split(b'\n', 1)
                event = json.loads(line)
                events.append(event)
                if event['kind'] in ('hello', 'success'):
                    action = 'release' if event['kind'] == 'hello' else 'ack'
                    assert run(*loader_args, action) == (0, b'', b'')
            if reply['status'] != 'running':
                assert reply['status'] == 'ended'
                break
        assert not pending
        assert [entry['kind'] for entry in events[:2]] == ['hello', 'started']
        assert events[1]['pid'] > 0
        assert [entry['kind'] for entry in events[-2:]] == ['exited', 'success']
        for channel, expected in [('stdout', bytes([255,0])+os.fsencode(workspace)), ('stderr', b'private')]:
            assert b''.join(base64.b64decode(event['data']) for event in events if event['kind'] == channel) == expected
        assert run(PINNED_ABANDON, stage, state, ID) == (0, b'', b'')
        assert writer.wait(timeout=10) == 0


# `unshare --fork` from util-linux 2.37 starts this fixture with SIGINT and SIGTERM
# ignored, and every actor inherits that, so restore the usual start state.
signal.signal(signal.SIGINT, signal.default_int_handler)
signal.signal(signal.SIGTERM, signal.SIG_DFL)
signal.alarm(35)
with tempfile.TemporaryDirectory(prefix='trusted-runtime-') as temporary:
    root = Path(temporary)
    root.chmod(0o755)
    globals()[CASE](root, account('nobody'), select_workload())
print(CASE)
