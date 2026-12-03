"""Launch the isolated image loader with the same encoded arguments as Boat."""

import base64
import os
from pathlib import Path
import pwd
import subprocess
import sys

loader, helpers, case, controller_home, workspace, controller_name, workload_name = sys.argv[1:]
helpers = base64.b64decode(helpers)
loader = f'import base64;exec(base64.b64decode("{loader}"))'
controller = pwd.getpwnam(controller_name)
workload = pwd.getpwnam(workload_name)
home = Path(controller_home)
base = home.parent
python = ['/usr/bin/python3', '-I', '-S', '-c']


def image_helper_command(entry, *arguments, extra='', prefix=()):
    source = base64.b64encode(helpers + b'\n' + extra.encode('utf-8')).decode('ascii')
    args = [base64.b64encode(os.fsencode(argument)).decode('ascii') for argument in arguments]
    return [*prefix, '/usr/bin/env', '-i', *python, loader, source, entry, *args]


def image_helper(entry, *arguments, extra='', prefix=()):
    return subprocess.run(image_helper_command(entry, *arguments, extra=extra, prefix=prefix),
                          capture_output=True, timeout=10)


def expect_output(result, status, stdout=b''):
    assert (result.returncode, result.stdout, result.stderr) == (status, stdout, b''), (
        result.returncode, result.stdout, result.stderr)


def make_file(path, content, account, mode=0o600, group=None):
    path.write_bytes(content)
    os.chown(path, account.pw_uid, account.pw_gid if group is None else group)
    path.chmod(mode)


def make_workload_home():
    directory = Path(workspace) / 'image-home'
    directory.mkdir()
    os.chown(directory, workload.pw_uid, workload.pw_gid)
    return directory


def bind(source, target):
    subprocess.run(['/usr/bin/mount', '--bind', '--', source, target], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10)


def bind_workload_home_for_quiescence():
    workload_home = make_workload_home()
    # Keep the fixture reachable when the private mounts cover /tmp and /var/tmp.
    mounted = Path('/mnt')
    bind(base, mounted)
    workload_home = mounted / workload_home.relative_to(base)
    passwd = Path('/etc/passwd')
    rows = [line.split(':') for line in passwd.read_text().splitlines()]
    entry, = [row for row in rows if row[0] == workload_name]
    entry[5] = str(workload_home)
    fixture_passwd = mounted / 'passwd'
    fixture_passwd.write_text(''.join(':'.join(row) + '\n' for row in rows))
    bind(fixture_passwd, passwd)
    for name, target in (('tmp', '/tmp'), ('var-tmp', '/var/tmp')):
        directory = mounted / name
        directory.mkdir()
        directory.chmod(0o1777)
        bind(directory, target)
    return workload_home
