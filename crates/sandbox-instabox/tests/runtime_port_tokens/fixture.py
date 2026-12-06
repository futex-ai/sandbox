"""Run the embedded helper with a fixed guest clock and real file permissions."""

import base64
import contextlib
import json
import os
import pathlib
import pwd
import shlex
import socket
import stat
import subprocess
import sys
import tempfile

OWN = '0123456789abcdef0123456789abcdef'
OTHER = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
PUBLICATION = 'pv-fixture'
TOKEN = 'ibp_fixture=v1'
STORED = {'publication': PUBLICATION, 'token': TOKEN}
BOOT_PATH = '/proc/sys/kernel/random/boot_id'


class Store:
    def __init__(self, base, command, controller):
        self.command = shlex.split(command)
        self.loader = self.command.index('-c') + 1
        self.boot = pathlib.Path(BOOT_PATH).read_text(encoding='ascii').removesuffix('\n')
        self.controller = pwd.getpwnam(controller)
        self.parent = base / 'data'
        self.parent.mkdir(mode=0o755)
        os.chown(self.parent, self.controller.pw_uid, self.controller.pw_gid)
        self.state = self.parent / 'state'
        self.ports = self.state / 'ports'
        self.record = self.ports / '4173.json'

    def invocation(self, action, manifest, *, state=None, now=1000.0, wall=None, setup=''):
        args = [action, self.controller.pw_name, str(self.state) if state is None else state]
        encoded_args = [base64.b64encode(value.encode('utf-8')) for value in args]
        encoded = base64.b64encode(json.dumps(manifest).encode('utf-8'))
        command = self.command.copy()
        clock = f'import time; time.monotonic = lambda: {now!r}\n'
        if wall is not None:
            clock += f'time.time = lambda: {wall!r}\n'
        command[self.loader] = clock + setup + command[self.loader]
        return command + encoded_args, encoded

    def send(self, action, manifest, **options):
        command, encoded = self.invocation(action, manifest, **options)
        return subprocess.run(command, input=encoded, capture_output=True, check=False)

    def call(self, action, owner=OWN, *, now=1000.0, wall=None, **fields):
        reply = self.send(action, {'port': 4173, 'owner': owner, **fields}, now=now, wall=wall)
        return decode_reply(action, reply.returncode, reply.stdout, reply.stderr)

    def reject(self, action='claim', data=None, **options):
        if data is None:
            data = {'port': 4173, 'owner': OWN, 'publication': None}
        reply = self.send(action, data, **options)
        assert (reply.returncode, reply.stdout, reply.stderr) == (49, b'', b''), (
            action, data.keys(), reply.returncode, len(reply.stdout), len(reply.stderr)
        )

    def seed(self, record):
        self.state.mkdir(mode=0o700, exist_ok=True)
        self.ports.mkdir(mode=0o700, exist_ok=True)
        self.record.write_text(record if isinstance(record, str) else json.dumps(record))
        self.record.chmod(0o600)

    def read(self):
        return json.loads(self.record.read_text())

    def lease(self, owner, expires, *, boot=None):
        return {'owner': owner, 'boot': self.boot if boot is None else boot, 'expires': expires}


def decode_reply(action, code, stdout, stderr):
    assert (code, stderr) == (0, b''), (action, code, len(stderr))
    output = json.loads(stdout)
    assert stdout == json.dumps(output, separators=(',', ':')).encode('utf-8')
    return output


def lifecycle(store):
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': None}
    assert store.call('release') == {'state': 'released'}
    assert not store.record.exists()
    assert store.call('claim', publication=PUBLICATION) == {'state': 'acquired', 'publication': None}
    store.seed({'lease': store.lease(OWN, 999)})
    assert store.call('store', publication=PUBLICATION, token=TOKEN) == {'state': 'stored'}
    assert store.read() == STORED
    assert store.call('claim', publication='pv-new') == {'state': 'acquired', 'publication': PUBLICATION}
    assert store.call('release') == {'state': 'released'}
    assert store.read() == STORED


def active(store):
    store.seed({**STORED, 'lease': store.lease(OTHER, 1031)})
    before = store.record.read_bytes()
    assert store.call('claim', wall=1000.0, publication=None) == {'state': 'leased'}
    assert store.call('claim', wall=1_000_000_000.0, publication=None) == {'state': 'leased'}
    assert store.call('store', publication='pv-new', token='ibp_new') == {'state': 'lost'}
    assert store.call('release') == {'state': 'released'}
    assert store.record.read_bytes() == before

    store.seed(STORED)
    assert store.call('claim', OTHER, publication=None) == {
        'state': 'acquired', 'publication': PUBLICATION,
    }
    assert store.call('claim', now=1031.0, publication=None) == {
        'state': 'acquired', 'publication': PUBLICATION,
    }
    winner = {'publication': 'pv-winner', 'token': 'ibp_winner'}
    assert store.call('store', now=1031.0, **winner) == {'state': 'stored'}
    assert store.read() == winner
    before = store.record.read_bytes()
    late = store.call('store', OTHER, now=1031.0, publication='pv-late', token='ibp_late')
    assert late == {'state': 'lost'}, late
    assert store.record.read_bytes() == before


def reclaim(store, expiration):
    store.seed({**STORED, 'lease': store.lease(OTHER, expiration)})
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': PUBLICATION}
    assert store.read() == {**STORED, 'lease': store.lease(OWN, 1030)}
    store.seed({**STORED, 'lease': store.lease(OWN, 1010)})
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': PUBLICATION}
    assert store.read() == {**STORED, 'lease': store.lease(OWN, 1030)}


def other_boot(store):
    prior_boot = '11111111-1111-1111-1111-111111111111'
    assert store.boot != prior_boot
    for action, fields, expected in [
        ('claim', {'publication': None}, {'state': 'leased'}),
        ('store', {'publication': 'pv-new', 'token': 'ibp_new'}, {'state': 'lost'}),
        ('release', {}, {'state': 'released'}),
    ]:
        store.seed({**STORED, 'lease': store.lease(OTHER, 500, boot=prior_boot)})
        assert store.call(action, **fields) == expected, action
        anchored = {**STORED, 'lease': store.lease(OTHER, 1030)}
        assert store.read() == anchored, action
        assert store.call('claim', now=1029.0, publication=None) == {'state': 'leased'}
        assert store.read() == anchored, action
        assert store.call('claim', now=1030.0, publication=None) == {
            'state': 'acquired', 'publication': PUBLICATION,
        }
        assert store.read() == {**STORED, 'lease': store.lease(OWN, 1060)}, action

    store.seed({**STORED, 'lease': store.lease(OWN, 500, boot=prior_boot)})
    assert store.call('store', publication='pv-new', token='ibp_new') == {'state': 'stored'}
    assert store.read() == {'publication': 'pv-new', 'token': 'ibp_new'}


def invalid_boot(store):
    store.seed(STORED)
    setup = f'''
import builtins
import io
real_open = builtins.open

def open_with_invalid_boot(path, *args, **kwargs):
    if path == {BOOT_PATH!r}:
        return io.StringIO('AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA\\n')
    return real_open(path, *args, **kwargs)

builtins.open = open_with_invalid_boot
'''
    data = {'port': 4173, 'owner': OWN, 'publication': PUBLICATION}
    store.reject(data=data, setup=setup)
    assert store.read() == STORED


def current(store):
    foreign = {**STORED, 'lease': store.lease(OTHER, 1030)}
    store.seed(foreign)
    assert store.call('claim', publication=PUBLICATION) == {'state': 'leased'}
    assert store.read() == foreign
    store.seed({**STORED, 'lease': store.lease(OWN, 999)})
    assert store.call('claim', publication=PUBLICATION) == {'state': 'current', 'token': TOKEN}
    assert store.read() == STORED


def layout(store):
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': None}
    target = store.parent / 'outside'
    target.write_text('preserved')
    (store.ports / '4173.json.tmp').symlink_to(target)
    assert store.call('store', publication=PUBLICATION, token=TOKEN) == {'state': 'stored'}
    for path, mode in [(store.state, 0o700), (store.ports, 0o700),
                       (store.ports / 'lock', 0o600), (store.record, 0o600)]:
        info = path.lstat()
        assert (info.st_uid, stat.S_IMODE(info.st_mode)) == (0, mode), path
    assert set(path.name for path in store.ports.iterdir()) == {'4173.json', 'lock'}
    assert target.read_text() == 'preserved'


def unsafe_path(store, scenario):
    alternate = store.parent / 'alternate'
    alternate.mkdir(mode=0o700)
    if scenario == 'symlink-state':
        store.state.symlink_to(alternate)
    else:
        store.state.mkdir(mode=0o700)
        if scenario == 'symlink-ports':
            store.ports.symlink_to(alternate)
        elif scenario == 'loose-state':
            store.state.chmod(0o750)
        elif scenario == 'loose-ports':
            store.ports.mkdir(mode=0o750)
        elif scenario == 'writable-parent':
            store.parent.chmod(0o775)
        elif scenario == 'foreign-parent':
            foreign = pwd.getpwnam('nobody')
            os.chown(store.parent, foreign.pw_uid, foreign.pw_gid)
    if scenario == 'noncanonical':
        for path in [f'{store.parent}//state', f'{store.parent}/./state',
                     f'{alternate}/../state', f'ignored{store.state}']:
            store.reject(state=path)
    else:
        store.reject()
    assert list(alternate.iterdir()) == []


def unsafe_file(store, scenario):
    store.seed(STORED)
    kind, name = scenario.split('-', 1)
    path = store.record if name == 'record' else store.ports / 'lock'
    path.touch(mode=0o600, exist_ok=True)
    if kind == 'foreign':
        os.chown(path, store.controller.pw_uid, store.controller.pw_gid)
    elif kind == 'loose':
        path.chmod(0o640)
    else:
        path.unlink()
        if kind == 'symlink':
            target = store.parent / 'outside'
            target.write_text('preserved')
            target.chmod(0o600)
            path.symlink_to(target)
        elif kind == 'fifo':
            os.mkfifo(path, 0o600)
    store.reject()


def malformed(store):
    for record in [
        ' ' * 4097, json.dumps(STORED).ljust(4097), '{broken', {'publication': PUBLICATION},
        {**STORED, 'lease': {'owner': OTHER}},
        {**STORED, 'lease': {'owner': OTHER, 'expires': 1030}},
        {**STORED, 'lease': store.lease(OTHER, 1030, boot='INVALID')},
        {**STORED, 'lease': store.lease(OTHER, float('inf'))},
        {**STORED, 'token': 'ibpv_agent'},
    ]:
        store.seed(record)
        assert store.call('claim', publication=PUBLICATION) == {'state': 'acquired', 'publication': None}
        assert store.read() == {'lease': store.lease(OWN, 1030)}

    store.seed(json.dumps(STORED).ljust(4097))
    store.record.chmod(0o640)
    store.reject()


def invalid_manifest(store):
    claim = {'port': 4173, 'owner': OWN, 'publication': None}
    save = {**claim, **STORED}
    store.reject(data={key: value for key, value in claim.items() if key != 'publication'})
    store.reject(data={**claim, 'token': TOKEN})
    store.reject('release', claim)
    for port in [True, 4173.0, 1023, 65536, 5901, 6768]:
        store.reject(data={**claim, 'port': port})
    for owner in ['a' * 31, 'A' * 32, 'g' * 32]:
        store.reject(data={**claim, 'owner': owner})
    for publication in ['', 'x' * 129, 'pv/one', 'pv-é']:
        store.reject(data={**claim, 'publication': publication})
    store.reject('store', {**save, 'publication': None})
    for token in ['ibp_', 'ibpv_agent', 'ibp_' + 'a' * 509, 'ibp_"', 'ibp_;', 'ibp_,',
                  'ibp_\\', 'ibp_ ', 'ibp_é']:
        store.reject('store', {**save, 'token': token})
    assert not store.state.exists()


HOLD_REPLACE = '''
import os
real_replace = os.replace

def held_replace(*args, **kwargs):
    os.write({channel}, b'W')
    if os.read({channel}, 1) != b'R':
        raise ValueError('write barrier closed')
    return real_replace(*args, **kwargs)

os.replace = held_replace
'''

OBSERVE_LOCK = '''
import fcntl
import os
real_flock = fcntl.flock

def observed_flock(fd, operation):
    try:
        real_flock(fd, operation | fcntl.LOCK_NB)
    except BlockingIOError:
        os.write({channel}, b'B')
    else:
        os.write({channel}, b'U')
    return real_flock(fd, operation)

fcntl.flock = observed_flock
'''


@contextlib.contextmanager
def actor(store, action, owner, fields, setup):
    """Run the same isolated loader with an inherited barrier in the root fixture."""
    parent, child = socket.socketpair()
    with parent, child, tempfile.TemporaryFile() as stdin:
        parent.settimeout(30)
        manifest = {'port': 4173, 'owner': owner, **fields}
        command, encoded = store.invocation(action, manifest, setup=setup.format(channel=child.fileno()))
        stdin.write(encoded)
        stdin.seek(0)
        with subprocess.Popen(command[2:], stdin=stdin, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, pass_fds=(child.fileno(),)) as process:
            child.close()
            try:
                yield process, parent
            finally:
                if process.poll() is None:
                    process.kill()


def concurrent(store, competing_action):
    if competing_action == 'claim':
        store.seed(STORED)
    else:
        store.seed({**STORED, 'lease': store.lease(OTHER, 999)})
    fields, expected = {
        'claim': ({'publication': None}, {'state': 'leased'}),
        'store': ({'publication': 'pv-new', 'token': 'ibp_new'}, {'state': 'lost'}),
        'release': ({}, {'state': 'released'}),
    }[competing_action]
    with actor(store, 'claim', OWN, {'publication': None}, HOLD_REPLACE) as (first, write_barrier):
        assert write_barrier.recv(1) == b'W', 'the first claim must reach its record replacement'
        with actor(store, competing_action, OTHER, fields, OBSERVE_LOCK) as (second, lock_probe):
            observed = lock_probe.recv(1)
            assert observed == b'B', (competing_action, 'store lock must block the second actor', observed)
            write_barrier.sendall(b'R')
            first_stdout, first_stderr = first.communicate(timeout=30)
            second_stdout, second_stderr = second.communicate(timeout=30)
    assert decode_reply('claim', first.returncode, first_stdout, first_stderr) == {
        'state': 'acquired', 'publication': PUBLICATION,
    }
    assert decode_reply(competing_action, second.returncode, second_stdout, second_stderr) == expected
    assert store.read() == {**STORED, 'lease': store.lease(OWN, 1030)}


command, controller, scenario = sys.argv[1:]
with tempfile.TemporaryDirectory(dir='/var/lib', prefix='runtime-port-tokens-') as temporary:
    base = pathlib.Path(temporary)
    store = Store(base, command, controller)
    if scenario in ('same-boot-expired', 'same-boot-ahead'):
        reclaim(store, 1000 if scenario == 'same-boot-expired' else 1032)
    elif scenario.startswith('race-'):
        concurrent(store, scenario.removeprefix('race-'))
    elif scenario.endswith(('-record', '-lock')):
        unsafe_file(store, scenario)
    elif scenario in ('symlink-state', 'symlink-ports', 'loose-state', 'loose-ports',
                       'writable-parent', 'foreign-parent', 'noncanonical'):
        unsafe_path(store, scenario)
    else:
        cases = {'lifecycle': lifecycle, 'active': active, 'current': current, 'layout': layout,
                 'malformed': malformed, 'manifest': invalid_manifest, 'other-boot': other_boot,
                 'invalid-boot': invalid_boot}
        cases[scenario](store)
