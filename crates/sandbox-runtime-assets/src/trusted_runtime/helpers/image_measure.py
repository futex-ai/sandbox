"""Measure apparent size across filesystems and reject any partial result."""

import os
import stat
import subprocess

IMAGE_SIZE_PREFIX = '__SANDBOX_IMAGE_SIZE__='


def image_measure(*roots):
    if os.geteuid() != 0:
        raise PermissionError()
    roots = roots or ('/',)
    for root in roots:
        info = os.lstat(root)
        if (stat.S_ISLNK(info.st_mode) or not os.path.isabs(root)
                or root != os.path.realpath(root)):
            raise ValueError()
    result = subprocess.run(
        ['/usr/bin/du', '-sbxc', '--', *roots],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'},
    )
    if result.returncode != 0 or result.stderr or not result.stdout.endswith(b'\n'):
        raise ValueError()
    *lines, summary = result.stdout[:-1].split(b'\n')
    total, _, label = summary.partition(b'\t')
    if label != b'total' or not total.isdigit() or total.startswith(b'0'):
        raise ValueError()
    requested = {os.fsencode(root) for root in roots}
    for line in lines:
        size, _, path = line.partition(b'\t')
        if not size.isdigit() or path not in requested:
            raise ValueError()
    return IMAGE_SIZE_PREFIX + total.decode('ascii')
