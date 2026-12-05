"""Run collected terminal actions through the root wrapper."""


def collected(args, action, *arguments, budget=4000, lock='shared', source=None):
    loader = LOADER if source is None else source
    encoded = base64.b64encode(loader.encode('utf-8')).decode('ascii')
    return run(ACTION, budget, lock, encoded, *args, action, *arguments)


def action_busy(root, workload):
    _, _, state, _ = runtime_paths(root)
    selector = {'pid': 42, 'start': '1', 'boot_id': '00000000-0000-0000-0000-000000000001'}
    cases = [
        ('terminal-init', {}, ()),
        ('terminal-identity', {'terminal_id': TERMINAL_ID}, ()),
        ('terminal-close', {'terminal_id': TERMINAL_ID, 'expected': selector}, ()),
        ('terminal-input', {'terminal_id': TERMINAL_ID, 'expected': selector,
                            'expected_size': 0, 'expected_digest': digest(b'')}, ('25', '0' * 64)),
    ]
    attempts = [(action, prepare(root, workload, {
        'operation': action.replace('-', '_'), **manifest,
    })[1], arguments) for action, manifest, arguments in cases]

    fd = os.open(state, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        for action, args, arguments in attempts:
            outcome = collected(args, action, *arguments, budget=50)
            assert outcome == (85, b'', b''), (action, outcome)
        assert not (state / 'terminals').exists()
    finally:
        os.close(fd)


def action_expires(root, workload):
    _, args = prepare(root, workload, {'operation': 'read'})
    outcome = collected(args, 'read', budget=50, lock='none',
                        source='import time; time.sleep(0.5); print("late reply")')
    assert outcome == (86, b'', b''), outcome


def action_identity(root, workload):
    _, _, state, _ = runtime_paths(root)
    _, args = prepare(root, workload, {'operation': 'terminal_init'})
    assert collected(args, 'terminal-init') == EMPTY_SUCCESS

    boot = uuid.UUID(Path('/proc/sys/kernel/random/boot_id').read_text().strip())
    record = {
        'schema': SCHEMA, 'pid': 42, 'start': '1', 'boot_id': str(uuid.UUID(int=boot.int ^ 1)),
        'terminal_id': TERMINAL_ID, 'operation_id': OPERATION_ID, 'tag': TAG_PREFIX + TERMINAL_ID,
    }
    path = state / 'terminals' / (TERMINAL_ID + '.identity.json')
    staged_file(path, json.dumps(record).encode('ascii'), pwd.getpwnam('root'))
    _, args = prepare(root, workload, {
        'operation': 'terminal_identity', 'terminal_id': TERMINAL_ID, 'tag_prefix': TAG_PREFIX,
    })
    expected = json.dumps({**record, 'state': 'exited'}, sort_keys=True, separators=(',', ':'))
    assert collected(args, 'terminal-identity') == (0, (expected + '\n').encode('ascii'), b'')


def input_for_action(root, workload, selector, data):
    path, args = prepare(root, workload, {
        'operation': 'terminal_input', 'terminal_id': TERMINAL_ID, 'tag_prefix': TAG_PREFIX,
        'expected': selector, 'expected_size': 0, 'expected_digest': digest(b''),
    })
    key = new_key(path)
    checksum = digest(key + data)
    for offset in range(0, len(data), 64 * 1024):
        assert append(path, key, offset, len(data), checksum,
                      data[offset:offset + 64 * 1024]) == EMPTY_SUCCESS
    check_publication(path, data, key)
    return path, args, checksum


def action_refuses_input(root, workload):
    selector = {'pid': 42, 'start': '1', 'boot_id': '00000000-0000-0000-0000-000000000001'}
    data = b'\0\xffinput'
    for issue, code in (('digest', 51), ('bundle', 49), ('key', 51), ('link', 51)):
        path, args, checksum = input_for_action(root, workload, selector, data)
        bundle = path / 'bundle.json'
        if issue == 'digest':
            checksum = '0' * 64
        elif issue == 'bundle':
            bundle.write_bytes(bundle.read_bytes() + b'\n')
        elif issue == 'key':
            (path / KEY_FILE).unlink()
        else:
            os.link(path / 'terminal-input', path / 'other-link')
        before = bundle.read_bytes()
        outcome = collected(args, 'terminal-input', '3000', checksum)
        assert outcome == (code, b'', b''), (issue, outcome)
        assert bundle.read_bytes() == before
        assert (path / 'terminal-input').read_bytes() == data


def action_input_expires(root, workload):
    selector = {'pid': 42, 'start': '1', 'boot_id': '00000000-0000-0000-0000-000000000001'}
    path, args, checksum = input_for_action(root, workload, selector, b'x')
    assert collected(args, 'terminal-input', '0', checksum) == (53, b'', b'')
    assert not (path / KEY_FILE).exists()
    assert not (path / 'terminal-input').exists()

    _, args, checksum = input_for_action(root, workload, selector, b'x')
    source = 'import sys; assert 0 <= int(sys.argv[7]) <= 3750'
    assert collected(args, 'terminal-input', '4000', checksum, source=source) == EMPTY_SUCCESS


def restore_preserves_workspace(root, workload):
    _, _, state, _ = runtime_paths(root)
    workspace = root / 'sandbox-drive'
    _, args = prepare(root, workload, {'operation': 'terminal_init'}, workspace=workspace)
    assert collected(args, 'terminal-init') == EMPTY_SUCCESS
    content = b'preserve the workspace across restore'
    file = staged_file(workspace / 'keep', content, workload)
    storage = state / 'terminals'
    staged_file(storage / 'old.log', b'inherited transcript', pwd.getpwnam('root'))
    _, args = prepare(root, workload, {
        'operation': 'terminal_restore_cleanup', 'tag_prefix': TAG_PREFIX,
        'drive_mount': str(state / 'no-drive-mount'), 'drive_directory': str(state / 'no-drive-data'),
    }, workspace=workspace)
    assert collected(args, 'terminal-restore-cleanup', lock='none') == EMPTY_SUCCESS
    assert file.is_file() and file.read_bytes() == content
    assert not storage.exists()
