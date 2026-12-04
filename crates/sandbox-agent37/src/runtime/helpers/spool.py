import fcntl
import os
import stat
import struct
import time

# Read credit advances on the next offset, after the adapter received the earlier answer.
CAPACITY = 512 * 1024
HEADER = struct.Struct('!QQb')
RUNNING, ENDED, FAILED = 0, 1, 2
FLAGS = os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC


def private_directory(path, owner):
    flags = os.O_RDONLY | os.O_DIRECTORY | FLAGS
    directory = os.open('/', flags)
    try:
        for part in path.split('/')[1:]:
            if part in ('', '.', '..'):
                raise ValueError()
            child = os.open(part, flags, dir_fd=directory)
            os.close(directory)
            directory = child
        info = os.fstat(directory)
        if info.st_uid != owner or stat.S_IMODE(info.st_mode) != 0o700 or not info.st_nlink:
            raise ValueError()
        return directory
    except BaseException:
        os.close(directory)
        raise


def state_directory(state, attempt, owner=0):
    if len(attempt) != 32 or any(c not in '0123456789abcdef' for c in attempt):
        raise ValueError()
    return private_directory(state + '/' + attempt, owner)


def positions(fd):
    data = os.pread(fd, HEADER.size, 0)
    if not data:
        return None
    credit, published, status = HEADER.unpack(data)
    if published < credit or published - credit > CAPACITY or status not in (RUNNING, ENDED, FAILED):
        raise ValueError()
    return credit, published, status


def write_at(fd, offset, data):
    while data:
        count = os.pwrite(fd, data, offset)
        if not count:
            raise OSError()
        offset += count
        data = data[count:]


def ring_write(fd, position, data):
    index = position % CAPACITY
    first = min(len(data), CAPACITY - index)
    write_at(fd, HEADER.size + index, data[:first])
    write_at(fd, HEADER.size, data[first:])


def ring_read(fd, position, length):
    index = position % CAPACITY
    first = min(length, CAPACITY - index)
    tail = os.pread(fd, first, HEADER.size + index)
    head = os.pread(fd, length - first, HEADER.size)
    data = tail + head
    if len(data) != length:
        raise ValueError()
    return data


def pause(until):
    remaining = until - time.monotonic()
    if remaining <= 0:
        return False
    time.sleep(min(0.01, remaining))
    return True
