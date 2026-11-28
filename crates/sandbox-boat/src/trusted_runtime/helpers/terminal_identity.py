"""Durable terminal identities and pidfd selection."""

import re
import select

TERMINAL_SCHEMA = 'sandbox-boat-terminal-identity-v1'
TERMINAL_RECORD_MAX = 1024
TERMINAL_RECORD_SUFFIX = '.identity.json'
TERMINAL_PROCESS_NAME = b'boat-terminal'
TERMINAL_SELECTION_KEYS = {'pid', 'start', 'boot_id'}
TERMINAL_RECORD_KEYS = TERMINAL_SELECTION_KEYS | {'schema', 'terminal_id', 'operation_id', 'tag'}


def terminal_uuid(value):
    if (not isinstance(value, str)
            or not re.fullmatch(r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}', value)):
        raise ValueError()
    return value


def terminal_tag_prefix():
    value = manifest.get('tag_prefix', 'sandbox-terminal-')
    if not isinstance(value, str) or not re.fullmatch(r'[a-zA-Z0-9_.-]{0,254}-', value):
        raise ValueError()
    return value


def terminal_boot_id():
    with open('/proc/sys/kernel/random/boot_id', encoding='ascii') as source:
        return terminal_uuid(source.read(64).strip())


def terminal_json(value):
    return (json.dumps(value, sort_keys=True, separators=(',', ':')) + '\n').encode('ascii')


def terminal_unique_fields(pairs):
    value = {}
    for key, field in pairs:
        if key in value:
            raise ValueError()
        value[key] = field
    return value


def terminal_validate_selector(value):
    if (type(value['pid']) is not int or not 0 < value['pid'] < 2**31
            or not isinstance(value['start'], str)
            or not re.fullmatch(r'(?:0|[1-9][0-9]{0,19})', value['start'])):
        raise ValueError()
    terminal_uuid(value['boot_id'])


def terminal_read_record(directory, terminal_id, prefix):
    name = terminal_id + TERMINAL_RECORD_SUFFIX
    info = terminal_entry(directory, name)
    if info is None:
        raise FileNotFoundError()
    if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or stat.S_IMODE(info.st_mode) != 0o600:
        raise ValueError()
    record = json.loads(read_file_at(directory, name, TERMINAL_RECORD_MAX).decode('utf-8'),
                        object_pairs_hook=terminal_unique_fields)
    if (not isinstance(record, dict) or record.keys() != TERMINAL_RECORD_KEYS
            or record['schema'] != TERMINAL_SCHEMA or record['terminal_id'] != terminal_id
            or record['tag'] != prefix + terminal_id):
        raise ValueError()
    terminal_validate_selector(record)
    terminal_uuid(record['operation_id'])
    return record


def terminal_request_record(directory, *, mutation=False):
    terminal_id = terminal_uuid(manifest['terminal_id'])
    record = terminal_read_record(directory, terminal_id, terminal_tag_prefix())
    if 'operation_id' in manifest and terminal_uuid(manifest['operation_id']) != record['operation_id']:
        raise ValueError()
    if mutation or 'expected' in manifest:
        expected = manifest['expected']
        if not isinstance(expected, dict) or expected.keys() != TERMINAL_SELECTION_KEYS:
            raise ValueError()
        terminal_validate_selector(expected)
        if any(record[key] != value for key, value in expected.items()):
            raise ValueError()
    return record


def terminal_pids():
    return (int(name) for name in os.listdir('/proc') if name.isdecimal())


def terminal_process_tag(pid):
    root = f'/proc/{pid}/'
    try:
        with open(root + 'comm', 'rb') as source:
            if source.read(32).rstrip(b'\n') != TERMINAL_PROCESS_NAME:
                return None
        with open(root + 'status', 'rb') as source:
            if not any(line.split() == [b'Uid:', b'0', b'0', b'0', b'0'] for line in source):
                return None
        with open(root + 'cmdline', 'rb') as source:
            argv = source.read(131072).split(b'\0')
        if (argv[:4] == [b'/usr/bin/python3', b'-I', b'-S', b'-c']
                and argv[-3:-2] == [b'terminal-supervise'] and argv[-1] == b''):
            return argv[-2]
    except (FileNotFoundError, ProcessLookupError):
        pass
    return None


def terminal_pid_exited(pidfd):
    poll = select.poll()
    poll.register(pidfd, select.POLLIN)
    return bool(poll.poll(0))


def terminal_same_process(record):
    try:
        return (record['boot_id'] == terminal_boot_id()
                and child_identity(record['pid']) == record['start'])
    except (FileNotFoundError, ProcessLookupError):
        return False


@contextlib.contextmanager
def terminal_selector(record):
    """Pin the recorded process and recheck its identity before a mutation."""
    tag = record['tag'].encode('ascii')
    pid = record['pid']
    for candidate in terminal_pids():
        if candidate != pid and terminal_process_tag(candidate) == tag:
            raise ValueError()
    if not terminal_same_process(record):
        yield None
        return
    try:
        pidfd = os.pidfd_open(pid)
    except ProcessLookupError:
        yield None
        return
    try:
        if terminal_pid_exited(pidfd) or not terminal_same_process(record):
            yield None
        else:
            if terminal_process_tag(pid) != tag:
                if not terminal_pid_exited(pidfd):
                    raise ValueError()
                yield None
                return
            yield pidfd
    finally:
        os.close(pidfd)
