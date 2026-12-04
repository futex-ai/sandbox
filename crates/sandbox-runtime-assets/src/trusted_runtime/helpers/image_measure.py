"""Measure apparent size across filesystems and reject any partial result."""

import os
import stat
import subprocess

IMAGE_SIZE_PREFIX = '__SANDBOX_IMAGE_SIZE__='


def image_measure(*roots):
    if os.geteuid() != 0:
        raise PermissionError()
    measured = {}
    for root in roots or ('/',):
        info = os.lstat(root)
        if (stat.S_ISLNK(info.st_mode) or not os.path.isabs(root)
                or root != os.path.realpath(root)):
            raise ValueError()
        earlier = measured.get(info.st_dev)
        if earlier is None:
            measured[info.st_dev] = root
        elif root != earlier and not root.startswith(earlier.rstrip('/') + '/'):
            raise ValueError()
    result = subprocess.run(
        ['/usr/bin/du', '-sbx', '--', *measured.values()],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'},
    )
    *lines, end = result.stdout.split(b'\n')
    if result.returncode != 0 or result.stderr or end or len(lines) != len(measured):
        raise ValueError()
    size = 0
    for root, line in zip(measured.values(), lines):
        total, separator, path = line.partition(b'\t')
        if (not separator or path != os.fsencode(root)
                or not total.isdigit() or total.startswith(b'0')):
            raise ValueError()
        size += int(total)
    return IMAGE_SIZE_PREFIX + str(size)
