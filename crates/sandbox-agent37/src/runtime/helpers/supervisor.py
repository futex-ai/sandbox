import select
import subprocess
import sys


def append(fd, data, until):
    fcntl.flock(fd, fcntl.LOCK_EX)
    try:
        credit, published, status = positions(fd)
        if status != RUNNING:
            raise ValueError()
        count = min(len(data), CAPACITY - (published - credit))
        if count:
            ring_write(fd, published, data[:count])
            write_at(fd, 0, HEADER.pack(credit, published + count, status))
    finally:
        fcntl.flock(fd, fcntl.LOCK_UN)
    if count == 0 and not pause(until):
        raise TimeoutError()
    return data[count:]


def finish(fd, status):
    fcntl.flock(fd, fcntl.LOCK_EX)
    try:
        credit, published, _ = positions(fd)
        write_at(fd, 0, HEADER.pack(credit, published, status))
    finally:
        fcntl.flock(fd, fcntl.LOCK_UN)


def pump(fd, child, until):
    with child.stdout as source:
        while True:
            remaining = until - time.monotonic()
            if remaining <= 0:
                raise TimeoutError()
            readable, _, _ = select.select([source], [], [], remaining)
            if not readable:
                raise TimeoutError()
            data = memoryview(os.read(source.fileno(), 16384))
            if not data:
                break
            while data:
                data = append(fd, data, until)
    return child.wait(timeout=max(0, until - time.monotonic()))


def supervise(fd, loader, terminate, until):
    child = subprocess.Popen(['/bin/sh', '-c', 'exec ' + loader],
                             stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                             stderr=subprocess.DEVNULL, cwd='/')
    status = FAILED
    try:
        if pump(fd, child, until) == 0:
            status = ENDED
    except (OSError, TimeoutError, subprocess.TimeoutExpired):
        # Closing the pipe also gives a blocked supervisor a chance to run its cleanup.
        child.stdout.close()
        if terminate:
            try:
                subprocess.run(['/bin/sh', '-c', 'exec ' + terminate], stdin=subprocess.DEVNULL,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2)
            except subprocess.TimeoutExpired:
                pass
    finally:
        finish(fd, status)
    return child


def launch(state, attempt, milliseconds, one_shot, loader, terminate, abandon):
    until = time.monotonic() + int(milliseconds) / 1000
    if one_shot:
        until = min(until, time.monotonic() + int(one_shot) - time.time())
    if time.monotonic() >= until:
        raise TimeoutError()
    directory = state_directory(state, attempt)
    try:
        fd = os.open('events', os.O_RDWR | os.O_CREAT | os.O_EXCL | FLAGS, 0o600, dir_fd=directory)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            write_at(fd, 0, HEADER.pack(0, 0, RUNNING))
            fcntl.flock(fd, fcntl.LOCK_UN)
            child = supervise(fd, loader, terminate, until)
        finally:
            os.close(fd)
        # If the adapter disappears, the copied helper still enforces its process budget.
        # Retain its fencing files until it exits, then remove abandoned attempt data.
        while os.fstat(directory).st_nlink and time.monotonic() < until + 3:
            time.sleep(0.05)
        if child.poll() is not None and os.fstat(directory).st_nlink:
            subprocess.run(['/bin/sh', '-c', 'exec ' + abandon], stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=2)
    finally:
        os.close(directory)


if __name__ == '__main__':
    try:
        launch(*sys.argv[1:])
    except Exception:
        raise SystemExit(49)
