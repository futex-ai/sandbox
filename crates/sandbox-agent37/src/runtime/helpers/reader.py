import base64
import json
import pwd
import sys

READ_MAX = 64 * 1024
READ_EVENT_MAX = 16
WAIT_MS = 750
FILE_PIECE = 256 * 1024
FILE_CHUNK = 4 * 1024 * 1024
FILE_LIMIT = 256 * 1024 * 1024


def emit_chunk(offset, data, status):
    print(json.dumps({'offset': offset, 'data': base64.b64encode(data).decode('ascii'),
                      'status': ('running', 'ended', 'failed')[status]}))


def event_prefix(data):
    offset = 0
    for _ in range(READ_EVENT_MAX):
        newline = data.find(b'\n', offset)
        if newline < 0:
            return data
        offset = newline + 1
    return data[:offset]


def read(fd, offset):
    fcntl.flock(fd, fcntl.LOCK_EX)
    try:
        observed = positions(fd)
        if observed is None:
            return b'', RUNNING
        credit, published, status = observed
        if not credit <= offset <= published:
            raise ValueError()
        size = min(READ_MAX, published - offset)
        if credit != offset:
            write_at(fd, 0, HEADER.pack(offset, published, status))
        data = event_prefix(ring_read(fd, offset, size))
        return data, status if offset + len(data) == published else RUNNING
    finally:
        fcntl.flock(fd, fcntl.LOCK_UN)


def sample(directory, offset):
    try:
        fd = os.open('events', os.O_RDWR | FLAGS, dir_fd=directory)
    except FileNotFoundError:
        return b'', RUNNING
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or stat.S_IMODE(info.st_mode) != 0o600:
            raise ValueError()
        return read(fd, offset)
    finally:
        os.close(fd)


def poll(state, attempt, offset):
    offset = int(offset)
    if offset < 0:
        raise ValueError()
    directory = state_directory(state, attempt)
    try:
        until = time.monotonic() + WAIT_MS / 1000
        while True:
            data, status = sample(directory, offset)
            if data or status != RUNNING or not pause(until):
                emit_chunk(offset, data, status)
                return
    finally:
        os.close(directory)


def download(stage, controller, attempt, index, size, offset, length):
    index, size, offset, length = map(int, (index, size, offset, length))
    if (not 0 <= index < FILE_LIMIT // FILE_CHUNK or not 0 < length <= FILE_PIECE
            or not 0 <= offset < offset + length <= size <= FILE_CHUNK):
        raise ValueError()
    uid = pwd.getpwnam(controller).pw_uid
    directory = state_directory(stage, attempt, uid)
    try:
        fd = os.open('chunk-' + str(index), os.O_RDONLY | FLAGS, dir_fd=directory)
        try:
            info = os.fstat(fd)
            if (not stat.S_ISREG(info.st_mode) or stat.S_IMODE(info.st_mode) != 0o600
                    or info.st_uid != uid or info.st_nlink != 1 or info.st_size != size):
                raise ValueError()
            data = bytearray()
            while len(data) < length:
                part = os.pread(fd, length - len(data), offset + len(data))
                if not part:
                    raise ValueError()
                data.extend(part)
            emit_chunk(offset, data, ENDED)
        finally:
            os.close(fd)
    finally:
        os.close(directory)


if __name__ == '__main__':
    try:
        if sys.argv[1] == 'file':
            download(*sys.argv[2:])
        else:
            poll(*sys.argv[1:])
    except Exception:
        raise SystemExit(49)
