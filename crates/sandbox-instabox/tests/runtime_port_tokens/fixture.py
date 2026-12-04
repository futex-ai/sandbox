"""Run the embedded helper with a fixed guest clock and real file permissions."""

import base64
import json
import os
import pathlib
import pwd
import shlex
import stat
import subprocess
import sys
import tempfile

OWN = '0123456789abcdef0123456789abcdef'
OTHER = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
PUBLICATION = 'pv-fixture'
TOKEN = 'ibp_fixture=v1'
STORED = {'publication': PUBLICATION, 'token': TOKEN}


class Store:
    def __init__(self, base, command, controller):
        self.command = shlex.split(command)
        index = self.command.index('-c') + 1
        self.command[index] = 'import time; time.time = lambda: 1000.0; ' + self.command[index]
        self.controller = pwd.getpwnam(controller)
        self.parent = base / 'data'
        self.parent.mkdir(mode=0o755)
        os.chown(self.parent, self.controller.pw_uid, self.controller.pw_gid)
        self.state = self.parent / 'state'
        self.ports = self.state / 'ports'
        self.record = self.ports / '4173.json'

    def send(self, action, manifest, *, state=None):
        args = [action, self.controller.pw_name, str(self.state) if state is None else state]
        encoded_args = [base64.b64encode(value.encode('utf-8')) for value in args]
        encoded = base64.b64encode(json.dumps(manifest).encode('utf-8'))
        return subprocess.run(self.command + encoded_args, input=encoded, capture_output=True,
                              check=False)

    def call(self, action, owner=OWN, **fields):
        reply = self.send(action, {'port': 4173, 'owner': owner, **fields})
        assert (reply.returncode, reply.stderr) == (0, b''), (
            action, reply.returncode, len(reply.stderr)
        )
        output = json.loads(reply.stdout)
        assert reply.stdout == json.dumps(output, separators=(',', ':')).encode('utf-8')
        return output

    def reject(self, action='claim', data=None, *, state=None):
        if data is None:
            data = {'port': 4173, 'owner': OWN, 'publication': None}
        reply = self.send(action, data, state=state)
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


def lifecycle(store):
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': None}
    assert store.call('release') == {'state': 'released'}
    assert not store.record.exists()
    assert store.call('claim', publication=PUBLICATION) == {'state': 'acquired', 'publication': None}
    store.seed({'lease': {'owner': OWN, 'expires': 999}})
    assert store.call('store', publication=PUBLICATION, token=TOKEN) == {'state': 'stored'}
    assert store.read() == STORED
    assert store.call('claim', publication='pv-new') == {'state': 'acquired', 'publication': PUBLICATION}
    assert store.call('release') == {'state': 'released'}
    assert store.read() == STORED


def active(store):
    store.seed({**STORED, 'lease': {'owner': OTHER, 'expires': 1031}})
    before = store.record.read_bytes()
    assert store.call('claim', publication=None) == {'state': 'leased'}
    assert store.call('store', publication='pv-new', token='ibp_new') == {'state': 'lost'}
    assert store.call('release') == {'state': 'released'}
    assert store.record.read_bytes() == before


def reclaim(store, expiration):
    store.seed({**STORED, 'lease': {'owner': OTHER, 'expires': expiration}})
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': PUBLICATION}
    assert store.read() == {**STORED, 'lease': {'owner': OWN, 'expires': 1030}}
    store.seed({**STORED, 'lease': {'owner': OWN, 'expires': 1010}})
    assert store.call('claim', publication=None) == {'state': 'acquired', 'publication': PUBLICATION}
    assert store.read() == {**STORED, 'lease': {'owner': OWN, 'expires': 1030}}


def current(store):
    foreign = {**STORED, 'lease': {'owner': OTHER, 'expires': 1030}}
    store.seed(foreign)
    assert store.call('claim', publication=PUBLICATION) == {'state': 'current', 'token': TOKEN}
    assert store.read() == foreign
    store.seed({**STORED, 'lease': {'owner': OWN, 'expires': 999}})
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
    elif kind == 'oversized':
        path.write_text(' ' * 4097)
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
    for record in ['{broken', {'publication': PUBLICATION}, {**STORED, 'lease': {'owner': OTHER}},
                   {**STORED, 'token': 'ibpv_agent'}]:
        store.seed(record)
        assert store.call('claim', publication=PUBLICATION) == {'state': 'acquired', 'publication': None}
        assert store.read() == {'lease': {'owner': OWN, 'expires': 1030}}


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


command, controller, scenario = sys.argv[1:]
with tempfile.TemporaryDirectory(dir='/var/lib', prefix='runtime-port-tokens-') as temporary:
    base = pathlib.Path(temporary)
    store = Store(base, command, controller)
    if scenario in ('expired', 'clock-skew'):
        reclaim(store, 1000 if scenario == 'expired' else 1032)
    elif scenario.endswith(('-record', '-lock')):
        unsafe_file(store, scenario)
    elif scenario in ('symlink-state', 'symlink-ports', 'loose-state', 'loose-ports',
                       'writable-parent', 'foreign-parent', 'noncanonical'):
        unsafe_path(store, scenario)
    else:
        cases = {'lifecycle': lifecycle, 'active': active, 'current': current, 'layout': layout,
                 'malformed': malformed, 'manifest': invalid_manifest}
        cases[scenario](store)
