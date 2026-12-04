"""Run the production boundary as root with a real workload UID."""

import ipaddress
import os
import pathlib
import pwd
import stat
import struct
import subprocess
import sys
import tempfile

SYSTEMCTL = """#!/usr/bin/python3 -I
import pathlib,sys
base = pathlib.Path(__file__).parent
action, *args = sys.argv[1:]
with (base / 'calls').open('a') as log:
    log.write(' '.join([action, *args]) + '\\n')
if action == 'list-unit-files':
    print('tigervncserver@:1.service disabled')
elif action == 'list-units':
    state = 'active running' if (base / 'running').exists() else 'inactive dead'
    print('tigervncserver@:1.service loaded ' + state)
elif action == 'is-enabled':
    print('enabled' if (base / 'bad-mask').exists() else 'masked')
    sys.exit(1)
else:
    assert action in ('stop', 'mask') and args[0] == '--'
"""


def file(path, mode=0o644, content=''):
    path.write_text(content)
    path.chmod(mode)
    return path


def directory(path, mode=0o755):
    path.mkdir()
    path.chmod(mode)
    return path


def owner_and_mode(path):
    info = path.lstat()
    return (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode))


def exercise(base, source, controller_name, scenario):
    controller = pwd.getpwnam(controller_name)
    workload = pwd.getpwnam('nobody')
    assert controller.pw_uid not in (0, workload.pw_uid)
    base.chmod(0o755)
    home = directory(base / 'home', 0o700)
    os.chown(home, controller.pw_uid, controller.pw_gid)
    tmp = directory(base / 'tmp', 0o1777)
    xdir = directory(tmp / '.X11-unix', 0o1777)
    xlock = tmp / '.X1-lock'
    xfile = xdir / 'X1'
    tcp_header = '  sl  local_address rem_address   st\n'
    tcp = file(base / 'tcp', content=tcp_header)
    tcp6 = file(base / 'tcp6', content=tcp_header)
    unix_header = 'Num RefCount Protocol Flags Type St Inode Path\n'
    unix = file(base / 'unix', content=unix_header)
    systemctl = file(base / 'systemctl', 0o755, SYSTEMCTL)
    lock = file(base / 'bootstrap-lock', 0o600)
    etc = directory(base / 'etc')
    profile = file(etc / 'profile')
    profile_dir = directory(etc / 'profile.d')
    script = file(profile_dir / 'login.sh')
    port_agent = file(base / 'agent', 0o600)
    secrets = directory(base / 'secrets', 0o700)

    code = 0
    if scenario in ('unix-socket', 'abstract-socket'):
        name = ('@' if scenario == 'abstract-socket' else '') + str(xfile)
        unix.write_text(unix_header + 'ffff: 00000002 00000000 00010000 0001 01 42 ' + name + '\n')
        code = 60
    elif scenario.startswith('tcp-'):
        address = ipaddress.ip_address(scenario.removeprefix('tcp-'))
        table = tcp if address.version == 4 else tcp6
        local = ''.join(f'{word:08X}' for (word,) in struct.iter_unpack('=I', address.packed))
        table.write_text(tcp_header + f' 0: {local}:170D {"0" * len(local)}:0000 0A\n')
        code = 0 if scenario == 'tcp-192.0.2.1' else 61
    elif scenario == 'unit':
        file(base / 'running')
        code = 62
    elif scenario == 'foreign-lock':
        file(xlock, 0o444, '        99\n')
        code = 63
    elif scenario == 'foreign-socket':
        xfile.symlink_to(script)
        code = 64
    elif scenario == 'mask':
        file(base / 'bad-mask')
        code = 65
    elif scenario == 'home':
        home.chmod(0o755)
        code = 66
    elif scenario == 'profile':
        script.chmod(0o666)
        code = 67
    elif scenario == 'profile-owner':
        script.chmod(0o444)
        os.chown(script, workload.pw_uid, workload.pw_gid)
        code = 67
    elif scenario == 'profile-parent':
        etc.chmod(0o777)
        code = 67
    elif scenario == 'profile-target':
        external = directory(base / 'external', 0o777)
        intermediary = external / 'intermediary'
        intermediary.symlink_to(script)
        profile.unlink()
        profile.symlink_to(intermediary)
        code = 67
    elif scenario == 'port-agent':
        port_agent.chmod(0o644)
        code = 68
    elif scenario in ('list-secrets', 'enter-secrets'):
        secrets.chmod(0o704 if scenario == 'list-secrets' else 0o701)
        code = 69
    else:
        assert scenario == 'success'

    profiles = [profile, etc / 'bash.bashrc', etc / 'environment']
    profiles.extend(home / name for name in ('.bash_profile', '.bash_login', '.profile', '.bashrc'))
    args = [controller_name, workload.pw_name, home, lock, tmp, tcp, tcp6, unix, systemctl,
            profile_dir, port_agent, secrets, *profiles]
    command = ['/usr/bin/python3', '-I', '-S', '-c', source, *args]
    reply = subprocess.run(command, capture_output=True, check=False)
    assert (reply.returncode, reply.stdout, reply.stderr) == (code, b'', b''), (
        scenario, code, reply.returncode, reply.stdout, reply.stderr
    )
    if code in (60, 61, 62):
        assert not xlock.exists() and not xfile.exists()
        calls = base / 'calls'
        assert not calls.exists() or all(
            line.startswith('list-units ') for line in calls.read_text().splitlines()
        )
    elif scenario == 'foreign-lock':
        assert xlock.read_text() == '        99\n'
    elif scenario == 'foreign-socket':
        assert xfile.readlink() == script
    elif scenario == 'success':
        assert set(tmp.iterdir()) == {xdir, xlock}
        assert list(xdir.iterdir()) == [xfile]
        assert owner_and_mode(xdir) == (0, 0, 0o1777)
        assert owner_and_mode(xlock) == owner_and_mode(xfile) == (0, 0, 0o444)
        assert stat.S_ISREG(xfile.lstat().st_mode) and stat.S_ISREG(xlock.lstat().st_mode)
        assert xlock.read_bytes() == b'         1\n' and xfile.read_bytes() == b''
        inodes = [path.stat().st_ino for path in (xdir, xlock, xfile)]
        reply = subprocess.run(command, capture_output=True, check=False)
        assert (reply.returncode, reply.stdout, reply.stderr) == (0, b'', b''), (
            reply.returncode, reply.stdout, reply.stderr
        )
        assert [path.stat().st_ino for path in (xdir, xlock, xfile)] == inodes
        calls = (base / 'calls').read_text().splitlines()
        assert 'stop -- tigervncserver@:1.service' in calls
        assert 'mask -- tigervncserver@.service tigervncserver@:1.service' in calls


with tempfile.TemporaryDirectory(dir='/var/lib', prefix='runtime-boundary-') as temporary:
    exercise(pathlib.Path(temporary), *sys.argv[1:])
