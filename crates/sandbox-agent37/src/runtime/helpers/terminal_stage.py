"""Descriptor-relative access to private terminal transfer staging."""

import contextlib
import os
import stat

DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
STAGED_FILE_FLAGS = os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC
KEY_FILE = 'terminal-input.key'
INPUT_FILE = 'terminal-input'
KEY_BYTES = 32
MAX_INPUT = 4 * 1024 * 1024


@contextlib.contextmanager
def terminal_stage(path, *, uid=None):
    if not path.startswith('/'):
        raise ValueError()
    parts = path[1:].split('/')
    if any(part in ('', '.', '..') for part in parts):
        raise ValueError()
    fd = os.open('/', DIRECTORY_FLAGS)
    try:
        for part in parts:
            child = os.open(part, DIRECTORY_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = child
        info = os.fstat(fd)
        owner = os.geteuid() if uid is None else uid
        if info.st_uid != owner or stat.S_IMODE(info.st_mode) != 0o700 or not info.st_nlink:
            raise ValueError()
        yield fd
    finally:
        os.close(fd)


def terminal_file(fd, *, uid=None):
    info = os.fstat(fd)
    owner = os.geteuid() if uid is None else uid
    if not stat.S_ISREG(info.st_mode) or info.st_uid != owner or info.st_nlink != 1:
        raise ValueError()
    return info


def read_terminal_input_key(directory, *, uid=None):
    fd = os.open(KEY_FILE, os.O_RDONLY | STAGED_FILE_FLAGS, dir_fd=directory)
    try:
        info = terminal_file(fd, uid=uid)
        if info.st_size != KEY_BYTES or stat.S_IMODE(info.st_mode) != 0o600:
            raise ValueError()
        key = os.read(fd, KEY_BYTES + 1)
        if len(key) != KEY_BYTES:
            raise ValueError()
        return key
    finally:
        os.close(fd)
