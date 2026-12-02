"""Publish one controller-owned terminal input after verifying its digest."""

import base64
import fcntl
import hashlib
import sys

PARTIAL = 'terminal-input.partial'
CHUNK = 64 * 1024
MAX_INPUT = 4 * 1024 * 1024


def publish_terminal_input(directory, fd, total, expected):
    digest = hashlib.sha256()
    position = 0
    while position < total:
        chunk = os.pread(fd, min(CHUNK, total - position), position)
        if not chunk:
            raise ValueError()
        digest.update(chunk)
        position += len(chunk)
    if terminal_file(fd).st_size != total or digest.hexdigest() != expected:
        raise ValueError()
    os.link(PARTIAL, 'terminal-input', src_dir_fd=directory, dst_dir_fd=directory,
            follow_symlinks=False)
    os.unlink(PARTIAL, dir_fd=directory)
    os.fsync(directory)


def stage_terminal_input(path, offset, total, expected, encoded):
    offset, total = int(offset), int(total)
    data = base64.b64decode(encoded, validate=True)
    if (not 0 <= offset <= offset + len(data) <= total <= MAX_INPUT
            or len(data) > CHUNK or (not data and total != 0)
            or len(expected) != 64 or any(char not in '0123456789abcdef' for char in expected)):
        raise ValueError()

    os.umask(0o077)
    with terminal_stage(path) as directory:
        fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
        flags = os.O_RDWR | STAGED_FILE_FLAGS
        if offset == 0:
            flags |= os.O_CREAT | os.O_EXCL
        fd = os.open(PARTIAL, flags, 0o600, dir_fd=directory)
        try:
            info = terminal_file(fd)
            if info.st_size != offset or stat.S_IMODE(info.st_mode) != 0o600:
                raise ValueError()
            pending = memoryview(data)
            while pending:
                written = os.pwrite(fd, pending, offset)
                if not written:
                    raise OSError()
                offset += written
                pending = pending[written:]
            os.fsync(fd)
            if offset == total:
                publish_terminal_input(directory, fd, total, expected)
        finally:
            os.close(fd)


try:
    stage_terminal_input(*sys.argv[1:])
except Exception:
    raise SystemExit(1)
