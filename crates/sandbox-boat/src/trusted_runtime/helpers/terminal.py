"""Trusted terminal supervisor."""

import concurrent.futures
import resource
import struct
import threading


def terminal_new_record():
    terminal_id = terminal_uuid(manifest['terminal_id'])
    tag = terminal_tag_prefix() + terminal_id
    if launch_tag != tag:
        raise ValueError()
    return {'schema': TERMINAL_SCHEMA, 'pid': os.getpid(), 'start': child_identity(os.getpid()),
            'boot_id': terminal_boot_id(), 'terminal_id': terminal_id,
            'operation_id': terminal_uuid(manifest['operation_id']), 'tag': tag}


def terminal_check_file_limit(limit, record_size):
    if type(limit) is not int or not 0 <= limit <= TRANSFER_LIMIT:
        raise ValueError()
    _, hard = resource.getrlimit(resource.RLIMIT_FSIZE)
    if hard != resource.RLIM_INFINITY and max(limit, record_size) > hard:
        raise ValueError()
    resource.setrlimit(resource.RLIMIT_FSIZE, (hard, hard))


def terminal_wait_pid(pidfd, timeout):
    with selectors.DefaultSelector() as events:
        events.register(pidfd, selectors.EVENT_READ)
        return bool(events.select(timeout))


def terminal_dispose_recorder(pid, gate):
    gate.close()
    try:
        if os.waitpid(pid, os.WNOHANG)[0] == pid:
            return
    except ChildProcessError:
        return
    fd = os.pidfd_open(pid)
    try:
        os.kill(pid, signal.SIGTERM)
        if not terminal_wait_pid(fd, 1.5):
            os.kill(pid, signal.SIGKILL)
            if not terminal_wait_pid(fd, 0.5):
                raise TimeoutError()
        os.waitpid(pid, 0)
    finally:
        os.close(fd)


def terminal_start_recorder(lifetime):
    with contextlib.ExitStack() as startup:
        master, slave = os.openpty()
        lifetime.callback(os.close, master)
        startup.callback(os.close, slave)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 120, 0, 0))
        os.set_blocking(master, False)
        reader, writer = os.pipe2(os.O_CLOEXEC)
        lifetime.callback(os.close, reader)
        startup.callback(os.close, writer)
        completion_reader, completion_writer = os.pipe2(os.O_CLOEXEC)
        lifetime.callback(os.close, completion_reader)
        startup.callback(os.close, completion_writer)
        gate_reader, gate_writer = os.pipe2(os.O_CLOEXEC)
        startup.callback(os.close, gate_reader)
        gate = lifetime.enter_context(os.fdopen(gate_writer, 'wb', buffering=0))
        parent = os.getpid()
        recorder = os.fork()
        if recorder == 0:
            terminal_recorder(parent, master, slave, writer, gate_reader, completion_writer)
        lifetime.callback(terminal_dispose_recorder, recorder, gate)
        return recorder, master, reader, completion_reader, gate


def terminal_record_transcript(reader, completion, transcript, limit, write_failed):
    remaining = limit
    write_error = None
    while chunk := os.read(reader, TERMINAL_READ_SIZE):
        if remaining:
            clipped = chunk[:remaining]
            try:
                terminal_write_all(transcript, clipped)
            except OSError as error:
                write_error = error
                remaining = 0
                write_failed.set()
            else:
                remaining -= len(clipped)
    if write_error is not None:
        raise write_error
    os.fsync(transcript)
    if os.read(completion, 1) != TERMINAL_RECORDER_COMPLETE:
        raise OSError('recorder did not complete capture')


def terminal_finish_capture(directory, name, record):
    """Publish completion while keeping the pending inode until the directory sync."""
    temporary = f'.{name}.complete'
    pending = terminal_capture_backup(name)
    fd = terminal_open_log(directory, temporary)
    try:
        try:
            terminal_write_all(fd, terminal_capture_payload(record, 'complete'))
            os.fsync(fd)
        finally:
            os.close(fd)
        os.link(name, pending, src_dir_fd=directory, dst_dir_fd=directory, follow_symlinks=False)
        try:
            os.replace(temporary, name, src_dir_fd=directory, dst_dir_fd=directory)
            os.fsync(directory)
        except OSError:
            os.replace(pending, name, src_dir_fd=directory, dst_dir_fd=directory)
            raise
        os.unlink(pending, dir_fd=directory)
    finally:
        with contextlib.suppress(FileNotFoundError):
            os.unlink(temporary, dir_fd=directory)


def terminal_serve(listener, recorder, master, terminal_id, stopping, captured, write_failed):
    with contextlib.ExitStack() as held, selectors.DefaultSelector() as events:
        pidfd = os.pidfd_open(recorder)
        held.callback(os.close, pidfd)
        events.register(pidfd, selectors.EVENT_READ)
        events.register(listener, selectors.EVENT_READ)
        stop_deadline = None
        while True:
            if stop_deadline is None and (stopping() or write_failed.is_set() or captured.done()):
                os.kill(recorder, signal.SIGTERM)
                events.unregister(listener)
                stop_deadline = time.monotonic() + TERMINAL_TERM_GRACE + TERMINAL_KILL_GRACE + 0.25
            if stop_deadline is not None and time.monotonic() >= stop_deadline:
                raise TimeoutError()
            for key, _ in events.select(TERMINAL_POLL):
                if key.fd == pidfd:
                    return os.waitstatus_to_exitcode(os.waitpid(recorder, 0)[1])
                if stop_deadline is None:
                    terminal_accept_input(listener, master, terminal_id, stopping)


def terminal_supervise():
    # Open every leaf in one directory. Keep a duplicate after releasing its parent lock.
    with contextlib.ExitStack() as lifetime:
        try:
            record = terminal_new_record()
            encoded = terminal_json(record)
            if len(encoded) > TERMINAL_RECORD_MAX:
                raise ValueError()
            limit = manifest['log_limit']
            terminal_check_file_limit(limit, len(encoded))
            stopping = terminal_watch_stop()
            terminal_id = record['terminal_id']
            identity_name = terminal_id + TERMINAL_RECORD_SUFFIX
            capture_name = terminal_id + TERMINAL_CAPTURE_SUFFIX
            log_name = terminal_id + '.log'
            socket_name = terminal_id + '.sock'
            with terminal_storage(manifest['storage'], create=True, exclusive=True) as (_, _, fd):
                directory = os.dup(fd)
                lifetime.callback(os.close, directory)
                for name in (identity_name, capture_name, log_name, socket_name):
                    if terminal_entry(directory, name) is not None:
                        raise FileExistsError()
                transcript = terminal_open_log(directory, log_name)
                lifetime.callback(os.close, transcript)
                try:
                    listener = lifetime.enter_context(terminal_listener(directory, socket_name))
                    recorder, master, reader, completion, gate = terminal_start_recorder(lifetime)
                    # The recorder must not inherit the supervisor's discovery name.
                    libc = ctypes.CDLL(None, use_errno=True)
                    if libc.prctl(15, TERMINAL_PROCESS_NAME, 0, 0, 0) != 0:
                        raise OSError(ctypes.get_errno())
                    terminal_publish_record(directory, capture_name,
                                            terminal_capture_payload(record, 'pending'))
                    terminal_publish_record(directory, identity_name, encoded)
                finally:
                    if terminal_entry(directory, identity_name) is None:
                        os.unlink(log_name, dir_fd=directory)
                        with contextlib.suppress(FileNotFoundError):
                            os.unlink(capture_name, dir_fd=directory)
        finally:
            try:
                clean_attempt()
            finally:
                os.close(stage)
                os.close(state_fd)
        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as worker:
            write_failed = threading.Event()
            captured = worker.submit(terminal_record_transcript, reader, completion,
                                     transcript, limit, write_failed)
            try:
                if not stopping():
                    gate.write(b'1')
                gate.close()
                status = terminal_serve(listener, recorder, master, terminal_id, stopping,
                                        captured, write_failed)
            finally:
                terminal_dispose_recorder(recorder, gate)
            captured.result()
        terminal_finish_capture(directory, capture_name, record)
        raise SystemExit(status)
