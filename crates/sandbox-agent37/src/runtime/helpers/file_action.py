import base64
import contextlib
import json
import pwd
import subprocess
import sys


@contextlib.contextmanager
def attempt_lock(directory, until):
    try:
        while True:
            try:
                fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if not pause(until):
                    raise TimeoutError()
        if not os.fstat(directory).st_nlink:
            raise ValueError()
        yield directory
    finally:
        os.close(directory)


def check_fence(state, attempt, controller, workload, action):
    try:
        directory = private_directory(state + '/fences', 0)
    except FileNotFoundError:
        return
    try:
        try:
            value = os.readlink(attempt, dir_fd=directory)
        except FileNotFoundError:
            return
    finally:
        os.close(directory)
    if action == 'write':
        raise ValueError()
    if value.startswith('commit:'):
        account = pwd.getpwnam(workload)
        if (account.pw_uid in (0, controller.pw_uid) or account.pw_gid in (0, controller.pw_gid)
                or value.split(':')[2:4] != [str(account.pw_uid), str(account.pw_gid)]):
            raise ValueError()


def file_action(staging, state, controller, workload, attempt, digest, action, budget_ms, loader):
    if os.geteuid() != 0 or action not in ('read', 'assemble', 'write', 'reconcile', 'clean'):
        raise ValueError()
    until = time.monotonic() + int(budget_ms) / 1000
    account = pwd.getpwnam(controller)
    with attempt_lock(state_directory(state, attempt), until) as root:
        with attempt_lock(state_directory(staging, attempt, account.pw_uid), until) as stage:
            if action in ('write', 'reconcile'):
                check_fence(state, attempt, account, workload, action)
            remaining = until - time.monotonic()
            if remaining <= 0:
                raise TimeoutError()
            source = base64.b64decode(loader, validate=True).decode('utf-8')
            result = subprocess.run(
                ['/usr/bin/python3', '-I', '-S', '-c', source,
                 staging, state, controller, attempt, digest, action],
                capture_output=True, cwd='/', env={}, timeout=remaining, pass_fds=(root, stage),
            )
            if result.returncode < 0 or result.stderr or (action != 'read' and result.stdout):
                raise ValueError()
            print(json.dumps({'attempt': attempt, 'action': action, 'code': result.returncode,
                              'output': result.stdout.decode('ascii')}))


if __name__ == '__main__':
    try:
        file_action(*sys.argv[1:])
    except Exception:
        raise SystemExit(49)
