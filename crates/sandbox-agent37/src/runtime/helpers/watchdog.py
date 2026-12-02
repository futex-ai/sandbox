import signal
import fcntl
import select
import stat
import time


def kill_workload(uid):
    for value in os.listdir('/proc'):
        if not value.isdecimal():
            continue
        pid = int(value)
        try:
            fd = os.pidfd_open(pid, 0)
        except (ProcessLookupError, PermissionError):
            continue
        try:
            if uid in proc_uids(pid):
                signal.pidfd_send_signal(fd, signal.SIGKILL)
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            pass
        finally:
            os.close(fd)


def watch_workload(uid, deadline_ns):
    while True:
        remaining = deadline_ns - time.time_ns()
        if remaining <= 0:
            kill_workload(uid)
            time.sleep(0.05)
        else:
            time.sleep(min(remaining / 1_000_000_000, 1))


def watchdog_child(lock, ready, uid, deadline_ns):
    os.setsid()
    sink = os.open('/dev/null', os.O_RDWR)
    for fd in range(3):
        os.dup2(sink, fd)
    for name in os.listdir('/proc/self/fd'):
        fd = int(name)
        if fd > 2 and fd not in (lock, ready):
            try:
                os.close(fd)
            except OSError as error:
                if error.errno != errno.EBADF:
                    raise
    os.write(ready, b'1')
    os.close(ready)
    watch_workload(uid, deadline_ns)


def ensure_watchdog(state, uid, seconds):
    end = int(seconds) * 1_000_000_000
    if time.time_ns() >= end:
        raise SystemExit(DEADLINE_PASSED)
    state_fd = open_directory(state)
    try:
        # Serialize record publication with the shared bootstrap lock.
        init = os.open('bootstrap-lock', os.O_RDWR | os.O_NOFOLLOW, dir_fd=state_fd)
        try:
            fcntl.flock(init, fcntl.LOCK_EX)
            start_watchdog(state_fd, uid, end)
        finally:
            os.close(init)
    finally:
        os.close(state_fd)


def start_watchdog(state_fd, uid, deadline_ns):
    lock = os.open('watchdog-lock', os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC,
                   0o600, dir_fd=state_fd)
    try:
        info = os.fstat(lock)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o077:
            raise ValueError()
        identity = f'{uid}:{deadline_ns}\n'.encode()
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            if os.pread(lock, len(identity) + 1, 0) != identity:
                raise ValueError()
            return
        if os.pwrite(lock, identity, 0) != len(identity):
            raise ValueError()
        os.ftruncate(lock, len(identity))
        os.fsync(lock)
        ready, report = os.pipe()
        pid = os.fork()
        if pid == 0:
            try:
                os.close(ready)
                watchdog_child(lock, report, uid, deadline_ns)
            finally:
                os._exit(1)
        os.close(report)
        try:
            readable, _, _ = select.select([ready], [], [], 2)
            if not readable or os.read(ready, 1) != b'1':
                try:
                    os.kill(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                os.waitpid(pid, 0)
                raise ValueError()
        finally:
            os.close(ready)
    finally:
        os.close(lock)
