"""Download an exact base64 window from one staged terminal export chunk."""

import base64
import sys

MAX_WINDOW = 256 * 1024


def download_terminal_window(path, name, offset, length):
    index = name.removeprefix('chunk-')
    if name == index or not index.isascii() or not index.isdecimal() or str(int(index)) != index:
        raise ValueError()
    offset, length = int(offset), int(length)
    if offset < 0 or not 0 <= length <= MAX_WINDOW:
        raise ValueError()

    with terminal_stage(path) as directory:
        fd = os.open(name, os.O_RDONLY | STAGED_FILE_FLAGS, dir_fd=directory)
        try:
            if offset + length > terminal_file(fd).st_size:
                raise ValueError()
            data = bytearray()
            while len(data) < length:
                chunk = os.pread(fd, length - len(data), offset + len(data))
                if not chunk:
                    raise ValueError()
                data.extend(chunk)
        finally:
            os.close(fd)
    sys.stdout.buffer.write(base64.b64encode(data))
    sys.stdout.buffer.flush()


try:
    download_terminal_window(*sys.argv[1:])
except Exception:
    raise SystemExit(1)
