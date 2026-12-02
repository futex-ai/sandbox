"""Check terminal tools and probe the login shell as the workload account."""

import contextlib
import signal
import stat
import sys
import time

SHELL_PROBE_TIMEOUT = 1.0


def probe_terminal_shell(path, workload):
    account = pwd.getpwnam(workload)
    if account.pw_uid == 0 or account.pw_gid == 0:
        raise ValueError()
    until = time.monotonic() + SHELL_PROBE_TIMEOUT
    pid = os.fork()
    if pid == 0:
        try:
            become_workload(account)
            os.chdir('/')
            null = os.open('/dev/null', os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC)
            for stream in (0, 1, 2):
                os.dup2(null, stream)
            if null > 2:
                os.close(null)
            else:
                os.set_inheritable(null, True)
            os.execve(path, [path, '--noprofile', '--norc', '-c', ':'], {})
        except BaseException:
            os._exit(1)

    while True:
        child, status = os.waitpid(pid, os.WNOHANG)
        if child:
            if not os.WIFEXITED(status) or os.WEXITSTATUS(status) != 0:
                raise ValueError()
            return
        remaining = until - time.monotonic()
        if remaining <= 0:
            with contextlib.suppress(ProcessLookupError):
                os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
            raise TimeoutError()
        time.sleep(min(0.01, remaining))


def check_terminal_tools(workload, *paths):
    if not paths:
        raise ValueError()
    first_code = 90 if workload else 91
    for code, path in enumerate(paths, first_code):
        try:
            if not os.path.isabs(path):
                raise ValueError()
            info = os.stat(path)
            if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0
                    or not info.st_mode & 0o111 or info.st_mode & 0o022):
                raise ValueError()
            if workload:
                probe_terminal_shell(path, workload)
        except (KeyError, OSError, ValueError):
            raise SystemExit(code) from None


try:
    check_terminal_tools(*sys.argv[1:])
except Exception:
    raise SystemExit(1) from None
