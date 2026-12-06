"""Exercise the Agent37 size entry through the pinned loader in a private mount namespace."""


def mount_tmpfs(path):
    subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', '-o', 'size=1m', 'tmpfs', path],
                   check=True, capture_output=True, timeout=10)


def independent_du_size(path):
    measured = subprocess.run(['/usr/bin/du', '-sbx', '--', path], check=True,
                              capture_output=True, timeout=10, env={'LC_ALL': 'C'})
    total, separator, name = measured.stdout.partition(b'\t')
    assert not measured.stderr and separator and total.isdigit()
    assert name == os.fsencode(path) + b'\n'
    return int(total)


def retained_size(root, disk, content):
    # GNU du before coreutils 9 also counts directory sizes, so du gives the expected size.
    expected = independent_du_size(root)
    if case != 'same-filesystem':
        expected += independent_du_size(disk)
    assert expected >= content
    expect_output(image_helper('image_measure_retained', root, disk),
                  0, f'__SANDBOX_IMAGE_SIZE__={expected}'.encode('ascii'))


root = Path(workspace) / 'retained-root'
root.mkdir(mode=0o700)
root_file = root / 'base'
if case != 'empty-root':
    make_file(root_file, b'unchanged system content', controller)
disk = root / 'data'
disk.mkdir()

if case in ('separate-filesystem', 'partial-disk', 'empty-disk', 'empty-root'):
    mount_tmpfs(disk)
    assert disk.stat().st_dev != root.stat().st_dev
elif case == 'same-filesystem':
    bind(disk, disk)
    assert disk.stat().st_dev == root.stat().st_dev
elif case == 'same-device-under-separate-filesystem':
    mount_tmpfs(disk)
    sibling = Path(workspace) / 'disk-source'
    sibling.mkdir()
    disk = disk / 'data'
    disk.mkdir()
    bind(sibling, disk)
    assert disk.stat().st_dev == root.stat().st_dev != disk.parent.stat().st_dev

if case != 'empty-disk':
    make_file(disk / 'file', b'workload bytes' * 100, workload)
if case == 'partial-disk':
    private = disk / 'unreadable'
    private.mkdir()
    make_file(private / 'content', b'must be included', workload)
    os.chown(private, workload.pw_uid, workload.pw_gid)
    private.chmod(0)
    limited = ['/usr/bin/setpriv', '--bounding-set=-dac_override,-dac_read_search', '--']
    partial = subprocess.run([*limited, '/usr/bin/du', '-sbx', '--', disk],
                             capture_output=True, timeout=10, env={'LC_ALL': 'C'})
    assert partial.returncode != 0 and partial.stdout.partition(b'\t')[0].isdigit()
    expect_output(image_helper('image_measure_retained', root, disk, prefix=limited), 49)
elif case == 'missing-mount':
    expect_output(image_helper('image_measure_retained', root, disk), 49)
elif case == 'symlink-parent':
    real = disk / 'mounted'
    real.mkdir()
    alias = root / 'alias'
    alias.symlink_to(disk)
    expect_output(image_helper('image_measure_retained', root, alias / 'mounted'), 49)
else:
    retained_size(root, disk, {'empty-disk': 24, 'empty-root': 1400}.get(case, 1424))
