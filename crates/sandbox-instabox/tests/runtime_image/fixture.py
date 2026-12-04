"""Exercise the production image loader on temporary paths and the nobody UID."""

import base64
import os
from pathlib import Path
import pwd
import shlex
import subprocess
import sys
from tempfile import TemporaryDirectory

command, controller, scenario = sys.argv[1:]
loader = shlex.split(command)[2:-1]
workload = pwd.getpwnam('nobody')
STORE_ACK = b'__SANDBOX_IMAGE_PORT_TOKENS_REMOVED__'
AGENT_ACK = b'__SANDBOX_IMAGE_PORT_AGENT_PRIVATE__'
SWAP_ACK = b'__SANDBOX_IMAGE_SWAP_ZEROED__'
SWAPS_HEADER = b'Filename\t\t\tType\t\tSize\t\tUsed\t\tPriority\n'


def expect(entry, *args, status=0, stdout=b'', inject=None):
    command = loader.copy()
    if inject is not None:
        source = command.index('-c') + 1
        command[source] = inject + '\n' + command[source]
    encoded = [base64.b64encode(os.fsencode(argument)) for argument in args]
    result = subprocess.run([*command, entry, *encoded], capture_output=True)
    assert (result.returncode, result.stdout, result.stderr) == (status, stdout, b''), (
        entry, result.returncode, result.stdout, result.stderr)


def port_tokens(base, case):
    state = base / 'state'
    store = state / 'ports'
    if case == 'absent':
        expect('image_port_tokens_entry', state, 'ports', stdout=STORE_ACK)
    state.mkdir(mode=0o700)
    if case in ('records', 'mode'):
        nested = store / 'record-directory'
        nested.mkdir(parents=True)
        (nested / 'record').write_bytes(b'token')
    target = base / 'unrelated'
    if case == 'symlink':
        target.mkdir()
        (target / 'record').write_bytes(b'keep')
        store.symlink_to(target)
    if case == 'mode':
        state.chmod(0o750)
        expect('image_port_tokens_entry', state, 'ports', status=49)
        assert (nested / 'record').read_bytes() == b'token'
        return
    expect('image_port_tokens_entry', state, 'ports', stdout=STORE_ACK)
    assert not os.path.lexists(store)
    if case == 'symlink':
        assert (target / 'record').read_bytes() == b'keep'


def port_agent(base, case):
    if case in ('hidden-owned', 'hidden-private'):
        base = base / 'private'
        base.mkdir(mode=0o700)
    path = base / 'credential'
    if case != 'absent':
        path.write_bytes(b'credential')
        path.chmod({'readable': 0o644, 'owned': 0o000}.get(case, 0o600))
    if case in ('owned', 'hidden-owned'):
        os.chown(path, workload.pw_uid, workload.pw_gid)
    if case in ('readable', 'owned', 'hidden-owned'):
        expect('image_port_agent_entry', controller, workload.pw_name, path, status=49)
    else:
        expect('image_port_agent_entry', controller, workload.pw_name, path, stdout=AGENT_ACK)


def fake_swaps(table, path=None):
    row = b''
    if path is not None:
        name = os.fsencode(path).replace(b'\\', b'\\134').replace(b' ', b'\\040')
        row = name + b'\tfile\t4096\t512\t-2\n'
    table.write_bytes(SWAPS_HEADER + row)


def fake_swapoff(program, path, table, *, status, clear):
    program.write_text(
        '#!/usr/bin/python3 -I\n'
        'import os, sys\n'
        'from pathlib import Path\n'
        f'assert sys.argv[1:] == [{str(path)!r}]\n'
        "assert dict(os.environ) == {'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}\n"
        'assert os.read(0, 1) == b""\n'
        f'assert Path({str(path)!r}).read_bytes() == b"paged bytes"\n'
        'Path(__file__).with_name("called").touch()\n'
        + (f'Path({str(table)!r}).write_bytes({SWAPS_HEADER!r})\n' if clear else '')
        + f'raise SystemExit({status})\n',
        encoding='ascii',
    )
    program.chmod(0o700)


def swap_erase(base, case):
    path = base / 'swapfile'
    table = base / 'swaps'
    program = base / 'unused-swapoff'
    fake_swaps(table)
    page_size = os.sysconf('SC_PAGE_SIZE')
    signature = b'SWAPSPACE2'
    header = b'h' * (page_size - len(signature)) + signature if case == 'header' else b''
    length = 1024 * 1024 + 17 if case == 'header' else page_size + 13
    path.write_bytes(header + b'd' * length)
    before = path.stat()
    inject = None
    if case == 'short-write':
        inject = ('import os\npwrite = os.pwrite\n'
                  'os.pwrite = lambda fd, data, offset: pwrite(fd, data[:131], offset)')
    expect('image_swap_entry', path, table, program, stdout=SWAP_ACK, inject=inject)
    after = path.stat()
    assert (before.st_dev, before.st_ino, before.st_size) == (after.st_dev, after.st_ino, after.st_size)
    assert path.read_bytes() == bytes(before.st_size), 'swapfile still contains nonzero bytes'


def swap_active(base, case):
    path = base / 'swap path\\stored'
    path.write_bytes(b'paged bytes')
    table = base / 'swaps'
    program = base / 'fixture-swapoff'
    fake_swaps(table, path)
    fake_swapoff(program, path, table, status=int(case == 'failed'), clear=case != 'unconfirmed')
    if case == 'active':
        expect('image_swap_entry', path, table, program, stdout=SWAP_ACK)
        assert path.read_bytes() == bytes(len(b'paged bytes'))
        assert table.read_bytes() == SWAPS_HEADER
    else:
        expect('image_swap_entry', path, table, program, status=49)
        assert path.read_bytes() == b'paged bytes'
    assert (base / 'called').is_file(), 'active swapfile was not passed to swapoff'


def swap_links(base, case):
    path = base / 'swapfile'
    target = base / 'outside-swapfile'
    target.write_bytes(b'paged bytes')
    if case == 'symlink':
        path.symlink_to(target)
    else:
        os.link(target, path)
    table = base / 'swaps'
    program = base / 'fixture-swapoff'
    fake_swaps(table, path)
    fake_swapoff(program, path, table, status=0, clear=True)
    expect('image_swap_entry', path, table, program, status=49)
    assert target.read_bytes() == b'paged bytes'
    assert not (base / 'called').exists(), 'swapoff ran on a linked file'


def swap_missing(base, active):
    path = base / 'swapfile'
    table = base / 'swaps'
    program = base / 'unused-swapoff'
    fake_swaps(table, path if active else None)
    if active:
        expect('image_swap_entry', path, table, program, status=49)
    else:
        expect('image_swap_entry', path, table, program, stdout=SWAP_ACK)
    assert not os.path.lexists(path)


with TemporaryDirectory() as directory:
    base = Path(directory)
    base.chmod(0o755)
    kind, case = scenario.split('-', 1)
    if kind == 'store':
        port_tokens(base, case)
    elif kind == 'agent':
        port_agent(base, case)
    elif kind == 'swapoff':
        swap_active(base, case)
    elif case in ('header', 'short-write'):
        swap_erase(base, case)
    elif case == 'active':
        swap_active(base, case)
    elif case in ('symlink', 'hard-link'):
        swap_links(base, case)
    else:
        assert case in ('missing', 'missing-active')
        swap_missing(base, case == 'missing-active')
