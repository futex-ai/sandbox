import sys
import subprocess


def restricted_sudo(name):
    result = subprocess.run(['/usr/bin/sudo', '-n', '-l', '-U', name],
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=5,
                            env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'})
    denial = ('User ' + name + ' is not allowed to run sudo on ').encode('ascii')
    if result.returncode not in (0, 1) or not result.stdout.startswith(denial) or result.stderr:
        raise SystemExit(PRIVILEGES_REFUSED)


def release_workspace(workspace, controller):
    # Agent37 gives a fresh data disk to the default user, the controller. Root takes the mount
    # root back before the copied bootstrap, which accepts only root or the workload as owner.
    fd = open_directory(workspace, checked_ancestors=True)
    try:
        if os.fstat(fd).st_uid == controller.pw_uid:
            os.fchown(fd, 0, 0)
    finally:
        os.close(fd)


def preflight(controller, home, workload, state, workspace, inert):
    if os.getresuid() != (0, 0, 0) or sys.version_info < (3, 10):
        raise ValueError()
    account = pwd.getpwnam(controller)
    if account.pw_uid == 0 or account.pw_dir != home:
        raise SystemExit(ACCOUNT_REFUSED)
    restricted_sudo(controller)
    try:
        pwd.getpwnam(workload)
    except KeyError:
        pass
    else:
        restricted_sudo(workload)
    check_exec_tokens(inert)
    inert_tokens(read_proc('/proc/1/environ', 1024 * 1024).split(b'\0'), inert.encode())
    workspace_mount(workspace, home, state)
    release_workspace(workspace, account)


if __name__ == '__main__':
    try:
        preflight(*sys.argv[1:])
    except Exception:
        raise SystemExit(SELF_CHECK_FAILED)
