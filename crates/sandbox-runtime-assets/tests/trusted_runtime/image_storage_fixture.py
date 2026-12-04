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


def measure_distinct_devices():
    directory = make_workload_home()
    separate = directory / 'separate mount'
    separate.mkdir()
    subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', 'tmpfs', separate],
                   check=True, capture_output=True, timeout=10)
    first, second = directory / 'first', separate / 'second'
    make_file(first, b'12345', workload)
    make_file(second, b'12345678', workload)
    assert first.stat().st_dev != second.stat().st_dev
    expect_output(image_helper('image_measure', first, second), 0, b'__SANDBOX_IMAGE_SIZE__=13')


def measure_root_coverage():
    directory = make_workload_home()
    first, second = directory / 'first', directory / 'second'
    make_file(first, b'12345', workload)
    make_file(second, b'12345678', workload)
    expect_output(image_helper('image_measure', first, second), 0, b'__SANDBOX_IMAGE_SIZE__=13')
    expect_output(image_helper('image_measure', first, first), 0, b'__SANDBOX_IMAGE_SIZE__=5')

    size = independent_du_size(directory)
    expect_output(image_helper('image_measure', directory, first), 0,
                  f'__SANDBOX_IMAGE_SIZE__={size}'.encode('ascii'))

    alias = directory.with_name('image-link')
    alias.symlink_to(directory, target_is_directory=True)
    expect_output(image_helper('image_measure', alias / first.name), 49)
    expect_output(image_helper('image_measure', os.path.relpath(first)), 49)

    measure_crossing_mount(directory)
    measure_same_device_bind(directory)


def independent_du_size(root, *options):
    measured = subprocess.run(['/usr/bin/du', '-sbx', *options, '--', root], check=True,
                              capture_output=True, timeout=10, env={'LC_ALL': 'C'})
    total, separator, path = measured.stdout.partition(b'\t')
    assert not measured.stderr and separator and total.isdigit()
    assert path == os.fsencode(root) + b'\n'
    return int(total)


def measure_crossing_mount(directory):
    root = directory / 'crossing'
    mount = root / 'mnt'
    mount.mkdir(parents=True)
    make_file(root / 'first', b'12345', workload)
    outside = directory / 'outside'
    outside.mkdir()
    make_file(outside / 'second', b'12345678', workload)
    subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', 'tmpfs', mount],
                   check=True, capture_output=True, timeout=10)
    returned = mount / 'ret'
    returned.mkdir()
    bind(outside, returned)
    assert root.stat().st_dev != mount.stat().st_dev
    assert root.stat().st_dev == returned.stat().st_dev
    size = independent_du_size(root) + independent_du_size(returned)
    expect_output(image_helper('image_measure', root, returned), 0,
                  f'__SANDBOX_IMAGE_SIZE__={size}'.encode('ascii'))


def measure_same_device_bind(directory):
    root = directory / 'bind-parent'
    source, alias = root / 'A', root / 'B'
    source.mkdir(parents=True)
    alias.mkdir()
    make_file(source / 'file', b'12345', workload)
    bind(source, alias)
    size = independent_du_size(root, '--exclude=A', '--exclude=B') + independent_du_size(source)
    expect_output(image_helper('image_measure', root, alias), 0,
                  f'__SANDBOX_IMAGE_SIZE__={size}'.encode('ascii'))


def measure_symlink():
    directory = make_workload_home()
    first, link = directory / 'first', directory / 'link'
    make_file(first, b'12345', workload)
    link.symlink_to(first)
    expect_output(image_helper('image_measure', first, link), 49)


def measure_missing():
    directory = make_workload_home()
    first = directory / 'first'
    make_file(first, b'12345', workload)
    expect_output(image_helper('image_measure', first, directory / 'missing'), 49)


{'cache': clean_caches, 'cache-entry-refused': cache_entry_refused, 'size': measure_size,
 'size-distinct-devices': measure_distinct_devices, 'size-root-coverage': measure_root_coverage,
 'size-symlink': measure_symlink, 'size-missing': measure_missing}[case]()
