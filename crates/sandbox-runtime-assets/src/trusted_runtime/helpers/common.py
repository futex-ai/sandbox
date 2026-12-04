import base64
import ctypes
import contextlib
import fcntl
import errno
import hashlib
import json
import os
import pwd
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import time
import uuid

DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC
CHUNK = 4 * 1024 * 1024
TRANSFER_LIMIT = 256 * 1024 * 1024
STAGED_PAYLOAD_INVALID = 51
manifest = bundle['manifest']
workload = pwd.getpwnam(bundle['workload_user'])
if workload.pw_uid in (0, controller_uid) or workload.pw_gid in (0, controller_gid):
    raise ValueError()


def read_file_at(directory, name, maximum, *, staged=False):
    fd = os.open(name, FILE_FLAGS, dir_fd=directory)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_size > maximum:
            raise ValueError()
        if staged and (info.st_uid != controller_uid or info.st_nlink != 1 or info.st_size != maximum):
            raise ValueError()
        content = bytearray()
        while len(content) <= maximum:
            chunk = os.read(fd, min(65536, maximum + 1 - len(content)))
            if not chunk:
                return bytes(content)
            content.extend(chunk)
        raise ValueError()
    finally:
        os.close(fd)


def verify_staged_payload(names, consume):
    remaining = manifest['expected_size']
    digest = hashlib.sha256()
    for name in names:
        length = min(remaining, CHUNK)
        try:
            chunk = read_file_at(stage, name, length, staged=True)
        except (OSError, ValueError):
            raise SystemExit(STAGED_PAYLOAD_INVALID)
        if len(chunk) != length:
            raise SystemExit(STAGED_PAYLOAD_INVALID)
        digest.update(chunk)
        consume(name, chunk)
        remaining -= length
    if remaining or digest.hexdigest() != manifest['expected_digest']:
        raise SystemExit(STAGED_PAYLOAD_INVALID)


def write_at(directory, name, value, uid=0, gid=0):
    # Reserve .write_ for temporary files. Native staging names exclude underscores.
    temporary = '.write_' + os.urandom(16).hex()
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC,
                 0o600, dir_fd=directory)
    try:
        try:
            view = memoryview(value)
            while view:
                view = view[os.write(fd, view):]
            os.fchown(fd, uid, gid)
            os.fsync(fd)
        finally:
            os.close(fd)
        os.link(temporary, name, src_dir_fd=directory, dst_dir_fd=directory,
                follow_symlinks=False)
    finally:
        with contextlib.suppress(FileNotFoundError):
            os.unlink(temporary, dir_fd=directory)
        os.fsync(directory)


def emit(kind, *, output=1, maximum=None, **fields):
    value = {'version': 1, 'attempt': attempt, 'kind': kind, **fields}
    data = json.dumps(value, separators=(',', ':'), ensure_ascii=True).encode('ascii') + b'\n'
    if maximum is not None and os.fstat(output).st_size + len(data) > maximum:
        raise ValueError()
    view = memoryview(data)
    while view:
        view = view[os.write(output, view):]


def marker(name):
    try:
        value = read_file_at(state_fd, name, 64)
    except FileNotFoundError:
        return False
    if value != attempt.encode('ascii'):
        raise ValueError()
    return True


def publish(name):
    try:
        write_at(state_fd, name, attempt.encode('ascii'))
    except FileExistsError:
        if not marker(name):
            raise ValueError()


def wait_marker(name, until):
    while not marker(name):
        if marker('cancel') or time.monotonic() >= until:
            raise TimeoutError()
        time.sleep(0.01)


def process_stat(pid):
    with open('/proc/' + str(pid) + '/stat', 'rb') as source:
        return source.read(65536).rsplit(b') ', 1)[1].split()


def child_identity(pid):
    return process_stat(pid)[19].decode('ascii')


def process_running(pid, start):
    try:
        fields = process_stat(pid)
    except (FileNotFoundError, ProcessLookupError):
        return False
    return fields[0] not in (b'Z', b'X', b'x') and fields[19].decode('ascii') == start


def process_boot_id():
    with open(boot_id_path, encoding='ascii') as source:
        return str(uuid.UUID(source.read(64).strip()))


@contextlib.contextmanager
def child_lock():
    fd = os.open('child-lock', os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC,
                 0o600, dir_fd=state_fd)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0:
            raise ValueError()
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def verified_group_leader(pid, start, pidfd):
    fields = process_stat(pid)
    if fields[19].decode('ascii') != start or list(map(int, fields[2:4])) != [pid, pid]:
        raise ValueError()
    with open(f'/proc/self/fdinfo/{pidfd}', encoding='ascii') as info:
        # A pidfd for a reaped leader reports -1, even if its numeric PID is reused.
        if not any(line.split() == ['Pid:', str(pid)] for line in info):
            raise ValueError()


def group_member_start(pid, leader):
    fields = process_stat(pid)
    if fields[0] not in (b'Z', b'X', b'x') and list(map(int, fields[2:4])) == [leader, leader]:
        return fields[19]
    return None


def signal_group_members(leader, start, leader_fd):
    verified_group_leader(leader, start, leader_fd)
    signaled = set()
    while True:
        previous = len(signaled)
        for entry in os.listdir('/proc'):
            if not entry.isdecimal() or int(entry) == leader:
                continue
            pid = int(entry)
            try:
                member_start = group_member_start(pid, leader)
                if member_start is None or (pid, member_start) in signaled:
                    continue
                member_fd = os.pidfd_open(pid, 0)
            except (FileNotFoundError, ProcessLookupError):
                continue
            try:
                try:
                    if group_member_start(pid, leader) != member_start:
                        continue
                except (FileNotFoundError, ProcessLookupError):
                    continue
                verified_group_leader(leader, start, leader_fd)
                with contextlib.suppress(ProcessLookupError):
                    signal.pidfd_send_signal(member_fd, signal.SIGKILL)
                signaled.add((pid, member_start))
            finally:
                os.close(member_fd)
        if len(signaled) == previous:
            break
    with contextlib.suppress(ProcessLookupError):
        signal.pidfd_send_signal(leader_fd, signal.SIGKILL)


def terminate_group():
    """Return whether the supervisor can still finish on this boot."""
    with child_lock():
        try:
            identity = json.loads(read_file_at(state_fd, 'child.json', 1024))
        except FileNotFoundError:
            publish('cancel')
            return supervisor_running(may_be_unclaimed=True)
        pid = identity['pid']
        if identity['attempt'] != attempt or pid <= 0:
            raise ValueError()
        if identity['boot_id'] != process_boot_id():
            return False
        supervisor = identity['supervisor']
        supervisor_start = identity['supervisor_start']
        if marker('ended'):
            return process_running(supervisor, supervisor_start)
        try:
            pidfd = os.pidfd_open(pid, 0)
        except ProcessLookupError:
            return process_running(supervisor, supervisor_start)
        try:
            try:
                fields = process_stat(pid)
            except (FileNotFoundError, ProcessLookupError):
                return process_running(supervisor, supervisor_start)
            can_finish = process_running(supervisor, supervisor_start)
            if (fields[19].decode('ascii') != identity['start']
                    or (can_finish and int(fields[1]) != supervisor)):
                raise ValueError()
            signal_group_members(pid, identity['start'], pidfd)
            return can_finish
        finally:
            os.close(pidfd)


def clean_attempt():
    for fd in [stage, state_fd]:
        for name in os.listdir(fd):
            info = os.stat(name, dir_fd=fd, follow_symlinks=False)
            if not stat.S_ISREG(info.st_mode):
                raise ValueError()
            os.unlink(name, dir_fd=fd)
        os.fsync(fd)
    os.rmdir(staging_root + '/' + attempt)
    os.rmdir(state_root + '/' + attempt)


def handoff():
    os.setgroups([])
    os.setgid(workload.pw_gid)
    os.setuid(workload.pw_uid)
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(38, 1, 0, 0, 0) != 0:
        raise OSError(ctypes.get_errno())
    os.umask(0o022)
