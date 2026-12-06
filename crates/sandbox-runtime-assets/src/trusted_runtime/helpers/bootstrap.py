import contextlib
import fcntl
import grp
import os
import pwd
import stat
import subprocess
import sys

FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC


def directory_parts(path):
    parts = path.split('/')[1:]
    if not path.startswith('/') or any(p in ('', '.', '..') for p in parts):
        raise ValueError()
    return parts


def check_ancestor(fd, owner):
    info = os.fstat(fd)
    if info.st_uid == 0 and info.st_mode & stat.S_ISVTX:
        return
    if info.st_uid not in (0, owner) or info.st_mode & 0o022:
        raise ValueError()


@contextlib.contextmanager
def directory_parent(parts, owner, *, start_fd=None):
    fd = os.open('/', FLAGS) if start_fd is None else os.dup(start_fd)
    try:
        check_ancestor(fd, owner)
        for part in parts:
            child = os.open(part, FLAGS, dir_fd=fd)
            os.close(fd)
            fd = child
            check_ancestor(fd, owner)
        yield fd
    finally:
        os.close(fd)


def directory(path, owner, private, create=False, *, ancestor_owner=None):
    parts = directory_parts(path)
    with directory_parent(parts[:-1], owner if ancestor_owner is None else ancestor_owner) as parent:
        if create:
            try:
                os.mkdir(parts[-1], 0o700, dir_fd=parent)
                os.fsync(parent)
            except FileExistsError:
                pass
        fd = os.open(parts[-1], FLAGS, dir_fd=parent)
    try:
        info = os.fstat(fd)
        if info.st_uid != owner or info.st_mode & (0o077 if private else 0o022):
            raise ValueError()
        return fd
    except BaseException:
        os.close(fd)
        raise


@contextlib.contextmanager
def owned_directory(parent, name, mode, account):
    try:
        os.mkdir(name, mode, dir_fd=parent)
        created = True
    except FileExistsError:
        created = False
    fd = os.open(name, FLAGS, dir_fd=parent)
    try:
        if created:
            os.fchown(fd, account.pw_uid, account.pw_gid)
        yield fd
    finally:
        os.close(fd)


@contextlib.contextmanager
def staging_directory(home, staging_root, controller):
    home_parts = directory_parts(home)
    parts = directory_parts(staging_root)
    home_depth = len(home_parts)
    if len(parts) <= home_depth or parts[:home_depth] != home_parts:
        raise ValueError()
    home_fd = directory(home, controller.pw_uid, False)
    try:
        os.fchmod(home_fd, 0o700)
        with directory_parent(parts[home_depth:-1], controller.pw_uid, start_fd=home_fd) as parent, \
                owned_directory(parent, parts[-1], 0o700, controller) as fd:
            info = os.fstat(fd)
            if info.st_uid != controller.pw_uid or info.st_mode & 0o077:
                raise ValueError()
            yield fd
    finally:
        os.close(home_fd)


def prepare_workspace(workspace, workload):
    parts = directory_parts(workspace)
    with directory_parent(parts[:-1], 0) as parent, \
            owned_directory(parent, parts[-1], 0o755, workload) as fd:
        if os.fstat(fd).st_uid not in (0, workload.pw_uid):
            raise ValueError()


@contextlib.contextmanager
def initialization_lock(state_fd):
    """Keep shared account and directory setup atomic through workspace validation."""
    fd = os.open('bootstrap-lock', os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_CLOEXEC,
                 0o600, dir_fd=state_fd)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0:
            raise ValueError()
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


@contextlib.contextmanager
def attempt_allocation(attempt_fd):
    """Bootstrap takes shared initialization before this short directory lock.
    Abandon takes only this lock and can unlink a queued attempt directory.
    Its retained descriptor then has no links and forbids later allocation.
    """
    fcntl.flock(attempt_fd, fcntl.LOCK_EX)
    try:
        if os.fstat(attempt_fd).st_nlink == 0:
            raise ValueError()
        yield
    finally:
        fcntl.flock(attempt_fd, fcntl.LOCK_UN)


def prepare(home, staging_root, state, workspace, controller_name, workload_name, attempt,
            state_ancestor=None):
    if os.geteuid() != 0 or len(attempt) != 32 or any(c not in '0123456789abcdef' for c in attempt):
        raise ValueError()
    ancestor_owner = 0
    if state_ancestor == 'controller-ancestor':
        ancestor_owner = pwd.getpwnam(controller_name).pw_uid
        if ancestor_owner == 0:
            raise ValueError()
    elif state_ancestor is not None:
        raise ValueError()
    state_fd = directory(state, 0, True, True, ancestor_owner=ancestor_owner)
    attempt_fd = None
    try:
        if state_ancestor is not None and stat.S_IMODE(os.fstat(state_fd).st_mode) != 0o700:
            raise ValueError()
        os.mkdir(attempt, 0o700, dir_fd=state_fd)
        os.fsync(state_fd)
        attempt_fd = os.open(attempt, FLAGS, dir_fd=state_fd)
        with initialization_lock(state_fd):
            with attempt_allocation(attempt_fd):
                pass
            initialize(home, staging_root, workspace, controller_name, workload_name,
                       attempt, attempt_fd)
    finally:
        if attempt_fd is not None:
            os.close(attempt_fd)
        os.close(state_fd)


def initialize(home, staging_root, workspace, controller_name, workload_name, attempt, attempt_fd):
    controller = pwd.getpwnam(controller_name)
    if workload_name == controller_name or workload_name == 'root':
        raise ValueError()
    try:
        workload = pwd.getpwnam(workload_name)
    except KeyError:
        if workload_name != 'sandbox-workload':
            raise ValueError()
        subprocess.run(['/usr/sbin/useradd', '--system', '--user-group', '--no-create-home',
                        '--home-dir', workspace, '--shell', '/usr/sbin/nologin', workload_name],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        workload = pwd.getpwnam(workload_name)
    if workload.pw_uid in (0, controller.pw_uid) or workload.pw_gid in (0, controller.pw_gid):
        raise ValueError()
    if os.getgrouplist(workload_name, workload.pw_gid) != [workload.pw_gid]:
        raise ValueError()
    group = grp.getgrgid(workload.pw_gid)
    if group.gr_name not in (workload_name, 'nogroup') or group.gr_mem:
        raise ValueError()
    if group.gr_name in ('root', 'sudo', 'wheel', 'disk', 'docker', 'lxd', 'incus', 'shadow'):
        raise ValueError()
    if any(account.pw_uid != workload.pw_uid and account.pw_gid == workload.pw_gid
           for account in pwd.getpwall()):
        raise ValueError()
    sudo = subprocess.run(['/usr/bin/sudo', '-n', '-l', '-U', workload_name],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'})
    denied = ('User ' + workload_name + ' is not allowed to run sudo on ').encode('ascii')
    if sudo.returncode not in (0, 1) or not sudo.stdout.startswith(denied) or sudo.stderr:
        raise ValueError()
    with staging_directory(home, staging_root, controller) as stage_fd:
        prepare_workspace(workspace, workload)
        with attempt_allocation(attempt_fd):
            os.mkdir(attempt, 0o700, dir_fd=stage_fd)
            os.chown(attempt, controller.pw_uid, controller.pw_gid, dir_fd=stage_fd,
                     follow_symlinks=False)
            os.fsync(stage_fd)


if __name__ == '__main__':
    try:
        prepare(*sys.argv[1:])
    except BaseException:
        raise SystemExit(49)
