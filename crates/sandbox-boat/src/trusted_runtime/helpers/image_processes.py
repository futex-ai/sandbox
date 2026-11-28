"""Select live workload processes and confirm exit on the original PID descriptors."""

import contextlib
import os
import select
import selectors
import signal
import time

IMAGE_SIGNAL_WAIT = 2


def image_pid_exited(pidfd):
    waiter = select.poll()
    waiter.register(pidfd, select.POLLIN)
    return bool(waiter.poll(0))


def image_process_uids(process):
    with open(process + '/status', 'rb') as status:
        for line in status:
            if line.startswith(b'Uid:'):
                uids = tuple(map(int, line[4:].split()))
                if len(uids) == 4:
                    return uids
                break
    raise ValueError()


def image_processes(matches, held, selected, *, account_uid):
    for name in os.listdir('/proc'):
        if not name.isdecimal():
            continue
        pid = int(name)
        if pid in selected:
            continue
        try:
            pidfd = os.pidfd_open(pid)
        except ProcessLookupError:
            continue
        try:
            process = '/proc/' + name
            if image_pid_exited(pidfd):
                continue
            uids = None if account_uid is None else image_process_uids(process)
            if uids is not None and account_uid not in uids:
                continue
            matched = matches(process)
            if not image_pid_exited(pidfd) and matched:
                held.callback(os.close, pidfd)
                selected[pid] = pidfd, uids
                pidfd = None
        except (FileNotFoundError, ProcessLookupError):
            if not image_pid_exited(pidfd):
                raise
        finally:
            if pidfd is not None:
                os.close(pidfd)


def image_signal_process(pidfd, signum):
    try:
        signal.pidfd_send_signal(pidfd, signum)
    except ProcessLookupError:
        pass


def image_wait_for_exit(pidfds):
    with selectors.DefaultSelector() as waiting:
        for pidfd in pidfds:
            waiting.register(pidfd, selectors.EVENT_READ)
        deadline = time.monotonic() + IMAGE_SIGNAL_WAIT
        while waiting.get_map():
            ready = waiting.select(max(0, deadline - time.monotonic()))
            if not ready:
                return
            for key, _ in ready:
                waiting.unregister(key.fileobj)


def image_stop_processes(matches, *, account_uid):
    with contextlib.ExitStack() as held:
        selected = {}
        for signum in (signal.SIGTERM, signal.SIGKILL):
            selected = {pid: (fd, uids) for pid, (fd, uids) in selected.items()
                        if not image_pid_exited(fd)}
            image_processes(matches, held, selected, account_uid=account_uid)
            if not selected:
                return
            for fd, _ in selected.values():
                image_signal_process(fd, signum)
            image_wait_for_exit(fd for fd, _ in selected.values())
        if any(not image_pid_exited(fd) for fd, _ in selected.values()):
            raise TimeoutError()
        selected.clear()
        image_processes(matches, held, selected, account_uid=account_uid)
        if selected:
            raise TimeoutError()


def image_all_workload_processes(_process):
    return True


def image_broadcast_signal(signum):
    try:
        os.kill(-1, signum)
    except ProcessLookupError:
        pass


def image_stop_workload(workload):
    uid = workload.pw_uid
    for signum in (signal.SIGTERM, signal.SIGKILL):
        image_as_workload(workload, image_broadcast_signal, signum)
        with contextlib.ExitStack() as held:
            selected = {}
            image_processes(image_all_workload_processes, held, selected, account_uid=uid)
            # Linux signal permissions use the target's real and saved UIDs.
            for fd, (real, _, saved, _) in selected.values():
                if uid not in (real, saved):
                    image_signal_process(fd, signum)
            image_wait_for_exit(fd for fd, _ in selected.values())
            if signum == signal.SIGKILL and any(not image_pid_exited(fd)
                                                for fd, _ in selected.values()):
                raise TimeoutError()
    with contextlib.ExitStack() as held:
        selected = {}
        image_processes(image_all_workload_processes, held, selected, account_uid=uid)
        if selected:
            raise TimeoutError()
