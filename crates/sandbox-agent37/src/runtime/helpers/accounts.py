import ctypes
import errno
import os
import pwd
import re

TOKEN_NAMES = (b'AGENT37_MANAGED_TOKEN', b'AGENT37_STARTER_TOKEN', b'OPENCLAW_STARTER_TOKEN')
ACCOUNT_REFUSED = 60
PRIVILEGES_REFUSED = 61
LISTENER_REFUSED = 62
SELF_CHECK_FAILED = 63
DEADLINE_PASSED = 64
DIRECTORY = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC


def inert_tokens(entries, expected):
    for name in TOKEN_NAMES:
        prefix = name + b'='
        if [item[len(prefix):] for item in entries if item.startswith(prefix)] != [expected]:
            raise ValueError()


def check_exec_tokens(expected):
    inert_tokens([name + b'=' + value for name, value in os.environb.items()], expected.encode())


def read_proc(path, limit):
    with open(path, 'rb') as source:
        data = source.read(limit + 1)
    if len(data) > limit:
        raise ValueError()
    return data


def open_directory(path, *, checked_ancestors=False):
    parts = path.split('/')[1:]
    if not path.startswith('/') or any(part in ('', '.', '..') for part in parts):
        raise ValueError()
    fd = os.open('/', DIRECTORY)
    try:
        for part in parts:
            if checked_ancestors:
                info = os.fstat(fd)
                if info.st_uid != 0 or (info.st_mode & 0o022 and not info.st_mode & 0o1000):
                    raise ValueError()
            child = os.open(part, DIRECTORY, dir_fd=fd)
            os.close(fd)
            fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise


def become_workload(workload):
    os.setgroups([])
    os.setgid(workload.pw_gid)
    os.setuid(workload.pw_uid)
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(38, 1, 0, 0, 0) != 0 or libc.prctl(39, 0, 0, 0, 0) != 1:
        raise ValueError()
    if os.getresuid() != (workload.pw_uid,) * 3 or os.getgroups():
        raise ValueError()


def as_workload(workload, check):
    pid = os.fork()
    if pid == 0:
        try:
            become_workload(workload)
            os._exit(0 if check() else 1)
        except BaseException:
            os._exit(2)
    _, status = os.waitpid(pid, 0)
    if not os.WIFEXITED(status) or os.WEXITSTATUS(status) not in (0, 1):
        raise ValueError()
    return os.WEXITSTATUS(status) == 0


def proc_uids(pid):
    for line in read_proc(f'/proc/{pid}/status', 64 * 1024).splitlines():
        if line.startswith(b'Uid:'):
            uids = tuple(map(int, line.split()[1:]))
            if len(uids) == 4:
                return uids
    raise ValueError()


def workspace_mount(workspace, home, state):
    # The billed disk must be mounted at this path before a root ownership change.
    def overlaps(left, right):
        return left == right or left.startswith(right + '/') or right.startswith(left + '/')

    if workspace == '/' or overlaps(workspace, home) or overlaps(workspace, state):
        raise ValueError()
    encoded = os.fsencode(workspace)
    for line in read_proc('/proc/self/mountinfo', 4 * 1024 * 1024).splitlines():
        mount = re.sub(rb'\\([0-7]{3})', lambda match: bytes([int(match[1], 8)]), line.split()[4])
        if mount == encoded:
            return
    raise ValueError()
