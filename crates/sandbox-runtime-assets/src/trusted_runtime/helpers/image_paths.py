"""Open and remove image paths relative to verified directory descriptors."""

import contextlib
import os
import stat

IMAGE_DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
IMAGE_FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC


def image_path_parts(path):
    if path == '/':
        return []
    parts = path[1:].split('/')
    if not path.startswith('/') or any(part in ('', '.', '..') for part in parts):
        raise ValueError()
    return parts


@contextlib.contextmanager
def image_directory(path, *, absent=False):
    parts = image_path_parts(path)
    fd = os.open('/', IMAGE_DIR_FLAGS)
    try:
        for part in parts:
            try:
                child = os.open(part, IMAGE_DIR_FLAGS, dir_fd=fd)
            except FileNotFoundError:
                if not absent:
                    raise
                yield None
                return
            os.close(fd)
            fd = child
        yield fd
    finally:
        os.close(fd)


def image_entry(parent, name):
    try:
        return os.stat(name, dir_fd=parent, follow_symlinks=False)
    except FileNotFoundError:
        return None


def image_same_inode(left, right):
    return (left.st_dev, left.st_ino) == (right.st_dev, right.st_ino)


def image_require_entry(parent, name, expected):
    current = os.stat(name, dir_fd=parent, follow_symlinks=False)
    if not image_same_inode(current, expected):
        raise ValueError()


def image_remove_entry(parent, name, info):
    if not stat.S_ISDIR(info.st_mode):
        image_require_entry(parent, name, info)
        os.unlink(name, dir_fd=parent)
        return
    child = os.open(name, IMAGE_DIR_FLAGS, dir_fd=parent)
    try:
        if not image_same_inode(os.fstat(child), info):
            raise ValueError()
        for entry in os.listdir(child):
            metadata = image_entry(child, entry)
            if metadata is not None:
                image_remove_entry(child, entry, metadata)
        image_require_entry(parent, name, info)
        os.rmdir(name, dir_fd=parent)
    finally:
        os.close(child)
