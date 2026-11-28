"""Check image startup, cache, and size helpers on real files and UIDs."""

import stat

CACHE = """
def image_fixture_caches(controller_name, workload_name, path):
    controller = image_controller(controller_name)
    workload = image_workload(controller, workload_name)
    image_handoff(workload)
    return image_cache_cleanup(path)
"""


def token_symlink():
    bind(home, controller.pw_dir)
    target = base / 'private-root-file'
    sentinel = b'export ASCII_TOKEN=private-placeholder\n'
    target.write_bytes(sentinel)
    target.chmod(0o600)
    startup = home / '.bashrc'
    startup.symlink_to(target)
    expect_output(image_helper('image_token_entry', controller_name), 49)
    assert startup.is_symlink()
    assert startup.readlink() == target
    assert target.stat().st_uid == 0
    assert target.read_bytes() == sentinel


def token_rewrite():
    bind(home, controller.pw_dir)
    keep_start = (b'# export OTHER_TOKEN=comment\r\n'
                  b'printf "%s\\n" \'; export OTHER_TOKEN=literal\'\n'
                  b'cat <<\'EXAMPLE\'\nexport OTHER_TOKEN=heredoc\nEXAMPLE\n')
    keep_end = b'export OTHER="OTHER_TOKEN=literal"\n# retain binary byte \xff'
    bashrc = home / '.bashrc'
    make_file(bashrc, keep_start + b'export ASCII_TOKEN="private-placeholder"\r\n'
              b'export ASCII_TOKEN=placeholder\n'
              b'ASCII_TOKEN=private-placeholder\n'
              b'export OTHER=abc#xyz ASCII_TOKEN=private-placeholder\n'
              b'export ASCII_TOKEN\n'
              b'echo setup; export ASCII_TOKEN=private-placeholder\n' + keep_end,
              controller, mode=0o640, group=0)
    profile = home / '.profile'
    expected = b'# other startup line\nexport KEPT=yes\n'
    make_file(profile, b'# other startup line\n'
              b'export \\\n  ASCII_TOKEN="private\nplaceholder"\n'
              b'declare -x ASCII_TOKEN=private-placeholder\n'
              b'export KEPT=yes\n', controller, mode=0o751)
    with bashrc.open('rb') as old:
        previous = os.fstat(old.fileno())
        expect_output(image_helper('image_token_entry', controller_name),
                      0, b'__SANDBOX_IMAGE_TOKEN_REMOVED__')
        assert bashrc.stat().st_ino != previous.st_ino
        assert b'private-placeholder' in old.read()
    assert bashrc.read_bytes() == keep_start + keep_end
    assert profile.read_bytes() == expected
    info = bashrc.stat()
    assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (controller.pw_uid, 0, 0o640)
    info = profile.stat()
    assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (
        controller.pw_uid, controller.pw_gid, 0o751)


def token_residue():
    bind(home, controller.pw_dir)
    lines = (
        b'eval "export ASCII_TOKEN=abc"\n',
        b'printf -v ASCII_TOKEN %s abc\n',
        b'source <(echo ASCII_TOKEN=abc)\n',
        b'# ASCII_TOKEN=abc\n',
    )
    for name in ('.bashrc', '.profile'):
        startup = home / name
        for line in lines:
            contents = b'export ASCII_TOKEN=placeholder\n' + line
            make_file(startup, contents, controller)
            before = startup.stat()
            expect_output(image_helper('image_token_entry', controller_name), 49)
            after = startup.stat()
            assert startup.read_bytes() == contents
            assert (after.st_ino, after.st_mtime_ns, after.st_ctime_ns) == (
                before.st_ino, before.st_mtime_ns, before.st_ctime_ns)
            startup.unlink()


def clean_caches():
    workload_home = make_workload_home()
    target = workload_home / 'outside-cache'
    target.mkdir()
    os.chown(target, workload.pw_uid, workload.pw_gid)
    sentinel = target / '_cacache'
    make_file(sentinel, b'keep', workload)
    cache = workload_home / '.cache'
    cache.mkdir()
    os.chown(cache, workload.pw_uid, workload.pw_gid)
    make_file(cache / 'ordinary', b'cache', workload)
    (cache / 'escape').symlink_to(target)
    npm = workload_home / '.npm'
    npm.mkdir()
    os.chown(npm, workload.pw_uid, workload.pw_gid)
    (npm / '_cacache').symlink_to(target)

    def clean():
        return image_helper('image_fixture_caches', controller_name, workload_name,
                            workload_home, extra=CACHE)

    expect_output(clean(), 0, b'__SANDBOX_IMAGE_CACHES_CLEANED__')
    assert not cache.exists()
    assert not os.path.lexists(npm / '_cacache')
    assert sentinel.read_bytes() == b'keep'
    npm.rmdir()
    npm.symlink_to(target)
    expect_output(clean(), 49)
    assert npm.is_symlink()
    assert sentinel.read_bytes() == b'keep'


def measure_size():
    measured = make_workload_home()
    hidden = measured / 'directory'
    hidden.mkdir()
    os.chown(hidden, workload.pw_uid, workload.pw_gid)
    visible = measured / 'visible'
    make_file(visible, b'five!', workload)
    make_file(hidden / 'hidden', b'along with this', workload)
    expect_output(image_helper('image_measure', visible), 0, b'__SANDBOX_IMAGE_SIZE__=5')
    hidden.chmod(0)
    limited = ['/usr/bin/setpriv', '--bounding-set=-dac_override,-dac_read_search', '--']
    partial = subprocess.run([*limited, '/usr/bin/du', '-sbx', '--', measured],
                             capture_output=True, timeout=10, env={'LC_ALL': 'C'})
    assert partial.returncode != 0
    assert partial.stdout.partition(b'\t')[0].isdigit()
    assert partial.stderr
    expect_output(image_helper('image_measure', measured, prefix=limited), 49)


{'token-symlink': token_symlink, 'token-rewrite': token_rewrite, 'token-residue': token_residue,
 'cache': clean_caches, 'size': measure_size}[case]()
