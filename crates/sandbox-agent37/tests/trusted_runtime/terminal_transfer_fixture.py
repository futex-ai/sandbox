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

CASE, INPUT, ACCOUNTS, BOOTSTRAP, LOADER, LOGIN, TOOLS, ACTION, SOURCES = sys.argv[1:]
PYTHON = ['/usr/bin/python3', '-I', '-S', '-c']
CONTROLLER = pwd.getpwnam('nobody')
REFUSED = (1, b'', b'')
EMPTY_SUCCESS = (0, b'', b'')
INPUT_LIMIT = 4 * 1024 * 1024
KEY_FILE = 'terminal-input.key'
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


def key_step(path):
    return run(INPUT, 'key', path, account=CONTROLLER)


def new_key(path):
    code, encoded, stderr = key_step(path)
    assert (code, stderr) == (0, b'')
    key = base64.b64decode(encoded, validate=True)
    assert len(key) == 32
    return key


def append(path, key, offset, total, checksum, data):
    first = offset // 32
    last = (offset + len(data) + 31) // 32
    pad = b''.join(hashlib.sha256(key + b'sandbox-terminal-input' + block.to_bytes(8, 'big')).digest()
                   for block in range(first, last))
    start = offset % 32
    masked = bytes(byte ^ pad[start + position] for position, byte in enumerate(data))
    return run(INPUT, path, offset, total, checksum, base64.b64encode(masked).decode(),
               account=CONTROLLER)


def stage_directory(path):
    path.mkdir(mode=0o700)
    os.chown(path, CONTROLLER.pw_uid, CONTROLLER.pw_gid)
    return path


def staged_file(path, data, account=CONTROLLER):
    path.write_bytes(data)
    path.chmod(0o600)
    os.chown(path, account.pw_uid, account.pw_gid)
    return path


def check_publication(path, expected, key):
    final = path / 'terminal-input'
    assert final.read_bytes() == expected
    info = final.stat()
    assert stat.S_ISREG(info.st_mode)
    assert info.st_uid == CONTROLLER.pw_uid
    assert stat.S_IMODE(info.st_mode) == 0o600
    assert info.st_nlink == 1
    assert not (path / 'terminal-input.partial').exists()
    assert (path / KEY_FILE).read_bytes() == key


def input_key_creation(root, workload):
    path = stage_directory(root / 'staging')
    key = new_key(path)
    entry = path / KEY_FILE
    info = entry.stat()
    assert stat.S_ISREG(info.st_mode)
    assert info.st_uid == CONTROLLER.pw_uid
    assert stat.S_IMODE(info.st_mode) == 0o600
    assert info.st_size == 32 and info.st_nlink == 1
    assert entry.read_bytes() == key
    assert key_step(path) == REFUSED
    assert entry.stat().st_ino == info.st_ino and entry.read_bytes() == key
    code, _, _ = run('import sys; open(sys.argv[1], "rb")', entry, account=workload)
    assert code == 1


def input_key_required(root, _workload):
    path = stage_directory(root / 'staging')
    key = b'k' * 32
    checksum = digest(key + b'x')
    assert append(path, key, 0, 1, checksum, b'x') == REFUSED
    alternate = staged_file(path / 'alternate-key', key)
    (path / KEY_FILE).symlink_to(alternate)
    assert append(path, key, 0, 1, checksum, b'x') == REFUSED
    assert not (path / 'terminal-input').exists()
    assert not (path / 'terminal-input.partial').exists()
    assert alternate.read_bytes() == key


def input_staging(root, workload):
    path = stage_directory(root / 'staging')
    key = new_key(path)
    data = b'ab\0\xffcd'
    checksum = digest(key + data)
    assert append(path, key, 3, len(data), checksum, data[3:]) == REFUSED
    assert append(path, key, 0, len(data), checksum, data[:2]) == EMPTY_SUCCESS
    assert not (path / 'terminal-input').exists()
    assert append(path, key, 3, len(data), checksum, data[3:]) == REFUSED
    assert append(path, key, 0, len(data), checksum, data[:2]) == REFUSED
    assert append(path, key, 2, len(data), checksum, b'xxxx') == REFUSED
    assert not (path / 'terminal-input').exists()
    assert (path / KEY_FILE).read_bytes() == key

    (path / 'terminal-input.partial').unlink()
    assert append(path, key, 0, len(data), checksum, data[:2]) == EMPTY_SUCCESS
    assert append(path, key, 2, len(data), checksum, data[2:]) == EMPTY_SUCCESS
    check_publication(path, data, key)
    code, _, _ = run('import sys; open(sys.argv[1], "rb")', path / 'terminal-input',
                     account=workload)
    assert code == 1


def input_limits(root, _workload):
    path = stage_directory(root / 'oversized')
    key = new_key(path)
    assert append(path, key, 0, INPUT_LIMIT + 1, digest(key + b'x'), b'x') == REFUSED
    assert [entry.name for entry in path.iterdir()] == [KEY_FILE]
    large_chunk = b'x' * (64 * 1024 + 1)
    assert append(path, key, 0, len(large_chunk), digest(key + large_chunk), large_chunk) == REFUSED
    assert [entry.name for entry in path.iterdir()] == [KEY_FILE]

    path = stage_directory(root / 'maximum')
    key = new_key(path)
    partial = staged_file(path / 'terminal-input.partial', b'')
    with partial.open('wb') as stream:
        stream.truncate(INPUT_LIMIT - 1)
    data = b'\0' * (INPUT_LIMIT - 1) + b'z'
    assert append(path, key, INPUT_LIMIT - 1, len(data), digest(key + data), b'z') == EMPTY_SUCCESS
    check_publication(path, data, key)

    path = stage_directory(root / 'empty')
    key = new_key(path)
    assert append(path, key, 0, 0, digest(key), b'') == EMPTY_SUCCESS
    check_publication(path, b'', key)


def input_no_replacement(root, _workload):
    path = stage_directory(root / 'staging')
    key = new_key(path)
    published = staged_file(path / 'terminal-input', b'original')
    inode = published.stat().st_ino
    assert append(path, key, 0, 11, digest(key + b'replacement'), b'replacement') == REFUSED
    assert published.read_bytes() == b'original'
    assert published.stat().st_ino == inode
    assert published.stat().st_nlink == 1


def stage_paths(root, _workload):
    parent = root / 'real'
    parent.mkdir(mode=0o755)
    path = stage_directory(parent / 'attempt')
    key = new_key(path)
    checksum = digest(key + b'x')
    staged_file(path / 'chunk-0', b'transcript')
    (root / 'alias').symlink_to(parent, target_is_directory=True)
    for unsafe in [root / 'alias' / 'attempt', root / 'missing']:
        assert append(unsafe, key, 0, 1, checksum, b'x') == REFUSED
    path.chmod(0o755)
    assert append(path, key, 0, 1, checksum, b'x') == REFUSED
    path.chmod(0o700)
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        assert append(path, key, 0, 1, checksum, b'x') == REFUSED
    finally:
        os.close(fd)
    assert sorted(entry.name for entry in path.iterdir()) == ['chunk-0', KEY_FILE]


def runtime_paths(root):
    home = root / 'controller'
    return home, home / '.sandbox-runtime', root / 'state', root / 'workspace'


def terminal_tools(root, workload):
    present = staged_file(root / 'present', b'tool', pwd.getpwnam('root'))
    present.chmod(0o755)
    alias = root / 'tool-alias'
    alias.symlink_to(present)
    assert run(TOOLS, '', present, alias) == EMPTY_SUCCESS

    missing = root / 'missing'
    foreign = staged_file(root / 'foreign', b'tool', workload)
    foreign.chmod(0o755)
    writable = staged_file(root / 'writable', b'tool', pwd.getpwnam('root'))
    no_execute = staged_file(root / 'no-execute', b'tool', pwd.getpwnam('root'))
    for mode in (0o775, 0o757):
        writable.chmod(mode)
        assert run(TOOLS, '', writable) == (91, b'', b'')
    for refused in (missing, foreign, no_execute, root, 'relative-tool'):
        assert run(TOOLS, '', refused) == (91, b'', b'')
    assert run(TOOLS, '', present, missing) == (92, b'', b'')


def terminal_shell_probe(root, workload):
    root_account = pwd.getpwnam('root')
    source = f"""#!/usr/bin/python3 -IS
import os, sys
assert sys.argv[1:] == ['--noprofile', '--norc', '-c', ':']
assert os.getresuid() == ({workload.pw_uid},) * 3
assert os.getresgid() == ({workload.pw_gid},) * 3
assert not os.getgroups() and os.getcwd() == '/'
with open('/proc/self/environ', 'rb') as environment:
    assert environment.read() == b''
with open('/proc/self/status') as status:
    assert 'NoNewPrivs:\\t1\\n' in status.read()
os.write(1, b'unused stdout')
os.write(2, b'unused stderr')
""".encode('ascii')
    shell = staged_file(root / 'shell', source, root_account)
    shell.chmod(0o700)
    assert run(TOOLS, workload.pw_name, shell) == (90, b'', b'')
    shell.chmod(0o755)
    assert run(TOOLS, workload.pw_name, shell) == EMPTY_SUCCESS

    _, _, _, workspace = runtime_paths(root)
    note = workspace / 'shell-probe.pid'
    stall = (f'#!/usr/bin/python3 -IS\nimport os, time\n'
             f'with open({str(note)!r}, "w") as out: out.write(str(os.getpid()))\n'
             'time.sleep(20)\n').encode('ascii')
    shell.write_bytes(stall)
    assert run(TOOLS, workload.pw_name, shell) == (90, b'', b'')
    assert not (Path('/proc') / note.read_text()).exists()


def prepare(root, workload, manifest, *, workspace=None):
    home, staging, state, default_workspace = runtime_paths(root)
    workspace = default_workspace if workspace is None else workspace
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
        path, args, checksum = input_for_action(root, workload, expected, data)
        bundle = path / 'bundle.json'
        old = bundle.stat()
        assert collected(args, 'terminal-input', '4000', checksum) == (0, b'{}\n', b'')
        assert not (path / 'terminal-input').exists()
        assert not (path / KEY_FILE).exists()
        info = bundle.stat()
        assert info.st_ino != old.st_ino and info.st_nlink == 1
        assert (info.st_uid, info.st_gid) == (CONTROLLER.pw_uid, CONTROLLER.pw_gid)
        assert stat.S_IMODE(info.st_mode) == 0o600
        manifest = json.loads(bundle.read_bytes())['manifest']
        assert (manifest['expected_size'], manifest['expected_digest']) == (len(data), digest(data))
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
