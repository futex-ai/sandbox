"""Restored terminal and drive cleanup."""

DRIVE_HELPER_PATTERN = '[s]andbox-drive-'


@contextlib.contextmanager
def terminal_cleanup_target(path):
    try:
        parent, name = terminal_path_parent(path)
    except FileNotFoundError:
        yield None, None, None
        return
    try:
        yield parent, name, terminal_entry(parent, name)
    finally:
        os.close(parent)


def terminal_cleanup_command(program, *args):
    return subprocess.run([program, *args], stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL, timeout=2).returncode


def terminal_unmount_drive(path):
    with terminal_cleanup_target(path) as (parent, _, info):
        if info is None:
            return
        if not stat.S_ISDIR(info.st_mode) or (os.fstat(parent).st_mode & 0o022 and info.st_uid != 0):
            raise ValueError()
        mounted = terminal_cleanup_command('/usr/bin/mountpoint', '-q', '--', path)
        if mounted == 32:
            return
        if mounted != 0:
            raise ValueError()
        try:
            unmounted = terminal_cleanup_command('/usr/bin/fusermount3', '-u', path)
        except (FileNotFoundError, subprocess.TimeoutExpired):
            unmounted = 1
        if unmounted != 0 and terminal_cleanup_command('/usr/bin/umount', '-l', '--', path) != 0:
            raise ValueError()


def terminal_drive_processes(program, *args):
    code = terminal_cleanup_command(program, *args, '-f', '--', DRIVE_HELPER_PATTERN)
    if code not in (0, 1):
        raise ValueError()
    return code == 0


def terminal_stop_drive_helpers():
    for signum in ('-TERM', '-KILL'):
        terminal_drive_processes('/usr/bin/pkill', signum)
        for _ in range(20):
            if not terminal_drive_processes('/usr/bin/pgrep'):
                return
            time.sleep(0.1)
    if terminal_drive_processes('/usr/bin/pgrep'):
        raise TimeoutError()


def terminal_remove_drive(path):
    try:
        parent, name = terminal_path_parent(path)
    except FileNotFoundError:
        return
    try:
        try:
            info = os.stat(name, dir_fd=parent, follow_symlinks=False)
        except FileNotFoundError:
            return
        terminal_remove_entry(parent, name, info)
        os.fsync(parent)
    finally:
        os.close(parent)


def terminal_restore_cleanup():
    prefix = terminal_tag_prefix().encode('ascii')
    with terminal_storage(manifest['storage'], exclusive=True, absent=True) as storage, \
            contextlib.ExitStack() as selected:
        parent, name, directory = storage
        pidfds = []
        for pid in terminal_pids():
            tag = terminal_process_tag(pid)
            if tag is None or not tag.startswith(prefix):
                continue
            try:
                terminal_uuid(tag[len(prefix):].decode('ascii'))
            except ValueError:
                continue
            try:
                pidfd = os.pidfd_open(pid)
            except ProcessLookupError:
                continue
            selected.callback(os.close, pidfd)
            # Check liveness after the /proc reads to rule out PID reuse during validation.
            if terminal_process_tag(pid) == tag and not terminal_pid_exited(pidfd):
                pidfds.append(pidfd)
        terminal_stop_supervisors(pidfds)
        if directory is not None:
            terminal_remove_entry(parent, name, os.fstat(directory))
            os.fsync(parent)
        terminal_unmount_drive(manifest['drive_mount'])
        terminal_stop_drive_helpers()
        terminal_remove_drive(manifest['drive_directory'])
