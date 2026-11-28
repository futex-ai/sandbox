"""Resolve the trusted controller and drop to the distinct workload account."""

import ctypes
import os
import pwd


def image_controller(name):
    if os.geteuid() != 0:
        raise PermissionError()
    account = pwd.getpwnam(name)
    if account.pw_uid == 0:
        raise ValueError()
    return account


def image_workload(controller, name):
    account = pwd.getpwnam(name)
    if account.pw_uid in (0, controller.pw_uid) or account.pw_gid in (0, controller.pw_gid):
        raise ValueError()
    return account


def image_handoff(workload):
    os.setgroups([])
    os.setgid(workload.pw_gid)
    os.setuid(workload.pw_uid)
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(38, 1, 0, 0, 0) != 0:
        raise OSError(ctypes.get_errno())
