import base64
import fcntl
import hashlib
import os
import stat
import sys

MAX_BUNDLE = 2 * 1024 * 1024
FILE_CHUNK = 4 * 1024 * 1024
FILE_LIMIT = 256 * 1024 * 1024
MAX_PIECE = 64 * 1024
FLAGS = os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC


def upload(path, offset, total, digest, encoded, index=None):
    if index is None:
        name, partial, limit = 'bundle.json', 'bundle.partial', MAX_BUNDLE
    else:
        index = int(index)
        if not 0 <= index < FILE_LIMIT // FILE_CHUNK:
            raise ValueError()
        name = 'chunk-' + str(index)
        partial, limit = name + '.partial', FILE_CHUNK
    offset, total = int(offset), int(total)
    if len(encoded) > ((MAX_PIECE + 2) // 3) * 4:
        raise ValueError()
    data = base64.b64decode(encoded, validate=True)
    if not 0 < len(data) <= MAX_PIECE or not 0 <= offset < offset + len(data) <= total <= limit:
        raise ValueError()
    if len(digest) != 64 or any(ch not in '0123456789abcdef' for ch in digest):
        raise ValueError()
    dir_fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | FLAGS)
    try:
        fcntl.flock(dir_fd, fcntl.LOCK_EX)
        info = os.fstat(dir_fd)
        if info.st_uid != os.geteuid() or stat.S_IMODE(info.st_mode) != 0o700 or not info.st_nlink:
            raise ValueError()
        write_chunk(dir_fd, partial, name, offset, total, digest, data)
    finally:
        os.close(dir_fd)


def write_chunk(dir_fd, partial, name, offset, total, digest, data):
    mode = os.O_RDWR | FLAGS
    if offset == 0:
        mode |= os.O_CREAT | os.O_EXCL
    fd = os.open(partial, mode, 0o600, dir_fd=dir_fd)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid()
                or info.st_size != offset or info.st_nlink != 1 or info.st_mode & 0o077):
            raise ValueError()
        data = memoryview(data)
        while data:
            count = os.pwrite(fd, data, offset)
            if not count:
                raise ValueError()
            offset += count
            data = data[count:]
        os.fsync(fd)
        if offset == total:
            publish(dir_fd, fd, partial, name, total, digest)
    finally:
        os.close(fd)


def publish(dir_fd, fd, partial, name, total, expected):
    digest = hashlib.sha256()
    offset = 0
    while offset < total:
        data = os.pread(fd, min(65536, total - offset), offset)
        if not data:
            raise ValueError()
        digest.update(data)
        offset += len(data)
    if os.fstat(fd).st_size != total or digest.hexdigest() != expected:
        raise ValueError()
    os.link(partial, name, src_dir_fd=dir_fd, dst_dir_fd=dir_fd,
            follow_symlinks=False)
    os.unlink(partial, dir_fd=dir_fd)
    os.fsync(dir_fd)


if __name__ == '__main__':
    try:
        upload(*sys.argv[1:])
    except Exception:
        raise SystemExit(51)
