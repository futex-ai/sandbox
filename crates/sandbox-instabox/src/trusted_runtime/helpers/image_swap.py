"""Deactivate the snapshot swapfile and overwrite its data in place."""

import os
import re
import stat
import subprocess

IMAGE_SWAP_PATH_ESCAPE = re.compile(rb'\\([0-7]{3})')
IMAGE_SWAP_ZEROES = bytes(1024 * 1024)


def image_swap_active(path, table):
    encoded = os.fsencode(path)
    with open(table, 'rb') as swaps:
        if next(swaps).split() != [b'Filename', b'Type', b'Size', b'Used', b'Priority']:
            raise ValueError()
        for row in swaps:
            name = row.split(maxsplit=1)[0]
            decoded = IMAGE_SWAP_PATH_ESCAPE.sub(
                lambda escape: bytes((int(escape[1], 8),)), name)
            if decoded == encoded:
                return True
    return False


def image_swap_deactivate(path, table, program):
    result = subprocess.run(
        [program, path], env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, timeout=120,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    if result.returncode != 0 or image_swap_active(path, table):
        raise ValueError()


def image_swap_overwrite(fd, size):
    offset = 0
    zeros = memoryview(IMAGE_SWAP_ZEROES)
    while offset < size:
        written = os.pwrite(fd, zeros[:min(len(zeros), size - offset)], offset)
        if written == 0:
            raise OSError()
        offset += written
    os.fsync(fd)
    info = os.fstat(fd)
    if info.st_size != size or info.st_nlink != 1:
        raise ValueError()


def image_swap_entry(path, table, program):
    if os.geteuid() != 0:
        raise PermissionError()
    parent, name = os.path.split(path)
    with image_directory(parent, absent=True) as directory:
        info = image_entry(directory, name) if directory is not None else None
        active = image_swap_active(path, table)
        if info is None:
            if active:
                raise ValueError()
            return '__SANDBOX_IMAGE_SWAP_ZEROED__'
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise ValueError()
        if active:
            image_swap_deactivate(path, table, program)
        fd = os.open(name, os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK,
                     dir_fd=directory)
        try:
            current = os.fstat(fd)
            if (not image_same_inode(current, info) or current.st_nlink != 1
                    or current.st_size != info.st_size):
                raise ValueError()
            image_swap_overwrite(fd, current.st_size)
            image_require_entry(directory, name, current)
        finally:
            os.close(fd)
    return '__SANDBOX_IMAGE_SWAP_ZEROED__'
