"""Inject recorder faults into the production terminal loader."""

import errno
import fcntl
import multiprocessing
import os
import select
import signal
import termios
import time


def wait_for_shell_exit():
    """Wait for the real shell exit before the recorder first reads the PTY."""
    supervisor = os.getpid()
    open_pidfd = os.pidfd_open

    def open_shell_pidfd(pid, flags=0):
        fd = open_pidfd(pid, flags)
        if os.getpid() != supervisor:
            os.pidfd_open = open_pidfd
            ready = select.poll()
            ready.register(fd, select.POLLIN)
            assert ready.poll(10000), 'shell did not exit before PTY capture'
        return fd

    os.pidfd_open = open_shell_pidfd


def intercept_pty_reads(hook):
    supervisor = os.getpid()
    open_pty = os.openpty
    read = os.read
    master = None

    def track_pty():
        nonlocal master
        master, slave = open_pty()
        return master, slave

    def read_pty(fd, size):
        if fd == master and os.getpid() != supervisor:
            return hook(read, fd, size)
        return read(fd, size)

    os.openpty = track_pty
    os.read = read_pty


def stall_transcript_write():
    """Block the first log write until the recorder hits a full pipe."""
    wait_for_shell_exit()
    intercept_pty_reads(lambda read, fd, size: read(fd, min(size, 1024)))
    supervisor = os.getpid()
    context = multiprocessing.get_context('fork')
    stalling = context.Event()
    pipe_full = context.Event()
    pipe = os.pipe2
    write = os.write
    writer = None
    first_packet = True

    def transcript_pipe(flags):
        nonlocal writer
        os.pipe2 = pipe
        reader, writer = pipe(flags | os.O_DIRECT)
        # One page in packet mode holds one write even if the packet is small.
        fcntl.fcntl(writer, fcntl.F_SETPIPE_SZ, 1)
        return reader, writer

    def stall_write(fd, data):
        nonlocal first_packet
        if os.getpid() == supervisor:
            if os.readlink(f'/proc/self/fd/{fd}').endswith('.log'):
                os.write = write
                stalling.set()
                assert pipe_full.wait(10), 'recorder did not fill the transcript pipe'
                time.sleep(1.5)
        elif fd == writer:
            if not first_packet:
                assert stalling.wait(10), 'transcript write did not stall'
                ready = select.poll()
                ready.register(fd, select.POLLOUT)
                if not ready.poll(0):
                    pipe_full.set()
            first_packet = False
        return write(fd, data)

    os.pipe2 = transcript_pipe
    os.write = stall_write


def fail_recorder_read():
    wait_for_shell_exit()

    def fail(_read, _fd, _size):
        raise OSError(errno.ENXIO, 'test recorder read error')

    intercept_pty_reads(fail)


def expire_drain_on_pty_read():
    """End the drain at a read while FIONREAD reports no bytes."""
    wait_for_shell_exit()
    supervisor = os.getpid()
    monotonic = time.monotonic
    ioctl = fcntl.ioctl
    now = None

    def recorder_clock():
        nonlocal now
        if os.getpid() == supervisor:
            return monotonic()
        if now is None:
            now = 0.0
        return now

    def read_chunk(read, fd, size):
        nonlocal now
        chunk = read(fd, min(size, 1024))
        if now is not None and chunk:
            now = 2.0
        return chunk

    def report_no_readable_bytes(fd, request, *args):
        if request == termios.FIONREAD and os.getpid() != supervisor:
            return bytes(4)
        return ioctl(fd, request, *args)

    time.monotonic = recorder_clock
    fcntl.ioctl = report_no_readable_bytes
    intercept_pty_reads(read_chunk)


def close_before_shell_start():
    """Deliver the close signal when startup releases the identity lock."""
    flock = fcntl.flock

    def unlock_then_close(fd, operation):
        flock(fd, operation)
        if operation == fcntl.LOCK_UN:
            fcntl.flock = flock
            signal.raise_signal(signal.SIGTERM)

    fcntl.flock = unlock_then_close
