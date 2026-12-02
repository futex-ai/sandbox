def encoded(data):
    return base64.b64encode(data).decode('ascii')


def file_layout(root, controller, workload):
    home, state, workspace = [root / part for part in ('home', 'state', 'workspace')]
    stage = home / '.private'
    home.mkdir(mode=0o700)
    os.chown(home, controller.pw_uid, controller.pw_gid)
    assert run(PINNED_BOOTSTRAP, home, stage, state, workspace,
               controller.pw_name, workload.pw_name, ID) == (0, b'', b'')
    return stage, state, workspace


def file_chunks(root, controller, workload):
    stage, _, _ = file_layout(root, controller, workload)
    data = bytes(range(251)) * 1045
    assert len(data) == 262295
    digest = hashlib.sha256(data).hexdigest()

    def push(offset, part, checksum=digest):
        return run(CHUNK, stage / ID, offset, len(data), checksum,
                   encoded(part), 0, user=controller)

    assert push(0, data[:65537]) == (51, b'', b'')
    assert push(0, data[:65536]) == (0, b'', b'')
    assert push(65537, data[65537:65540]) == (51, b'', b'')
    assert not (stage / ID / 'chunk-0').exists()
    for offset in range(65536, len(data), 65536):
        assert push(offset, data[offset:offset + 65536]) == (0, b'', b'')
    chunk = stage / ID / 'chunk-0'
    assert chunk.read_bytes() == data
    info = chunk.stat()
    assert (info.st_uid, stat.S_IMODE(info.st_mode), info.st_nlink) == (controller.pw_uid, 0o600, 1)
    assert run("import sys; open(sys.argv[1], 'rb').read()", chunk, user=workload)[0] == 1

    def fetch(index, offset, length):
        return run(SPOOL + READER, 'file', stage, controller.pw_name, ID,
                   index, len(data), offset, length)

    assert fetch(0, 0, 262145) == (49, b'', b'')
    code, stdout, stderr = fetch(0, 7, 262144)
    assert (code, stderr) == (0, b'')
    assert len(stdout) < 512000
    assert json.loads(stdout) == {'offset': 7, 'data': encoded(data[7:262151]), 'status': 'ended'}
    (stage / ID / 'chunk-1').symlink_to(chunk)
    assert fetch(1, 7, 262144) == (49, b'', b'')


def file_step(stage, state, controller, workload, digest, action, loader=None):
    return run(SPOOL + FILE_ACTION, stage, state, controller.pw_name, workload.pw_name,
               ID, digest, action, 3000, encoded((loader or PINNED_LOADER).encode()))


def file_settlement(root, controller, workload):
    stage, state, workspace = file_layout(root, controller, workload)
    data = b'\x00binary\xfffile'
    expected = hashlib.sha256(data).hexdigest()
    payload = workspace / 'target'
    payload.write_bytes(b'old')
    payload.chmod(0o640)
    sources = {
        name: encoded(source.encode())
        for name, source in [('common', PINNED_COMMON), ('process', PINNED_PROCESS),
                             ('files', PINNED_FILES), ('writer', WRITER), ('cleanup', RECONCILER)]
    }
    manifest = {'operation': 'write', 'root': str(workspace), 'path': 'target',
                'expected_size': len(data), 'expected_digest': expected, 'retain_fence': True}
    bundle = json.dumps({'version': 1, 'attempt': ID, 'workspace': str(workspace),
                         'sources': sources, 'workload_user': workload.pw_name,
                         'manifest': manifest, 'write_temp_prefix': '.sandbox-write-'}).encode()
    digest = hashlib.sha256(bundle).hexdigest()
    assert run(CHUNK, stage / ID, 0, len(bundle), digest,
               encoded(bundle), user=controller) == (0, b'', b'')
    assert run(CHUNK, stage / ID, 0, len(data), expected,
               encoded(data), 0, user=controller) == (0, b'', b'')

    def step(action, code):
        status, stdout, stderr = file_step(stage, state, controller, workload, digest, action)
        assert (status, stderr) == (0, b'')
        assert json.loads(stdout) == {'attempt': ID, 'action': action, 'code': code, 'output': ''}

    step('assemble', 0)
    step('write', 0)
    assert payload.read_bytes() == data
    info = payload.stat()
    assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (workload.pw_uid, workload.pw_gid, 0o640)
    marker = state / 'fences' / ID
    assert not marker.is_symlink()
    step('reconcile', 51)
    assert os.readlink(marker) == 'revoked'
    assert file_step(stage, state, controller, workload, digest, 'write') == (49, b'', b'')
    assert run('import os,sys; os.unlink(sys.argv[1])', marker, user=workload)[0] == 1
    marker.unlink()
    marker.symlink_to(f'commit:{expected}:0:0:416')
    assert file_step(stage, state, controller, workload, digest, 'reconcile') == (49, b'', b'')
    assert payload.stat().st_uid == workload.pw_uid
    marker.unlink()
    marker.symlink_to(f'commit:{expected}:{workload.pw_uid}:{workload.pw_gid}:416')
    temporary = workspace / ('.sandbox-write-' + ID)
    temporary.mkdir(mode=0o700)
    (temporary / 'payload').write_bytes(data)
    payload.write_bytes(b'older data')
    step('reconcile', 51)
    assert payload.read_bytes() == data and not temporary.exists()
    info = payload.stat()
    assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (workload.pw_uid, workload.pw_gid, 0o640)
    step('clean', 0)
    assert marker.is_symlink()
    assert not (stage / ID).exists() and not (state / ID).exists()


def file_signal(root, controller, workload):
    stage, state, _ = file_layout(root, controller, workload)
    killed = 'import os, signal; os.kill(os.getpid(), signal.SIGKILL)'
    assert file_step(stage, state, controller, workload, '0' * 64, 'read', killed) == (49, b'', b'')


