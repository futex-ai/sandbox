"""Keep private port credentials in root-only state on the data drive."""

import base64
import contextlib
import fcntl
import json
import math
import os
import pwd
import re
import stat
import sys
import time

DIRECTORY_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
FILE_FLAGS = os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
BOOT_ID_PATH = '/proc/sys/kernel/random/boot_id'
MAX_BYTES = 4096
LEASE_SECONDS = 30
MANIFEST_KEYS = {
    'claim': {'port', 'owner', 'publication'},
    'store': {'port', 'owner', 'publication', 'token'},
    'release': {'port', 'owner'},
}


def unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError()
    return result


def decode_json(data):
    return json.loads(data.decode('utf-8'), object_pairs_hook=unique_object)


def valid_owner(owner):
    return (isinstance(owner, str) and len(owner) == 32
            and all(c in '0123456789abcdef' for c in owner))


def valid_boot_id(boot):
    return (isinstance(boot, str)
            and re.fullmatch(r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}', boot) is not None)


def boot_id():
    with open(BOOT_ID_PATH, encoding='ascii') as source:
        boot = source.read(38).removesuffix('\n')
    if not valid_boot_id(boot):
        raise ValueError()
    return boot


def valid_publication(publication):
    return (isinstance(publication, str) and 1 <= len(publication) <= 128
            and publication.isascii()
            and all(c.isalnum() or c in '-_' for c in publication))


def valid_token(token):
    return (isinstance(token, str) and 5 <= len(token) <= 512 and token.startswith('ibp_')
            and all('!' <= c <= '~' and c not in '\",;\\' for c in token))


def manifest(action):
    encoded = sys.stdin.buffer.read(MAX_BYTES + 1)
    if len(encoded) > MAX_BYTES:
        raise ValueError()
    data = decode_json(base64.b64decode(encoded, validate=True))
    if not isinstance(data, dict) or data.keys() != MANIFEST_KEYS[action]:
        raise ValueError()
    port = data['port']
    if type(port) is not int or not 1024 <= port <= 65535 or port in (5901, 6768):
        raise ValueError()
    if not valid_owner(data['owner']):
        raise ValueError()
    if action == 'claim' and data['publication'] is not None:
        if not valid_publication(data['publication']):
            raise ValueError()
    if action == 'store':
        if not valid_publication(data['publication']) or not valid_token(data['token']):
            raise ValueError()
    return data


def check_ancestor(fd, controller_uid):
    info = os.fstat(fd)
    if info.st_uid == 0 and info.st_mode & stat.S_ISVTX:
        return
    if info.st_uid not in (0, controller_uid) or info.st_mode & 0o022:
        raise ValueError()


@contextlib.contextmanager
def state_parent(path, controller_uid):
    parts = path.split('/')[1:]
    if not path.startswith('/') or any(part in ('', '.', '..') for part in parts):
        raise ValueError()
    fd = os.open('/', DIRECTORY_FLAGS)
    try:
        check_ancestor(fd, controller_uid)
        for part in parts[:-1]:
            child = os.open(part, DIRECTORY_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = child
            check_ancestor(fd, controller_uid)
        yield fd, parts[-1]
    finally:
        os.close(fd)


@contextlib.contextmanager
def private_directory(parent, name):
    try:
        os.mkdir(name, 0o700, dir_fd=parent)
        os.fsync(parent)
    except FileExistsError:
        pass
    fd = os.open(name, DIRECTORY_FLAGS, dir_fd=parent)
    try:
        info = os.fstat(fd)
        if info.st_uid != 0 or stat.S_IMODE(info.st_mode) != 0o700:
            raise ValueError()
        yield fd
    finally:
        os.close(fd)


@contextlib.contextmanager
def store_lock(ports):
    fd = os.open('lock', os.O_RDWR | os.O_CREAT | FILE_FLAGS, 0o600, dir_fd=ports)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o077:
            raise ValueError()
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def valid_lease(lease):
    if not isinstance(lease, dict) or lease.keys() != {'owner', 'boot', 'expires'}:
        return False
    expires = lease['expires']
    return (valid_owner(lease['owner']) and valid_boot_id(lease['boot'])
            and (type(expires) is int or (type(expires) is float and math.isfinite(expires))))


def valid_record(record):
    if not isinstance(record, dict):
        return False
    if 'lease' in record and not valid_lease(record['lease']):
        return False
    if record.keys() == {'lease'}:
        return True
    return (record.keys() in ({'publication', 'token'}, {'publication', 'token', 'lease'})
            and valid_publication(record['publication']) and valid_token(record['token']))


def read_record(ports, name):
    try:
        fd = os.open(name, os.O_RDONLY | FILE_FLAGS, dir_fd=ports)
    except FileNotFoundError:
        return {}
    with os.fdopen(fd, 'rb', buffering=0) as stream:
        info = os.fstat(stream.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0
                or stat.S_IMODE(info.st_mode) != 0o600):
            raise ValueError()
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        return {}
    try:
        record = decode_json(data)
    except (ValueError, RecursionError):
        return {}
    return record if valid_record(record) else {}


def write_record(ports, name, record):
    if not record:
        os.unlink(name, dir_fd=ports)
    else:
        temporary = name + '.tmp'
        try:
            os.unlink(temporary, dir_fd=ports)
        except FileNotFoundError:
            pass
        fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | FILE_FLAGS,
                     0o600, dir_fd=ports)
        with os.fdopen(fd, 'wb') as stream:
            stream.write(json.dumps(record, separators=(',', ':')).encode('utf-8'))
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, name, src_dir_fd=ports, dst_dir_fd=ports)
    os.fsync(ports)


def evaluate_lease(ports, name, record, owner, boot, now):
    """Classify a lease and persist a foreign owner's first window on a new boot."""
    lease = record.get('lease')
    if lease is None:
        return 'free'
    if lease['owner'] == owner:
        return 'own'
    if lease['boot'] != boot:
        lease.update(boot=boot, expires=now + LEASE_SECONDS)
        write_record(ports, name, record)
        return 'foreign'
    return 'foreign' if now < lease['expires'] <= now + LEASE_SECONDS + 1 else 'free'


def claim(ports, name, data, record, lease, boot, now):
    if lease == 'foreign':
        return {'state': 'leased'}
    publication = record.get('publication')
    if publication is not None and publication == data['publication']:
        if lease == 'own':
            del record['lease']
            write_record(ports, name, record)
        return {'state': 'current', 'token': record['token']}
    record['lease'] = {'owner': data['owner'], 'boot': boot, 'expires': now + LEASE_SECONDS}
    write_record(ports, name, record)
    return {'state': 'acquired', 'publication': publication}


def apply(ports, action, data):
    name = str(data['port']) + '.json'
    record = read_record(ports, name)
    boot = boot_id()
    now = time.monotonic()
    lease = evaluate_lease(ports, name, record, data['owner'], boot, now)
    if action == 'claim':
        return claim(ports, name, data, record, lease, boot, now)
    if action == 'store':
        if lease != 'own':
            return {'state': 'lost'}
        write_record(ports, name, {'publication': data['publication'], 'token': data['token']})
        return {'state': 'stored'}
    if lease == 'own':
        del record['lease']
        write_record(ports, name, record)
    return {'state': 'released'}


def port_token_entry(action, controller, state_root):
    if os.geteuid() != 0:
        raise ValueError()
    controller_uid = pwd.getpwnam(controller).pw_uid
    if controller_uid == 0:
        raise ValueError()
    data = manifest(action)
    os.umask(0o077)
    with state_parent(state_root, controller_uid) as (parent, name):
        with private_directory(parent, name) as state, private_directory(state, 'ports') as ports:
            with store_lock(ports):
                reply = apply(ports, action, data)
    return json.dumps(reply, separators=(',', ':'))
