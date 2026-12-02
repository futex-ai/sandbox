"""Run the controller transfer commands and a pinned PTY under real accounts."""

import base64
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pwd
import select
import shlex
import signal
import stat
import subprocess
import sys
import tempfile
import uuid

CASE, INPUT, DOWNLOAD, ACCOUNTS, BOOTSTRAP, LOADER, LOGIN, SOURCES = sys.argv[1:]
PYTHON = ['/usr/bin/python3', '-I', '-S', '-c']
CONTROLLER = pwd.getpwnam('nobody')
REFUSED = (1, b'', b'')
EMPTY_SUCCESS = (0, b'', b'')
INPUT_LIMIT = 4 * 1024 * 1024
WINDOW = 256 * 1024
TERMINAL_ID = '0194d447-b1d0-7be5-aaf4-000000000010'
OPERATION_ID = '0194d447-b1d0-7be5-aaf4-000000000011'
TAG_PREFIX = 'fixture.terminal-'
SCHEMA = 'sandbox-terminal-identity-v1'


def run(source, *args, account=None):
    identity = {} if account is None else {
        'user': account.pw_uid, 'group': account.pw_gid, 'extra_groups': (),
    }
    result = subprocess.run([*PYTHON, source, *map(str, args)], capture_output=True,
                            timeout=10, env={}, **identity)
    return result.returncode, result.stdout, result.stderr


def digest(data):
    return hashlib.sha256(data).hexdigest()


def append(path, offset, total, checksum, data):
    return run(INPUT, path, offset, total, checksum, base64.b64encode(data).decode(),
               account=CONTROLLER)


def download(path, name, offset, size):
    return run(DOWNLOAD, path, name, offset, size, account=CONTROLLER)


def stage_directory(path):
    path.mkdir(mode=0o700)
    os.chown(path, CONTROLLER.pw_uid, CONTROLLER.pw_gid)
    return path


def staged_file(path, data, account=CONTROLLER):
    path.write_bytes(data)
    path.chmod(0o600)
    os.chown(path, account.pw_uid, account.pw_gid)
    return path


def check_publication(path, expected):
    final = path / 'terminal-input'
    assert final.read_bytes() == expected
    info = final.stat()
    assert stat.S_ISREG(info.st_mode)
    assert info.st_uid == CONTROLLER.pw_uid
    assert stat.S_IMODE(info.st_mode) == 0o600
    assert info.st_nlink == 1
    assert not (path / 'terminal-input.partial').exists()


def input_staging(root, workload):
    path = stage_directory(root / 'staging')
    data = b'ab\0\xffcd'
    checksum = digest(data)
    assert append(path, 3, len(data), checksum, data[3:]) == REFUSED
    assert append(path, 0, len(data), checksum, data[:2]) == EMPTY_SUCCESS
    assert not (path / 'terminal-input').exists()
    assert append(path, 3, len(data), checksum, data[3:]) == REFUSED
    assert append(path, 0, len(data), checksum, data[:2]) == REFUSED
    assert append(path, 2, len(data), checksum, b'xxxx') == REFUSED
    assert not (path / 'terminal-input').exists()

    (path / 'terminal-input.partial').unlink()
    assert append(path, 0, len(data), checksum, data[:2]) == EMPTY_SUCCESS
    assert append(path, 2, len(data), checksum, data[2:]) == EMPTY_SUCCESS
    check_publication(path, data)
    code, _, _ = run('import sys; open(sys.argv[1], "rb")', path / 'terminal-input',
                     account=workload)
    assert code == 1


def input_limits(root, _workload):
    path = stage_directory(root / 'oversized')
    assert append(path, 0, INPUT_LIMIT + 1, digest(b'x'), b'x') == REFUSED
    assert not list(path.iterdir())
    large_chunk = b'x' * (64 * 1024 + 1)
    assert append(path, 0, len(large_chunk), digest(large_chunk), large_chunk) == REFUSED
    assert not list(path.iterdir())

    path = stage_directory(root / 'maximum')
    partial = staged_file(path / 'terminal-input.partial', b'')
    with partial.open('wb') as stream:
        stream.truncate(INPUT_LIMIT - 1)
    data = b'\0' * (INPUT_LIMIT - 1) + b'z'
    assert append(path, INPUT_LIMIT - 1, len(data), digest(data), b'z') == EMPTY_SUCCESS
    check_publication(path, data)

    path = stage_directory(root / 'empty')
    assert append(path, 0, 0, digest(b''), b'') == EMPTY_SUCCESS
    check_publication(path, b'')


def input_no_replacement(root, _workload):
    path = stage_directory(root / 'staging')
    published = staged_file(path / 'terminal-input', b'original')
    inode = published.stat().st_ino
    assert append(path, 0, 11, digest(b'replacement'), b'replacement') == REFUSED
    assert published.read_bytes() == b'original'
    assert published.stat().st_ino == inode
    assert published.stat().st_nlink == 1


def stage_paths(root, _workload):
    parent = root / 'real'
    parent.mkdir(mode=0o755)
    path = stage_directory(parent / 'attempt')
    staged_file(path / 'chunk-0', b'transcript')
    (root / 'alias').symlink_to(parent, target_is_directory=True)
    for unsafe in [root / 'alias' / 'attempt', root / 'missing']:
        assert append(unsafe, 0, 1, digest(b'x'), b'x') == REFUSED
        assert download(unsafe, 'chunk-0', 0, 3) == REFUSED
    path.chmod(0o755)
    assert append(path, 0, 1, digest(b'x'), b'x') == REFUSED
    assert download(path, 'chunk-0', 0, 3) == REFUSED
    path.chmod(0o700)
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        assert append(path, 0, 1, digest(b'x'), b'x') == REFUSED
    finally:
        os.close(fd)
    assert sorted(entry.name for entry in path.iterdir()) == ['chunk-0']


def chunk_download(root, workload):
    path = stage_directory(root / 'staging')
    data = bytes(range(256)) * 1025
    chunk = staged_file(path / 'chunk-3', data)
    assert download(path, 'chunk-3', 3, WINDOW) == (0, base64.b64encode(data[3:3 + WINDOW]), b'')
    assert download(path, 'chunk-3', len(data), 0) == EMPTY_SUCCESS
    for offset, size in [(-1, 1), (0, -1), (0, WINDOW + 1), (len(data) - 1, 2)]:
        assert download(path, 'chunk-3', offset, size) == REFUSED
    for name in ['../chunk-3', 'chunk-03', 'chunk-3/extra', 'chunk--3']:
        assert download(path, name, 0, 1) == REFUSED

    target = staged_file(path / 'symlink-target', b'controller-owned')
    (path / 'chunk-4').symlink_to(target)
    foreign = staged_file(path / 'chunk-5', b'foreign', workload)
    foreign.chmod(0o644)
    os.mkfifo(path / 'chunk-6', 0o600)
    os.chown(path / 'chunk-6', CONTROLLER.pw_uid, CONTROLLER.pw_gid)
    stage_directory(path / 'chunk-7')
    os.link(chunk, path / 'link')
    for name in ['chunk-3', 'chunk-4', 'chunk-5']:
        assert download(path, name, 0, 1) == REFUSED
    for name in ['chunk-6', 'chunk-7']:
        assert download(path, name, 0, 0) == REFUSED


def runtime_paths(root):
    home = root / 'controller'
    return home, home / '.sandbox-runtime', root / 'state', root / 'workspace'


def prepare(root, workload, manifest):
    home, staging, state, workspace = runtime_paths(root)
    attempt = uuid.uuid4().hex
    assert run(BOOTSTRAP, home, staging, state, workspace, CONTROLLER.pw_name,
               workload.pw_name, attempt) == EMPTY_SUCCESS
    bundle = json.dumps({
        'version': 1, 'attempt': attempt, 'workload_user': workload.pw_name,
        'workspace': str(workspace), 'manifest': manifest, 'sources': json.loads(SOURCES),
        'terminal_schema': SCHEMA, 'terminal_process_name': 'sandbox-term',
        'write_temp_prefix': '.sandbox-write-',
    }).encode()
    path = staging / attempt
    staged_file(path / 'bundle.json', bundle)
    return path, [str(staging), str(state), CONTROLLER.pw_name, attempt, digest(bundle)]


def input_delivery(root, workload):
    _, _, state, workspace = runtime_paths(root)
    base = {'terminal_id': TERMINAL_ID, 'operation_id': OPERATION_ID, 'tag_prefix': TAG_PREFIX}
    _, init_args = prepare(root, workload, {'operation': 'terminal_init'})
    assert run(LOADER, *init_args, 'terminal-init') == EMPTY_SUCCESS

    ready = workspace / 'pty-ready'
    os.mkfifo(ready, 0o600)
    os.chown(ready, workload.pw_uid, workload.pw_gid)
    data = b'\x00\xff\r\n' * 25_000
    reader = """
import hashlib,os,sys,tty
tty.setraw(0)
with open(sys.argv[2], 'wb') as ready:
    ready.write(b'1')
remaining = int(sys.argv[1])
digest = hashlib.sha256()
while remaining:
    chunk = os.read(0, min(remaining, 65536))
    if not chunk:
        raise EOFError()
    remaining -= len(chunk)
    digest.update(chunk)
os.write(1, digest.hexdigest().encode() + b'\\n')
"""
    profile = root / 'profile'
    profile.write_text('exec ' + shlex.join([*PYTHON, reader, str(len(data)), str(ready)]))
    profile.chmod(0o644)
    launch_path, launch_args = prepare(root, workload, {
        **base, 'operation': 'terminal_supervise', 'log_limit': 8192,
    })

    ready_fd = os.open(ready, os.O_RDONLY | os.O_NONBLOCK)
    supervisor = subprocess.Popen([
        *PYTHON, LOGIN, str(profile), LOADER, *launch_args, 'terminal-supervise',
        TAG_PREFIX + TERMINAL_ID,
    ], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env={})
    try:
        poll = select.poll()
        poll.register(ready_fd, select.POLLIN)
        assert dict(poll.poll(10_000)).get(ready_fd, 0) & select.POLLIN
        assert os.read(ready_fd, 1) == b'1'
        assert not launch_path.exists()

        record = json.loads((state / 'terminals' / (TERMINAL_ID + '.identity.json')).read_bytes())
        expected = {key: record[key] for key in ('pid', 'start', 'boot_id')}
        path, args = prepare(root, workload, {
            **base, 'operation': 'terminal_input', 'expected': expected,
            'expected_size': len(data), 'expected_digest': digest(data),
        })
        for offset in range(0, len(data), 64 * 1024):
            assert append(path, offset, len(data), digest(data), data[offset:offset + 64 * 1024]) == EMPTY_SUCCESS
        check_publication(path, data)
        assert run(LOADER, *args, 'terminal-input', '10000') == (0, b'{}\n', b'')
        assert not (path / 'terminal-input').exists()
        stdout, stderr = supervisor.communicate(timeout=10)
        assert (supervisor.returncode, stdout, stderr) == EMPTY_SUCCESS
        assert (state / 'terminals' / (TERMINAL_ID + '.log')).read_bytes() == digest(data).encode() + b'\n'
    finally:
        os.close(ready_fd)
        if supervisor.poll() is None:
            supervisor.kill()
            supervisor.wait(timeout=10)


signal.alarm(35)
with tempfile.TemporaryDirectory(prefix='terminal-transfers-') as temporary:
    root = Path(temporary)
    root.chmod(0o755)
    home, staging, state, workspace = runtime_paths(root)
    stage_directory(home)
    code, account, stderr = run(ACCOUNTS, BOOTSTRAP, home, staging, state, workspace,
                                CONTROLLER.pw_name)
    assert code == 0 and not stderr, stderr
    workload = pwd.getpwnam(json.loads(account)['name'])
    assert workload.pw_uid not in (0, CONTROLLER.pw_uid)
    globals()[CASE](root, workload)
print(CASE)
