from functools import partial

ATTACH_CHUNK = 32 * 1024
PROCESS_CHUNK = 16 * 1024
DETACHED_SHORT_READ_DELAY = 0.005


def enter_workload_directory(directory):
    handoff()
    os.chdir(directory)


def supervise(send=emit, ready=None, short_read_delay=0):
    write_at(state_fd, 'claimed', attempt.encode('ascii'))
    until = time.monotonic() + manifest['timeout_ms'] / 1000
    child = None
    try:
        boot_id = process_boot_id()
        pid = os.getpid()
        identity = {'attempt': attempt, 'pid': pid, 'start': child_identity(pid),
                    'boot_id': boot_id}
        write_at(state_fd, 'supervisor.json', json.dumps(identity).encode('ascii'))
        send('hello')
        if ready is not None:
            with contextlib.suppress(BrokenPipeError):
                os.write(ready, b'1')
            os.close(ready)
        wait_marker('release', until)
        if marker('cancel'):
            return
        environment = {'PATH': '/usr/local/bin:/usr/bin:/bin', 'HOME': workload.pw_dir,
                       'USER': workload.pw_name, 'LOGNAME': workload.pw_name}
        environment.update(manifest['envs'])
        with child_lock():
            if marker('cancel'):
                return
            directory = manifest['cwd'] or bundle['workspace']
            child = subprocess.Popen([manifest['command'], *manifest['args']],
                                     env=environment,
                                     stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE, close_fds=True, start_new_session=True,
                                     preexec_fn=partial(enter_workload_directory, directory))
            identity = {'attempt': attempt, 'pid': child.pid, 'start': child_identity(child.pid),
                        'supervisor': os.getpid(), 'supervisor_start': child_identity(os.getpid()),
                        'boot_id': boot_id}
            write_at(state_fd, 'child.json', json.dumps(identity).encode('ascii'))
        send('started', pid=child.pid)
        selector = selectors.DefaultSelector()
        for pipe, channel in [(child.stdout, 'stdout'), (child.stderr, 'stderr')]:
            os.set_blocking(pipe.fileno(), False)
            selector.register(pipe, selectors.EVENT_READ, channel)
        while selector.get_map():
            if marker('cancel') or time.monotonic() >= until:
                raise TimeoutError()
            short_read = False
            for key, _ in selector.select(min(0.1, max(0, until - time.monotonic()))):
                chunk = os.read(key.fileobj.fileno(), PROCESS_CHUNK)
                if chunk:
                    send(key.data, data=base64.b64encode(chunk).decode('ascii'))
                    short_read = short_read or len(chunk) < PROCESS_CHUNK
                else:
                    selector.unregister(key.fileobj)
                    key.fileobj.close()
            # Bound framing overhead when a detached workload writes a byte at a time.
            # A one-hour run produces at most two short frames per 5 ms iteration.
            if short_read and short_read_delay:
                time.sleep(min(short_read_delay, max(0, until - time.monotonic())))
        pidfd = os.pidfd_open(child.pid, 0)
        try:
            waiter = selectors.DefaultSelector()
            waiter.register(pidfd, selectors.EVENT_READ)
            if not waiter.select(max(0, until - time.monotonic())):
                raise TimeoutError()
        finally:
            os.close(pidfd)
        with child_lock():
            code = child.wait(timeout=1)
            publish('ended')
        send('exited', exit_code=code if code >= 0 else -code, exited=code >= 0)
        send('success')
        wait_marker('ack', until)
    finally:
        try:
            if child is not None and child.returncode is None:
                # This supervisor owns the unreaped child and reserves its group number until wait.
                try:
                    with contextlib.suppress(ProcessLookupError):
                        os.killpg(child.pid, signal.SIGKILL)
                finally:
                    with contextlib.ExitStack() as held:
                        # Coordinate reaping with external cleanup even after a record-write failure.
                        with contextlib.suppress(OSError, ValueError):
                            held.enter_context(child_lock())
                        child.wait(timeout=1)
        finally:
            publish('finished')


def supervise_detached():
    incoming, ready = os.pipe2(os.O_CLOEXEC)
    pid = os.fork()
    if pid:
        os.close(ready)
        try:
            if os.read(incoming, 1) != b'1':
                os.waitpid(pid, 0)
                raise ValueError()
        finally:
            os.close(incoming)
        return
    try:
        os.close(incoming)
        os.setsid()
        null = os.open('/dev/null', os.O_RDWR | os.O_CLOEXEC)
        for target in (0, 1, 2):
            os.dup2(null, target)
        for entry in os.listdir('/proc/self/fd'):
            fd = int(entry)
            if fd not in (0, 1, 2, state_fd, ready):
                with contextlib.suppress(OSError):
                    os.close(fd)
        log = os.open('events.log', os.O_WRONLY | os.O_APPEND | os.O_CREAT | os.O_EXCL
                      | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600, dir_fd=state_fd)
        os.fchmod(log, 0o600)
        supervise(partial(emit, output=log, maximum=event_log_limit), ready,
                  short_read_delay=DETACHED_SHORT_READ_DELAY)
    except BaseException:
        os._exit(49)
    os._exit(0)


def supervisor_running(*, may_be_unclaimed=False):
    try:
        identity = json.loads(read_file_at(state_fd, 'supervisor.json', 1024))
    except FileNotFoundError:
        if may_be_unclaimed:
            return True
        raise
    pid = identity['pid']
    if identity['attempt'] != attempt or pid <= 0:
        raise ValueError()
    if identity['boot_id'] != process_boot_id():
        return False
    return process_running(pid, identity['start'])


def attach(offset, cutoff):
    fd = os.open('events.log', FILE_FLAGS, dir_fd=state_fd)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0
                or stat.S_IMODE(info.st_mode) != 0o600 or not offset <= info.st_size <= event_log_limit):
            raise ValueError()
        while time.monotonic() < cutoff:
            data = os.pread(fd, ATTACH_CHUNK, offset)
            if not data:
                terminal = 'end' if marker('finished') else None
                if terminal is None and not supervisor_running():
                    terminal = 'end' if marker('finished') else 'lost'
                if terminal is None:
                    time.sleep(min(0.01, max(0, cutoff - time.monotonic())))
                    continue
                data = os.pread(fd, ATTACH_CHUNK, offset)
                if not data:
                    emit(terminal, offset=offset)
                    return
            emit('data', offset=offset, data=base64.b64encode(data).decode('ascii'))
            offset += len(data)
        emit('reconnect', offset=offset)
    finally:
        os.close(fd)


def control():
    if action == 'release':
        publish('release')
    elif action == 'ack':
        publish('ack')
        wait_finished()
    elif action == 'terminate':
        publish('cancel')
        if terminate_group() and marker('claimed'):
            wait_finished()
    elif action == 'clean':
        clean_attempt()
    else:
        raise ValueError()


def wait_finished():
    until = time.monotonic() + 1.5
    while not marker('finished'):
        if time.monotonic() >= until:
            raise TimeoutError()
        time.sleep(0.01)
