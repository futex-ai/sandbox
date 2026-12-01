"""Measure apparent size on one filesystem and reject any partial result."""

import os
import subprocess

IMAGE_SIZE_PREFIX = '__SANDBOX_IMAGE_SIZE__='


def image_measure(root='/'):
    if os.geteuid() != 0:
        raise PermissionError()
    result = subprocess.run(
        ['/usr/bin/du', '-sbx', '--', root],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'},
    )
    total, separator, path = result.stdout.partition(b'\t')
    if (result.returncode != 0 or result.stderr or not separator
            or path != os.fsencode(root) + b'\n'
            or not total.isdigit() or total.startswith(b'0')):
        raise ValueError()
    return IMAGE_SIZE_PREFIX + total.decode('ascii')
