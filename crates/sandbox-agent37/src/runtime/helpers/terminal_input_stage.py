"""Publish terminal input after unmasking and verifying it with a private key."""

import base64
import fcntl
import hashlib
import sys

PARTIAL = 'terminal-input.partial'
KEY_FILE = 'terminal-input.key'
KEY_BYTES = 32
INPUT_DOMAIN = b'sandbox-terminal-input'
CHUNK = 64 * 1024
MAX_INPUT = 4 * 1024 * 1024


def create_terminal_input_key(path):
    with terminal_stage(path) as directory:
        fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | STAGED_FILE_FLAGS
        fd = os.open(KEY_FILE, flags, 0o600, dir_fd=directory)
        try:
            key = os.urandom(KEY_BYTES)
            if os.write(fd, key) != KEY_BYTES:
                raise OSError()
            os.fsync(fd)
        finally:
            os.close(fd)
        os.fsync(directory)
    sys.stdout.buffer.write(base64.b64encode(key))
    sys.stdout.buffer.flush()


def read_terminal_input_key(directory):
    fd = os.open(KEY_FILE, os.O_RDONLY | STAGED_FILE_FLAGS, dir_fd=directory)
    try:
        info = terminal_file(fd)
        if info.st_size != KEY_BYTES or stat.S_IMODE(info.st_mode) != 0o600:
            raise ValueError()
        key = os.read(fd, KEY_BYTES + 1)
        if len(key) != KEY_BYTES:
            raise ValueError()
        return key
    finally:
        os.close(fd)


def unmask_terminal_input(key, offset, data):
    stream = hashlib.sha256(key + INPUT_DOMAIN)
    end = offset + len(data)
    pad = bytearray()
    for block in range(offset // KEY_BYTES, (end + KEY_BYTES - 1) // KEY_BYTES):
        digest = stream.copy()
        digest.update(block.to_bytes(8, 'big'))
        pad.extend(digest.digest())
    start = offset % KEY_BYTES
    return bytes(byte ^ mask for byte, mask in zip(data, pad[start:start + len(data)], strict=True))


def publish_terminal_input(directory, fd, total, key, expected):
    digest = hashlib.sha256(key)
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
    os.unlink(KEY_FILE, dir_fd=directory)
    os.fsync(directory)


def stage_terminal_input(path, offset, total, expected, encoded):
    offset, total = int(offset), int(total)
    data = base64.b64decode(encoded, validate=True)
    if (not 0 <= offset <= offset + len(data) <= total <= MAX_INPUT
            or len(data) > CHUNK or (not data and total != 0)
            or len(expected) != 64 or any(char not in '0123456789abcdef' for char in expected)):
        raise ValueError()

    with terminal_stage(path) as directory:
        fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
        key = read_terminal_input_key(directory)
        data = unmask_terminal_input(key, offset, data)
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
                publish_terminal_input(directory, fd, total, key, expected)
        finally:
            os.close(fd)


try:
    os.umask(0o077)
    if sys.argv[1] == 'key':
        create_terminal_input_key(*sys.argv[2:])
    else:
        stage_terminal_input(*sys.argv[1:])
except Exception:
    raise SystemExit(1)
