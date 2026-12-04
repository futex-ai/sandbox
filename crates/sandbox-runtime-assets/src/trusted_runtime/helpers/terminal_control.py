"""Terminal entry points and private input delivery."""

import math

TERMINAL_INPUT_FILE = 'terminal-input'
TERMINAL_ACK = b'{}\n'
TERMINAL_INPUT_HEADER = struct.Struct('!36sId')
TERMINAL_SOCKET_TIMEOUT = 1.25
TERMINAL_INPUT_BYTES_PER_SECOND = 1024 * 1024
TERMINAL_CLOSE_TIMEOUT = 2.75
TERMINAL_DELIVERY_UNKNOWN = 50
TERMINAL_INPUT_EXPIRED = 53


def terminal_remaining(deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise TimeoutError()
    return remaining


def terminal_payload_deadline(size, cutoff):
    window = TERMINAL_SOCKET_TIMEOUT + size / TERMINAL_INPUT_BYTES_PER_SECOND
    return min(cutoff, time.monotonic() + window)


def terminal_peer(connection):
    return struct.unpack('3i', connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))


def terminal_receive(connection, size, deadline):
    data = bytearray()
    while len(data) < size:
        connection.settimeout(terminal_remaining(deadline))
        chunk = connection.recv(size - len(data))
        if not chunk:
            raise ValueError()
        data.extend(chunk)
    return data


def terminal_expect_eof(connection, deadline):
    connection.settimeout(terminal_remaining(deadline))
    if connection.recv(1):
        raise ValueError()


def terminal_send(connection, data, deadline, dispatching=None):
    connection.settimeout(terminal_remaining(deadline))
    if dispatching is not None:
        dispatching()
    connection.sendall(data)


def terminal_send_pty(master, data, deadline, stopping):
    remaining = memoryview(data)
    with selectors.DefaultSelector() as events:
        events.register(master, selectors.EVENT_WRITE)
        while remaining:
            if stopping():
                raise ValueError()
            if not events.select(min(TERMINAL_POLL, terminal_remaining(deadline))):
                continue
            terminal_remaining(deadline)
            try:
                remaining = remaining[os.write(master, remaining):]
            except BlockingIOError:
                pass


def terminal_accept_input(listener, master, terminal_id, stopping):
    try:
        connection, _ = listener.accept()
        with connection:
            _, uid, _ = terminal_peer(connection)
            if uid != 0:
                return
            deadline = time.monotonic() + TERMINAL_SOCKET_TIMEOUT
            header = terminal_receive(connection, TERMINAL_INPUT_HEADER.size, deadline)
            requested, size, cutoff = TERMINAL_INPUT_HEADER.unpack(header)
            if requested != terminal_id.encode('ascii') or size > CHUNK or not math.isfinite(cutoff):
                return
            deadline = terminal_payload_deadline(size, cutoff)
            data = terminal_receive(connection, size, deadline)
            terminal_expect_eof(connection, deadline)
            terminal_send_pty(master, data, deadline, stopping)
            terminal_send(connection, TERMINAL_ACK, deadline)
    except (OSError, ValueError):
        return


def terminal_deliver(directory, record, pidfd, data, cutoff, dispatching):
    name = record['terminal_id'] + '.sock'
    info = terminal_entry(directory, name)
    if (info is None or not stat.S_ISSOCK(info.st_mode) or info.st_uid != 0
            or stat.S_IMODE(info.st_mode) != 0o600):
        raise ValueError()
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
        deadline = terminal_payload_deadline(0, cutoff)
        connection.settimeout(terminal_remaining(deadline))
        connection.connect(terminal_socket_path(directory, name))
        pid, uid, _ = terminal_peer(connection)
        if uid != 0 or pid != record['pid'] or terminal_pid_exited(pidfd):
            raise ValueError()
        header = TERMINAL_INPUT_HEADER.pack(record['terminal_id'].encode('ascii'), len(data), cutoff)
        terminal_send(connection, header, deadline, dispatching)
        deadline = terminal_payload_deadline(len(data), cutoff)
        terminal_send(connection, data, deadline)
        connection.shutdown(socket.SHUT_WR)
        if terminal_receive(connection, len(TERMINAL_ACK), deadline) != TERMINAL_ACK:
            raise ValueError()
        terminal_expect_eof(connection, deadline)
        terminal_remaining(deadline)


@contextlib.contextmanager
def terminal_input_payload():
    if input_stdin:
        expected = manifest['expected_size']
        if not 0 <= expected <= CHUNK:
            raise SystemExit(STAGED_PAYLOAD_INVALID)
        yield read_inline_payload(expected)
        return
    try:
        if not 0 <= manifest['expected_size'] <= CHUNK:
            raise SystemExit(STAGED_PAYLOAD_INVALID)
        data = bytearray()
        verify_staged_payload((TERMINAL_INPUT_FILE,), lambda _, chunk: data.extend(chunk))
        yield data
    finally:
        try:
            os.unlink(TERMINAL_INPUT_FILE, dir_fd=stage)
            os.fsync(stage)
        except FileNotFoundError:
            pass
        except OSError:
            raise SystemExit(STAGED_PAYLOAD_INVALID)


def terminal_input():
    may_have_delivered = False

    def dispatching():
        nonlocal may_have_delivered
        may_have_delivered = True

    try:
        with terminal_input_payload() as data:
            terminal_remaining(input_cutoff)
            with terminal_storage() as (_, _, directory):
                record = terminal_request_record(directory, mutation=True)
                with terminal_selector(record) as (selection, pidfd):
                    if selection is not TerminalSelection.READY:
                        raise ValueError()
                    terminal_deliver(directory, record, pidfd, data, input_cutoff, dispatching)
        terminal_remaining(input_cutoff)
        terminal_write_all(1, TERMINAL_ACK)
    except BaseException as error:
        if may_have_delivered:
            raise SystemExit(TERMINAL_DELIVERY_UNKNOWN)
        if isinstance(error, TimeoutError) and time.monotonic() >= input_cutoff:
            raise SystemExit(TERMINAL_INPUT_EXPIRED)
        raise


def terminal_init():
    with terminal_storage(create=True):
        pass


def terminal_transcript_size(directory, name):
    info = terminal_entry(directory, name)
    if info is None:
        return 0
    if not stat.S_ISREG(info.st_mode):
        raise SystemExit(46)
    return info.st_size


def terminal_identity():
    with contextlib.ExitStack() as transcript:
        while True:
            with terminal_storage(create=True) as (_, _, directory):
                record = terminal_request_record(directory)
                with terminal_selector(record) as (selection, _):
                    if selection is TerminalSelection.CONFLICT:
                        raise ValueError()
                    state = terminal_report_state(directory, record, selection)
                    if identity_read is None:
                        terminal_write_all(1, terminal_json({**record, 'state': state}))
                        return
                    offset, max_bytes, cutoff = identity_read
                    name = record['terminal_id'] + '.log'
                    size = terminal_transcript_size(directory, name)
                    remaining = cutoff - time.monotonic()
                    if state == 'ready' and remaining > 0 and size <= offset:
                        waiting = min(0.25, remaining)
                    else:
                        fd = os.open(name, FILE_FLAGS, dir_fd=directory)
                        transcript.callback(os.close, fd)
                        break
            time.sleep(waiting)
        terminal_write_all(1, terminal_json({**record, 'state': state}))
        export_descriptor(fd, offset, max_bytes)


def terminal_stop_supervisors(pidfds):
    deadline = time.monotonic() + TERMINAL_CLOSE_TIMEOUT
    for pidfd in pidfds:
        try:
            signal.pidfd_send_signal(pidfd, signal.SIGTERM)
        except ProcessLookupError:
            pass
    for pidfd in pidfds:
        if not terminal_wait_pid(pidfd, max(0, deadline - time.monotonic())):
            raise TimeoutError()


def terminal_close():
    with terminal_storage() as (_, _, directory):
        record = terminal_request_record(directory, mutation=True)
        with terminal_selector(record) as (selection, pidfd):
            if selection is TerminalSelection.CONFLICT:
                raise ValueError()
            if selection is TerminalSelection.READY:
                terminal_stop_supervisors([pidfd])


def terminal_dispatch():
    os.umask(0o077)
    try:
        actions = {'terminal-init': terminal_init, 'terminal-supervise': terminal_supervise,
                   'terminal-identity': terminal_identity, 'terminal-input': terminal_input,
                   'terminal-close': terminal_close,
                   'terminal-restore-cleanup': terminal_restore_cleanup}
        actions[action]()
    except FileNotFoundError:
        raise SystemExit(44)
    except OSError as error:
        raise SystemExit(46 if error.errno in (errno.ELOOP, errno.ENOTDIR) else 49)
