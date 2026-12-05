"""Descriptor-relative storage for terminal logs, records, and sockets."""

import socket


def terminal_path_parent(path, *, controller_ancestor=None):
    if not isinstance(path, str) or not path.startswith('/'):
        raise ValueError()
    parts = path[1:].split('/')
    if any(part in ('', '.', '..') or '\0' in part for part in parts):
        raise ValueError()
    fd = os.open('/', DIRECTORY_FLAGS)
    try:
        for index, part in enumerate(parts[:-1]):
            child = os.open(part, DIRECTORY_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = child
            info = os.fstat(fd)
            mode = stat.S_IMODE(info.st_mode)
            if info.st_uid == 0:
                if mode & 0o022 and not mode & stat.S_ISVTX:
                    raise ValueError()
            elif (index == len(parts) - 2 or info.st_uid != controller_ancestor
                  or mode & 0o022):
                raise ValueError()
        return fd, parts[-1]
    except BaseException:
        os.close(fd)
        raise


def terminal_entry(directory, name):
    try:
        info = os.stat(name, dir_fd=directory, follow_symlinks=False)
    except FileNotFoundError:
        return None
    if stat.S_ISLNK(info.st_mode):
        raise OSError(errno.ELOOP, 'unsafe terminal leaf')
    return info


def terminal_same_inode(left, right):
    return (left.st_dev, left.st_ino) == (right.st_dev, right.st_ino)


def terminal_storage_lock(fd, exclusive):
    deadline = time.monotonic() + 2
    mode = fcntl.LOCK_EX if exclusive else fcntl.LOCK_SH
    while True:
        try:
            fcntl.flock(fd, mode | fcntl.LOCK_NB)
            return
        except BlockingIOError:
            if time.monotonic() >= deadline:
                raise TimeoutError()
            time.sleep(0.01)


@contextlib.contextmanager
def terminal_storage(*, create=False, exclusive=False, absent=False):
    """Lock the parent so removal cannot race initialization or a terminal mutation."""
    with contextlib.ExitStack() as held:
        try:
            allow_controller = bundle.get('terminal_controller_ancestor') is True
            parent, name = terminal_path_parent(
                state_root + '/terminals',
                controller_ancestor=controller_uid if allow_controller else None)
            held.callback(os.close, parent)
            if allow_controller and stat.S_IMODE(os.fstat(parent).st_mode) != 0o700:
                raise ValueError()
            terminal_storage_lock(parent, exclusive)
            held.callback(fcntl.flock, parent, fcntl.LOCK_UN)
            if create:
                try:
                    os.mkdir(name, 0o700, dir_fd=parent)
                    os.fsync(parent)
                except FileExistsError:
                    pass
            directory = os.open(name, DIRECTORY_FLAGS, dir_fd=parent)
        except FileNotFoundError:
            if not absent:
                raise
            yield None, None, None
            return
        held.callback(os.close, directory)
        info = os.fstat(directory)
        if info.st_uid != 0 or stat.S_IMODE(info.st_mode) != 0o700:
            raise ValueError()
        yield parent, name, directory


def terminal_open_log(directory, name):
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC
    return os.open(name, flags, 0o600, dir_fd=directory)


def terminal_write_all(fd, data):
    remaining = memoryview(data)
    while remaining:
        written = os.write(fd, remaining)
        if written == 0:
            raise OSError()
        remaining = remaining[written:]


def terminal_publish_record(directory, name, data):
    temporary = f'.{name}.{os.getpid()}.tmp'
    fd = terminal_open_log(directory, temporary)
    try:
        terminal_write_all(fd, data)
        info = os.fstat(fd)
        os.fsync(fd)
        os.link(temporary, name, src_dir_fd=directory, dst_dir_fd=directory,
                follow_symlinks=False)
        if not terminal_same_inode(info, terminal_entry(directory, name)):
            raise ValueError()
        os.fsync(directory)
    finally:
        os.close(fd)
        os.unlink(temporary, dir_fd=directory)
        os.fsync(directory)


def terminal_socket_path(directory, name):
    # The kernel resolves the socket name relative to this open directory descriptor.
    return f'/proc/self/fd/{directory}/{name}'


@contextlib.contextmanager
def terminal_listener(directory, name):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        previous_mask = os.umask(0o177)
        try:
            listener.bind(terminal_socket_path(directory, name))
        finally:
            os.umask(previous_mask)
        info = terminal_entry(directory, name)
        try:
            listener.listen(8)
            listener.setblocking(False)
            yield listener
        finally:
            current = terminal_entry(directory, name)
            if current is not None:
                if not terminal_same_inode(info, current):
                    raise ValueError()
                os.unlink(name, dir_fd=directory)
                os.fsync(directory)


def terminal_remove_entry(parent, name, info):
    """Remove one tree without traversing links or a replaced directory."""
    if not stat.S_ISDIR(info.st_mode):
        current = os.stat(name, dir_fd=parent, follow_symlinks=False)
        if not terminal_same_inode(info, current):
            raise ValueError()
        os.unlink(name, dir_fd=parent)
        return
    fd = os.open(name, DIRECTORY_FLAGS, dir_fd=parent)
    try:
        if not terminal_same_inode(info, os.fstat(fd)):
            raise ValueError()
        for entry in os.listdir(fd):
            try:
                child = os.stat(entry, dir_fd=fd, follow_symlinks=False)
            except FileNotFoundError:
                continue
            terminal_remove_entry(fd, entry, child)
        current = os.stat(name, dir_fd=parent, follow_symlinks=False)
        if not terminal_same_inode(info, current):
            raise ValueError()
        os.rmdir(name, dir_fd=parent)
    finally:
        os.close(fd)
