"""Check the workload's access to the controller's desktop, profiles, and credentials."""

import collections
import errno
import fcntl
import os
import pathlib
import pwd
import re
import stat
import subprocess
import sys

X_RUNNING = 60
VNC_RUNNING = 61
UNIT_RUNNING = 62
X_LOCK_CONFLICT = 63
X_SOCKET_CONFLICT = 64
UNIT_BLOCK_FAILED = 65
HOME_NOT_PRIVATE = 66
PROFILE_WRITABLE = 67
PORT_AGENT_READABLE = 68
SECRETS_ACCESSIBLE = 69
BOUNDARY_FAILED = 70

DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC
VNC_UNIT = re.compile(r'tigervncserver@[^/\s]*\.service', re.ASCII)


def x_running(unix_sockets, socket_path):
    with open(unix_sockets, encoding='ascii', errors='surrogateescape') as sockets:
        next(sockets)
        for row in sockets:
            fields = row.split(maxsplit=7)
            if len(fields) < 7:
                raise ValueError()
            if len(fields) == 8 and fields[7].rstrip('\n') in (socket_path, '@' + socket_path):
                raise SystemExit(X_RUNNING)


def loopback_or_wildcard(address):
    if len(address) == 16:
        if not address.startswith(b'\0' * 10 + b'\xff\xff'):
            return address in (bytes(16), bytes(15) + b'\x01')
        address = address[12:]
    return address[0] == 127 or address == bytes(4)


def vnc_running(tcp_sockets, tcp6_sockets):
    for path, width in ((tcp_sockets, 8), (tcp6_sockets, 32)):
        with open(path, encoding='ascii') as sockets:
            next(sockets)
            for row in sockets:
                fields = row.split()
                address, port = fields[1].split(':')
                if fields[3] == '0A' and port == '170D':
                    if len(address) != width:
                        raise ValueError()
                    packed = b''.join(int(address[index:index + 8], 16).to_bytes(4, sys.byteorder)
                                      for index in range(0, width, 8))
                    if loopback_or_wildcard(packed):
                        raise SystemExit(VNC_RUNNING)


def systemctl(binary, *args, check=True):
    reply = subprocess.run(
        [binary, *args], stdin=subprocess.DEVNULL, capture_output=True, text=True,
        env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C', 'SYSTEMD_COLORS': '0'}, timeout=5,
    )
    if check and reply.returncode:
        raise SystemExit(UNIT_BLOCK_FAILED)
    return reply


def inactive_units(binary):
    active = systemctl(binary, 'list-units', '--all', '--type=service', '--no-legend', '--plain',
                       'tigervncserver@*.service')
    units = set()
    for line in active.stdout.splitlines():
        unit, _, state, *_ = line.split()
        if not VNC_UNIT.fullmatch(unit):
            raise SystemExit(UNIT_BLOCK_FAILED)
        if state not in ('inactive', 'failed'):
            raise SystemExit(UNIT_RUNNING)
        units.add(unit)
    return units


def mask_units(binary):
    template = 'tigervncserver@.service'
    listed = systemctl(binary, 'list-unit-files', '--no-legend', 'tigervncserver@*.service')
    units = {line.split()[0] for line in listed.stdout.splitlines() if line.strip()}
    if any(not VNC_UNIT.fullmatch(unit) for unit in units):
        raise SystemExit(UNIT_BLOCK_FAILED)
    units.update(inactive_units(binary))
    instances = sorted(units - {template})
    if instances:
        systemctl(binary, 'stop', '--', *instances)
    masked = [template, *instances]
    systemctl(binary, 'mask', '--', *masked)
    for unit in masked:
        status = systemctl(binary, 'is-enabled', '--', unit, check=False)
        if status.returncode not in (0, 1) or status.stdout.strip() != 'masked' or status.stderr:
            raise SystemExit(UNIT_BLOCK_FAILED)
    inactive_units(binary)


def hold_file(parent, name, content, refusal):
    try:
        try:
            fd = os.open(name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
                         | os.O_CLOEXEC, 0o444, dir_fd=parent)
        except FileExistsError:
            pass
        else:
            try:
                os.fchown(fd, 0, 0)
                os.fchmod(fd, 0o444)
                if os.write(fd, content) != len(content):
                    raise ValueError()
            finally:
                os.close(fd)
        fd = os.open(name, FILE_FLAGS, dir_fd=parent)
        try:
            info = os.fstat(fd)
            if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_gid != 0
                    or stat.S_IMODE(info.st_mode) != 0o444
                    or os.read(fd, len(content) + 1) != content):
                raise ValueError()
        finally:
            os.close(fd)
    except (OSError, ValueError):
        raise SystemExit(refusal)


def hold_display(tmp):
    directory = os.open(tmp, DIR_FLAGS)
    try:
        info = os.fstat(directory)
        if info.st_uid != 0 or (info.st_mode & 0o022 and not info.st_mode & stat.S_ISVTX):
            raise SystemExit(X_SOCKET_CONFLICT)
        try:
            try:
                os.mkdir('.X11-unix', 0o1777, dir_fd=directory)
                created = True
            except FileExistsError:
                created = False
            sockets = os.open('.X11-unix', DIR_FLAGS, dir_fd=directory)
        except OSError:
            raise SystemExit(X_SOCKET_CONFLICT)
        try:
            if created:
                os.fchown(sockets, 0, 0)
                os.fchmod(sockets, 0o1777)
            info = os.fstat(sockets)
            if info.st_uid != 0 or info.st_gid != 0 or stat.S_IMODE(info.st_mode) != 0o1777:
                raise SystemExit(X_SOCKET_CONFLICT)
            hold_file(directory, '.X1-lock', b'         1\n', X_LOCK_CONFLICT)
            hold_file(sockets, 'X1', b'', X_SOCKET_CONFLICT)
        finally:
            os.close(sockets)
    finally:
        os.close(directory)


def collect_profile_paths(path, checks):
    parts = collections.deque(pathlib.Path(path).parts[1:])
    parent = pathlib.Path('/')
    checks.add(parent)
    followed = 0
    while parts:
        name = parts.popleft()
        if name == '..':
            parent = parent.parent
            continue
        candidate = parent / name
        try:
            target = candidate.readlink()
        except OSError as error:
            if error.errno not in (errno.ENOENT, errno.EINVAL):
                raise
            checks.add(candidate)
            parent = candidate
            continue
        followed += 1
        if followed > 40:
            raise ValueError()
        if target.is_absolute():
            parent = pathlib.Path('/')
            parts.extendleft(reversed(target.parts[1:]))
        else:
            parts.extendleft(reversed(target.parts))


def has_access(path, mode, uid):
    if os.access(path, mode):
        return True
    try:
        return os.stat(path).st_uid == uid
    except (FileNotFoundError, NotADirectoryError, PermissionError):
        return False


def verify_workload(workload, profile_dir, profiles, port_agent, secrets):
    checks = set()
    try:
        for path in (*profiles, profile_dir):
            collect_profile_paths(path, checks)
        try:
            with os.scandir(profile_dir) as entries:
                for entry in entries:
                    collect_profile_paths(entry.path, checks)
        except FileNotFoundError:
            pass
    except (OSError, ValueError):
        raise SystemExit(PROFILE_WRITABLE)
    pid = os.fork()
    if not pid:
        code = BOUNDARY_FAILED
        try:
            os.setgroups([])
            os.setgid(workload.pw_gid)
            os.setuid(workload.pw_uid)
            if any(has_access(path, os.W_OK, workload.pw_uid) for path in checks):
                code = PROFILE_WRITABLE
            elif has_access(port_agent, os.R_OK, workload.pw_uid):
                code = PORT_AGENT_READABLE
            elif has_access(secrets, os.R_OK, workload.pw_uid) or os.access(secrets, os.X_OK):
                code = SECRETS_ACCESSIBLE
            else:
                code = 0
        finally:
            os._exit(code)
    _, status = os.waitpid(pid, 0)
    code = os.waitstatus_to_exitcode(status)
    if code:
        raise SystemExit(code if code > 0 else BOUNDARY_FAILED)


def verify(controller_name, workload_name, home, lock_path, tmp, tcp_sockets, tcp6_sockets,
           unix_sockets, systemctl_path, profile_dir, port_agent, secrets, *profiles):
    controller = pwd.getpwnam(controller_name)
    workload = pwd.getpwnam(workload_name)
    if os.geteuid() != 0 or controller.pw_uid == 0 or workload.pw_uid in (0, controller.pw_uid):
        raise ValueError()
    home_info = os.stat(home, follow_symlinks=False)
    if (not stat.S_ISDIR(home_info.st_mode) or home_info.st_uid != controller.pw_uid
            or stat.S_IMODE(home_info.st_mode) != 0o700):
        raise SystemExit(HOME_NOT_PRIVATE)

    lock = os.open(lock_path, FILE_FLAGS)
    try:
        info = os.fstat(lock)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o077:
            raise ValueError()
        fcntl.flock(lock, fcntl.LOCK_EX)
        socket_path = tmp + '/.X11-unix/X1'
        x_running(unix_sockets, socket_path)
        vnc_running(tcp_sockets, tcp6_sockets)
        inactive_units(systemctl_path)
        hold_display(tmp)
        x_running(unix_sockets, socket_path)
        vnc_running(tcp_sockets, tcp6_sockets)
        mask_units(systemctl_path)
        verify_workload(workload, profile_dir, profiles, port_agent, secrets)
    finally:
        os.close(lock)


def boundary_entry(*arguments):
    try:
        verify(*arguments)
    except SystemExit:
        raise
    except BaseException:
        raise SystemExit(BOUNDARY_FAILED)
    return ''


if __name__ == '__main__':
    boundary_entry(*sys.argv[1:])
