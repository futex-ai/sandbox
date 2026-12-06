INLINE_PAYLOAD_BASE64_LIMIT = 1024 * 1024


def confined_file(root, path):
    root_parts = [] if root == '/' else root.split('/')[1:]
    if root != '/' + '/'.join(root_parts) or any(p in ('', '.', '..') for p in root_parts):
        raise SystemExit(45)
    parts = path.split('/')
    if not parts or any(p in ('', '.', '..') for p in parts):
        raise SystemExit(48)
    directory = os.open('/', DIRECTORY_FLAGS)
    try:
        for part in root_parts + parts[:-1]:
            child = os.open(part, DIRECTORY_FLAGS, dir_fd=directory)
            os.close(directory)
            directory = child
        fd = os.open(parts[-1], FILE_FLAGS, dir_fd=directory)
        return fd
    finally:
        os.close(directory)


def export_file():
    fd = confined_file(manifest['root'], manifest['path'])
    try:
        export_descriptor(fd, manifest['offset'], manifest['max_bytes'])
    finally:
        os.close(fd)


def export_descriptor(fd, offset, max_bytes):
    info = os.fstat(fd)
    if not stat.S_ISREG(info.st_mode):
        raise SystemExit(46)
    if info.st_size > TRANSFER_LIMIT:
        raise SystemExit(47)
    position = min(offset, info.st_size)
    remaining = min(max_bytes, info.st_size - position)
    digest = hashlib.sha256()
    sizes = []
    while remaining:
        chunk = os.pread(fd, min(remaining, CHUNK), position)
        if not chunk:
            raise OSError()
        write_at(stage, 'chunk-' + str(len(sizes)), chunk, controller_uid, controller_gid)
        digest.update(chunk)
        sizes.append(len(chunk))
        position += len(chunk)
        remaining -= len(chunk)
    result = {'version': 1, 'attempt': attempt, 'total_size': info.st_size,
              'sizes': sizes, 'digest': digest.hexdigest()}
    print(json.dumps(result, separators=(',', ':')), end='')


def read_inline_payload(expected):
    encoded_length = 4 * ((expected + 2) // 3)
    if encoded_length > INLINE_PAYLOAD_BASE64_LIMIT:
        raise SystemExit(STAGED_PAYLOAD_INVALID)
    encoded = sys.stdin.buffer.read(encoded_length + 1)
    if len(encoded) != encoded_length:
        raise SystemExit(STAGED_PAYLOAD_INVALID)
    try:
        data = base64.b64decode(encoded, validate=True)
    except ValueError:
        raise SystemExit(STAGED_PAYLOAD_INVALID)
    if len(data) != expected or hashlib.sha256(data).hexdigest() != manifest['expected_digest']:
        raise SystemExit(STAGED_PAYLOAD_INVALID)
    return data


def assemble(from_stdin=False):
    expected = manifest['expected_size']
    if expected < 0 or expected > TRANSFER_LIMIT:
        raise SystemExit(47)
    inline_payload = read_inline_payload(expected) if from_stdin else None
    destination = os.open('payload', os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW |
                          os.O_CLOEXEC, 0o600, dir_fd=state_fd)

    def write_payload(chunk):
        view = memoryview(chunk)
        while view:
            view = view[os.write(destination, view):]

    def copy_chunk(name, chunk):
        write_payload(chunk)
        try:
            os.unlink(name, dir_fd=stage)
        except OSError:
            raise SystemExit(STAGED_PAYLOAD_INVALID)

    try:
        if inline_payload is None:
            names = ('chunk-' + str(index) for index in range((expected + CHUNK - 1) // CHUNK))
            verify_staged_payload(names, copy_chunk)
        else:
            write_payload(inline_payload)
        os.fsync(destination)
    finally:
        os.close(destination)
    os.fsync(state_fd)
    os.fsync(stage)


def writer(cleanup):
    arguments = ['trusted-writer', manifest['root'], manifest['path'],
                 state_root + '/' + attempt + '/payload', bundle['write_temp_prefix'] + attempt,
                 state_root, 'fences/' + attempt, str(manifest['expected_size']),
                 manifest['expected_digest'], workload.pw_name,
                 str(manifest['retain_fence']).lower() if cleanup else str(TRANSFER_LIMIT)]
    name = 'cleanup' if cleanup else 'writer'
    script = compile(base64.b64decode(bundle['sources'][name], validate=True),
                     '<trusted-file-' + name + '>', 'exec')
    saved = sys.argv
    try:
        sys.argv = arguments
        exec(script, {'__name__': '__main__'})
    except SystemExit as result:
        return result.code
    finally:
        sys.argv = saved
    return 0


def dispatch(*, assemble_stdin=False):
    finished = False
    try:
        if action == 'supervise':
            supervise()
        elif action == 'read':
            finished = True
            export_file()
        elif action == 'assemble':
            assemble(assemble_stdin)
        elif action in ('write', 'reconcile', 'reconcile-resolved'):
            cleanup = action != 'write'
            if cleanup:
                manifest['retain_fence'] = action == 'reconcile'
            status = writer(cleanup)
            finished = status == 0 or (cleanup and status == 51)
            raise SystemExit(status)
        else:
            control()
    except FileNotFoundError:
        raise SystemExit(44)
    except OSError as error:
        if error.errno in (errno.ELOOP, errno.ENOTDIR):
            raise SystemExit(46)
        raise SystemExit(49)
    finally:
        if finished:
            with contextlib.suppress(OSError, ValueError):
                publish('finished')
