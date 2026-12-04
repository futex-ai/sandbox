"""Durable terminal identities and pidfd selection."""

import re
import select
from enum import Enum

TERMINAL_SCHEMA = bundle['terminal_schema']
TERMINAL_RECORD_MAX = 1024
TERMINAL_RECORD_SUFFIX = '.identity.json'
TERMINAL_CAPTURE_SUFFIX = '.capture.json'
TERMINAL_PROCESS_NAME = bundle['terminal_process_name'].encode('ascii')
TERMINAL_SELECTION_KEYS = {'pid', 'start', 'boot_id'}
TERMINAL_RECORD_KEYS = TERMINAL_SELECTION_KEYS | {'schema', 'terminal_id', 'operation_id', 'tag'}
TERMINAL_CAPTURE_KEYS = TERMINAL_SELECTION_KEYS | {'operation_id', 'tag'}


class TerminalSelection(Enum):
    READY = 'ready'
    EXITED = 'exited'
    CONFLICT = 'conflict'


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


def terminal_capture_payload(record, state):
    return terminal_json({**{key: record[key] for key in TERMINAL_CAPTURE_KEYS}, 'state': state})


def terminal_capture_backup(name):
    return f'.{name}.pending'


def terminal_capture_complete(directory, record):
    name = record['terminal_id'] + TERMINAL_CAPTURE_SUFFIX
    try:
        if terminal_entry(directory, terminal_capture_backup(name)) is not None:
            return False
        info = terminal_entry(directory, name)
        if (info is None or not stat.S_ISREG(info.st_mode) or info.st_uid != 0
                or stat.S_IMODE(info.st_mode) != 0o600):
            return False
        expected = terminal_capture_payload(record, 'complete')
        return read_file_at(directory, name, len(expected)) == expected
    except (OSError, ValueError):
        return False


def terminal_report_state(directory, record, selection):
    if (selection is TerminalSelection.EXITED and record['boot_id'] == terminal_boot_id()
            and not terminal_capture_complete(directory, record)):
        return 'failed'
    return selection.value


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


def terminal_pin(pid, held):
    try:
        pidfd = os.pidfd_open(pid)
    except ProcessLookupError:
        return None
    held.callback(os.close, pidfd)
    return pidfd


def terminal_scan_exact_tag(tag, held):
    tagged = {}
    for pid in terminal_pids():
        if terminal_process_tag(pid) != tag:
            continue
        pidfd = terminal_pin(pid, held)
        if (pidfd is not None and terminal_process_tag(pid) == tag
                and not terminal_pid_exited(pidfd)):
            tagged[pid] = pidfd
    return tagged


def terminal_record_matches(record):
    try:
        start = child_identity(record['pid'])
        boot_id = terminal_boot_id()
    except (FileNotFoundError, ProcessLookupError):
        return False
    return start == record['start'] and boot_id == record['boot_id']


@contextlib.contextmanager
def terminal_selector(record):
    """Compare pinned exact-tag matches with the recorded process identity."""
    pid = record['pid']
    with contextlib.ExitStack() as held:
        tagged = terminal_scan_exact_tag(record['tag'].encode('ascii'), held)
        pidfd = tagged.get(pid)
        if pidfd is None:
            pidfd = terminal_pin(pid, held)
        matches = pidfd is not None and terminal_record_matches(record)
        tagged = {candidate: fd for candidate, fd in tagged.items() if not terminal_pid_exited(fd)}
        if pidfd is not None and terminal_pid_exited(pidfd):
            matches = False
            tagged.pop(pid, None)
        if matches and len(tagged) == 1 and pid in tagged:
            yield TerminalSelection.READY, pidfd
        elif tagged or matches:
            yield TerminalSelection.CONFLICT, None
        else:
            yield TerminalSelection.EXITED, None
