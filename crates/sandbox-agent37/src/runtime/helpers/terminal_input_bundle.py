"""Verify private input and bind it to the staged loader bundle."""

import fcntl
import hashlib
import hmac
import json
import pwd

BUNDLE_FILE = 'bundle.json'
MAX_BUNDLE = 2 * 1024 * 1024


def read_terminal_private_file(directory, name, uid, limit):
    fd = os.open(name, os.O_RDONLY | STAGED_FILE_FLAGS, dir_fd=directory)
    with os.fdopen(fd, 'rb') as source:
        info = terminal_file(fd, uid=uid)
        if info.st_size > limit:
            raise ValueError()
        data = source.read(limit + 1)
        if len(data) != info.st_size:
            raise ValueError()
        return data


def replace_terminal_bundle(directory, content, account):
    temporary = '.terminal-input-bundle-' + os.urandom(16).hex()
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | STAGED_FILE_FLAGS,
                 0o600, dir_fd=directory)
    try:
        with os.fdopen(fd, 'wb') as output:
            output.write(content)
            output.flush()
            os.fchown(fd, account.pw_uid, account.pw_gid)
            os.fchmod(fd, 0o600)
            os.fsync(fd)
        os.replace(temporary, BUNDLE_FILE, src_dir_fd=directory, dst_dir_fd=directory)
        os.unlink(KEY_FILE, dir_fd=directory)
        os.fsync(directory)
    finally:
        with contextlib.suppress(FileNotFoundError):
            os.unlink(temporary, dir_fd=directory)


def bind_terminal_input(held, staging, state, controller, attempt, digest, expected):
    if len(attempt) != 32 or any(c not in '0123456789abcdef' for c in attempt):
        raise ValueError()
    account = pwd.getpwnam(controller)
    uid = account.pw_uid
    if uid == 0:
        raise ValueError()
    # Hold the attempt lock through delivery so the abandon helper waits for this action.
    root = held.enter_context(terminal_stage(state + '/' + attempt, uid=0))
    fcntl.flock(root, fcntl.LOCK_EX)
    if not os.fstat(root).st_nlink:
        raise ValueError()
    stage = held.enter_context(terminal_stage(staging + '/' + attempt, uid=uid))
    fcntl.flock(stage, fcntl.LOCK_EX)
    try:
        key = read_terminal_input_key(stage, uid=uid)
        data = read_terminal_private_file(stage, INPUT_FILE, uid, MAX_INPUT)
    except (OSError, ValueError):
        raise SystemExit(51) from None
    keyed = hashlib.sha256(key)
    keyed.update(data)
    if not hmac.compare_digest(keyed.hexdigest(), expected):
        raise SystemExit(51)

    content = read_terminal_private_file(stage, BUNDLE_FILE, uid, MAX_BUNDLE)
    if hashlib.sha256(content).hexdigest() != digest:
        raise ValueError()
    bundle = json.loads(content)
    manifest = bundle['manifest']
    if (bundle['version'] != 1 or bundle['attempt'] != attempt
            or manifest['operation'] != 'terminal_input' or manifest['expected_size'] != 0
            or manifest['expected_digest'] != hashlib.sha256(b'').hexdigest()):
        raise ValueError()
    manifest['expected_size'] = len(data)
    manifest['expected_digest'] = hashlib.sha256(data).hexdigest()
    content = json.dumps(bundle, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    if len(content) > MAX_BUNDLE:
        raise ValueError()
    replace_terminal_bundle(stage, content, account)
    return hashlib.sha256(content).hexdigest()
