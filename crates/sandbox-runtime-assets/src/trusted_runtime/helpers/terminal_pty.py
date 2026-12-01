"""Private PTY capture and workload shell lifetime."""

import termios

TERMINAL_TERM_GRACE = 0.5
TERMINAL_KILL_GRACE = 0.75
TERMINAL_POLL = 0.05
TERMINAL_READ_SIZE = 65536
TERMINAL_RECORDER_COMPLETE = b'1'


def terminal_watch_stop():
    requested = False

    def stop(_signal, _frame):
        nonlocal requested
        requested = True

    for signum in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        signal.signal(signum, stop)
    return lambda: requested


def terminal_arm_parent_death(parent, signum):
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(1, signum, 0, 0, 0) != 0 or os.getppid() != parent:
        raise ValueError()


def terminal_close_fds(kept):
    for name in os.listdir('/proc/self/fd'):
        fd = int(name)
        if fd not in kept:
            try:
                os.close(fd)
            except OSError as error:
                if error.errno != errno.EBADF:
                    raise


def terminal_shell(slave, parent):
    try:
        for signum in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT, signal.SIGPIPE):
            signal.signal(signum, signal.SIG_DFL)
        os.setsid()
        fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
        for fd in (0, 1, 2):
            os.dup2(slave, fd)
        terminal_close_fds({0, 1, 2})
        handoff()
        terminal_arm_parent_death(parent, signal.SIGKILL)
        os.chdir(manifest.get('cwd') or bundle['workspace'])
        environment = {'PATH': '/usr/local/bin:/usr/bin:/bin', 'HOME': workload.pw_dir,
                       'USER': workload.pw_name, 'LOGNAME': workload.pw_name,
                       'SHELL': '/bin/bash', 'LANG': 'C.UTF-8', 'LC_ALL': 'C.UTF-8',
                       'TERM': 'xterm-256color'}
        os.execve('/bin/bash', ['bash', '-il'], environment)
    except BaseException:
        os._exit(49)


def terminal_session(leader, signum=None):
    """The recorder retains the unreaped leader until all session members stop."""
    active = 0
    for pid in terminal_pids():
        try:
            if pid != leader and os.getsid(pid) != leader:
                continue
            fd = os.pidfd_open(pid)
            try:
                if terminal_pid_exited(fd) or (pid != leader and os.getsid(pid) != leader):
                    continue
                if signum is not None:
                    signal.pidfd_send_signal(fd, signum)
                active += 1
            finally:
                os.close(fd)
        except ProcessLookupError:
            pass
    return active


def terminal_pty_chunk(master):
    """Read data, return None when temporarily empty, or return b'' on closure."""
    try:
        return os.read(master, TERMINAL_READ_SIZE)
    except BlockingIOError:
        return None
    except OSError as error:
        if error.errno == errno.EIO:
            return b''
        raise


def terminal_capture(master, writer, shell, stopping):
    shell_done = False
    pty_open = True
    stopped_at = None
    killed = False
    pending = b''
    blocked_at = None
    pipe_wait = 0.0
    os.set_blocking(writer, False)
    with selectors.DefaultSelector() as events, contextlib.ExitStack() as held:
        shell_fd = os.pidfd_open(shell)
        held.callback(os.close, shell_fd)
        events.register(shell_fd, selectors.EVENT_READ)
        events.register(master, selectors.EVENT_READ)
        while True:
            close_requested = stopping()
            if stopped_at is None and (close_requested or shell_done):
                terminal_session(shell, signal.SIGTERM)
                stopped_at = time.monotonic()
            if shell_done and not pty_open and not terminal_session(shell):
                break
            if stopped_at is not None:
                now = time.monotonic()
                wall_elapsed = now - stopped_at
                if wall_elapsed >= TERMINAL_TERM_GRACE and not killed:
                    terminal_session(shell, signal.SIGKILL)
                    killed = True
                drain_elapsed = wall_elapsed
                if not close_requested:
                    drain_elapsed -= pipe_wait
                    if blocked_at is not None:
                        drain_elapsed -= now - max(stopped_at, blocked_at)
                if drain_elapsed >= TERMINAL_TERM_GRACE + TERMINAL_KILL_GRACE:
                    if (not pending and not terminal_session(shell)
                            and (not pty_open or not terminal_pty_chunk(master))):
                        break
                    raise TimeoutError()
            for key, _ in events.select(TERMINAL_POLL):
                if key.fd == shell_fd:
                    events.unregister(shell_fd)
                    shell_done = True
                    continue
                if key.fd == master:
                    chunk = terminal_pty_chunk(master)
                    if chunk is None:
                        continue
                    if not chunk:
                        events.unregister(master)
                        pty_open = False
                        continue
                    pending = memoryview(chunk)
                elif stopped_at is not None:
                    pipe_wait += time.monotonic() - max(stopped_at, blocked_at)
                try:
                    written = os.write(writer, pending)
                except BlockingIOError:
                    pass
                else:
                    if not written:
                        raise OSError()
                    pending = pending[written:]
                # Keep one pending chunk while waiting for pipe space and shell exit.
                if pending:
                    blocked_at = time.monotonic()
                    if key.fd == master:
                        events.unregister(master)
                        events.register(writer, selectors.EVENT_WRITE)
                elif key.fd == writer:
                    blocked_at = None
                    events.unregister(writer)
                    events.register(master, selectors.EVENT_READ)
    return os.waitpid(shell, 0)[1]


def terminal_recorder(parent, master, slave, writer, gate, completion):
    try:
        stopping = terminal_watch_stop()
        terminal_arm_parent_death(parent, signal.SIGTERM)
        terminal_close_fds({master, slave, writer, gate, completion})
        if os.read(gate, 1) != b'1' or stopping():
            terminal_write_all(completion, TERMINAL_RECORDER_COMPLETE)
            os._exit(0)
        os.close(gate)
        recorder = os.getpid()
        shell = os.fork()
        if shell == 0:
            terminal_shell(slave, recorder)
        os.close(slave)
        try:
            status = terminal_capture(master, writer, shell, stopping)
        except BaseException:
            terminal_session(shell, signal.SIGKILL)
            raise
        code = os.waitstatus_to_exitcode(status)
        terminal_write_all(completion, TERMINAL_RECORDER_COMPLETE)
        os._exit(128 - code if code < 0 else code)
    except BaseException:
        os._exit(49)
