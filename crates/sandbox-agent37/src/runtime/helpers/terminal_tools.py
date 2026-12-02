"""Confirm terminal executables before a trusted mutation."""

import os
import stat
import sys


def check_terminal_tools(drive, *paths):
    if drive:
        if not os.path.isabs(drive):
            raise ValueError()
        mountpoint, umount, *paths = paths
        try:
            os.lstat(drive)
        except FileNotFoundError:
            pass
        else:
            paths.extend((mountpoint, umount))
    for path in paths:
        if not os.path.isabs(path):
            raise ValueError()
        info = os.stat(path)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0
                or not info.st_mode & 0o111 or info.st_mode & 0o022):
            raise ValueError()


try:
    check_terminal_tools(*sys.argv[1:])
except Exception:
    raise SystemExit(1)
