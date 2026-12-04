"""Check image cache and size helpers on real files and UIDs."""

def clean_caches():
    workload_home = bind_workload_home_for_quiescence()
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
        return image_helper('image_quiesce_entry', controller_name, workload_name)

    expect_output(clean(), 0, b'__SANDBOX_IMAGE_QUIESCED__')
    assert not cache.exists()
    assert not os.path.lexists(npm / '_cacache')
    assert sentinel.read_bytes() == b'keep'
    npm.rmdir()
    npm.symlink_to(target)
    expect_output(clean(), 49)
    assert npm.is_symlink()
    assert sentinel.read_bytes() == b'keep'


def cache_entry_refused():
    expect_output(image_helper('image_cache_cleanup', make_workload_home()), 49)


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


{'cache': clean_caches, 'cache-entry-refused': cache_entry_refused, 'size': measure_size}[case]()
