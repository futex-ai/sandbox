import sys
import signal


def private_from_workload(home, state, root_pid):
    try:
        with open(f'/proc/{root_pid}/environ', 'rb'):
            return False
    except PermissionError:
        pass
    return not os.access(home, os.X_OK) and not os.access(state, os.X_OK)


def workspace_owner(workspace, workload):
    fd = open_directory(workspace, checked_ancestors=True)
    try:
        info = os.fstat(fd)
        if info.st_uid not in (0, workload.pw_uid):
            raise ValueError()
        if (info.st_uid, info.st_gid) != (workload.pw_uid, workload.pw_gid):
            os.fchown(fd, workload.pw_uid, workload.pw_gid)
    finally:
        os.close(fd)


def checks(controller, workload_name, state, workspace, one_shot):
    workload = pwd.getpwnam(workload_name)
    account = pwd.getpwnam(controller)
    if workload.pw_uid in (account.pw_uid, 0):
        raise SystemExit(PRIVILEGES_REFUSED)
    if any(row.pw_uid == workload.pw_uid and row.pw_name != workload_name
           for row in pwd.getpwall()):
        raise SystemExit(PRIVILEGES_REFUSED)
    root_pid = os.getpid()
    fd = os.pidfd_open(root_pid, 0)
    try:
        signal.pidfd_send_signal(fd, 0)
    finally:
        os.close(fd)
    os.listdir('/proc/1/fd')
    if proc_uids(root_pid) != (0, 0, 0, 0):
        raise ValueError()
    if not as_workload(workload, lambda: private_from_workload(account.pw_dir, state, root_pid)):
        raise ValueError()
    guard_listeners(workload, state)
    workspace_mount(workspace, account.pw_dir, state)
    workspace_owner(workspace, workload)
    if one_shot:
        ensure_watchdog(state, workload.pw_uid, one_shot)


if __name__ == '__main__':
    try:
        checks(*sys.argv[1:])
    except Exception:
        raise SystemExit(SELF_CHECK_FAILED)
