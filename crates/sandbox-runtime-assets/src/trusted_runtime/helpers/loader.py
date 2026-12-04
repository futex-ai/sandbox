import base64
import hashlib
import json
import os
import pwd
import stat
import sys
import time

FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
TERMINAL_INPUT_MAX_BUDGET_MS = 27000
TERMINAL_IDENTITY_MAX_RANGE = 256 * 1024 * 1024
TERMINAL_IDENTITY_MAX_BUDGET_MS = 30000
PROCESS_ATTACH_MAX_BUDGET_MS = 540000
PROCESS_EVENT_LOG_LIMIT = 384 * 1024 * 1024


def open_path(path):
    fd = os.open('/', FLAGS)
    try:
        parts = path.split('/')[1:]
        if not path.startswith('/') or any(p in ('', '.', '..') for p in parts):
            raise ValueError()
        for part in parts:
            child = os.open(part, FLAGS, dir_fd=fd)
            os.close(fd)
            fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise


def terminal_arguments(action, argument):
    if action == 'terminal-supervise':
        return {'launch_tag': argument}
    if action == 'terminal-identity':
        if argument is None:
            return {'identity_read': None}
        offset, max_bytes, budget_ms = map(int, argument.split(':'))
        if (argument != f'{offset}:{max_bytes}:{budget_ms}'
                or not 0 <= offset <= TERMINAL_IDENTITY_MAX_RANGE
                or not 0 <= max_bytes <= TERMINAL_IDENTITY_MAX_RANGE
                or not 0 <= budget_ms <= TERMINAL_IDENTITY_MAX_BUDGET_MS):
            raise ValueError()
        return {'identity_read': (offset, max_bytes, time.monotonic() + budget_ms / 1000)}
    if action != 'terminal-input':
        if argument is not None:
            raise ValueError()
        return {}
    input_stdin = argument is not None and argument.startswith('stdin:')
    if input_stdin:
        argument = argument.removeprefix('stdin:')
    if (argument is None or not 1 <= len(argument) <= 5
            or not argument.isascii() or not argument.isdecimal()):
        raise ValueError()
    budget_ms = int(argument)
    if str(budget_ms) != argument or budget_ms > TERMINAL_INPUT_MAX_BUDGET_MS:
        raise ValueError()
    return {'input_cutoff': time.monotonic() + budget_ms / 1000, 'input_stdin': input_stdin}


def action_arguments(action, argument, event_log_limit):
    if action == 'assemble' and argument == 'stdin':
        return {'assemble_stdin': True}
    if action == 'supervise' and argument == 'detached':
        return {'detached': True}
    if action == 'attach':
        if argument is None or len(argument) > 16:
            raise ValueError()
        offset, budget_ms = map(int, argument.split(':'))
        if (argument != f'{offset}:{budget_ms}' or not 0 <= offset <= event_log_limit
                or not 1 <= budget_ms <= PROCESS_ATTACH_MAX_BUDGET_MS):
            raise ValueError()
        return {'attach_offset': offset, 'attach_cutoff': time.monotonic() + budget_ms / 1000}
    return terminal_arguments(action, argument)


def read_bundle(stage, controller_uid, attempt, digest):
    source = os.open('bundle.json', os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC,
                     dir_fd=stage)
    info = os.fstat(source)
    if not stat.S_ISREG(info.st_mode) or info.st_uid != controller_uid or info.st_size > 2 * 1024 * 1024:
        raise ValueError()
    content = bytearray()
    while len(content) <= 2 * 1024 * 1024:
        chunk = os.read(source, 65536)
        if not chunk:
            break
        content.extend(chunk)
    os.close(source)
    if hashlib.sha256(content).hexdigest() != digest:
        raise ValueError()
    bundle = json.loads(content)
    if bundle['version'] != 1 or bundle['attempt'] != attempt:
        raise ValueError()
    return bundle


def load(staging_root, state, controller, attempt, digest, action, argument=None, *,
         boot_id_path='/proc/sys/kernel/random/boot_id', event_log_limit=PROCESS_EVENT_LOG_LIMIT):
    if os.geteuid() != 0 or len(attempt) != 32 or any(c not in '0123456789abcdef' for c in attempt):
        raise ValueError()
    if len(digest) != 64 or any(c not in '0123456789abcdef' for c in digest):
        raise ValueError()
    arguments = action_arguments(action, argument, event_log_limit)
    account = pwd.getpwnam(controller)
    stage = open_path(staging_root + '/' + attempt)
    state_fd = open_path(state + '/' + attempt)
    for fd, uid in [(stage, account.pw_uid), (state_fd, 0)]:
        info = os.fstat(fd)
        if info.st_uid != uid or stat.S_IMODE(info.st_mode) != 0o700:
            raise ValueError()
    bundle = read_bundle(stage, account.pw_uid, attempt, digest)
    os.chdir('/')
    namespace = {'__name__': 'trusted_runtime', 'bundle': bundle, 'stage': stage,
                 'state_fd': state_fd, 'state_root': state, 'staging_root': staging_root,
                 'controller_uid': account.pw_uid, 'controller_gid': account.pw_gid,
                 'action': action, 'attempt': attempt, 'boot_id_path': boot_id_path,
                 'event_log_limit': event_log_limit, **arguments}
    sources = bundle['sources']
    for name in ['common', 'process', 'files']:
        exec(compile(base64.b64decode(sources[name], validate=True),
                     '<trusted-' + name + '>', 'exec'), namespace)
    if arguments.get('detached'):
        namespace['supervise_detached']()
    elif action == 'attach':
        namespace['attach'](arguments['attach_offset'], arguments['attach_cutoff'])
    elif action.startswith('terminal-'):
        for name in ['terminal_storage', 'terminal_identity', 'terminal_pty', 'terminal',
                     'terminal_control', 'terminal_cleanup']:
            exec(compile(base64.b64decode(sources[name], validate=True),
                         '<trusted-' + name + '>', 'exec'), namespace)
        namespace['terminal_dispatch']()
    else:
        namespace['dispatch'](**arguments)


if __name__ == '__main__':
    try:
        load(*sys.argv[1:])
    except SystemExit:
        raise
    except BaseException:
        raise SystemExit(49)
