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


def image_processes(uid, matches, held, selected):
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
            if image_pid_exited(pidfd) or uid not in image_process_uids(process):
                continue
            matched = matches(process)
            if not image_pid_exited(pidfd) and matched:
                held.callback(os.close, pidfd)
                selected[pid] = pidfd
                pidfd = None
        except (FileNotFoundError, ProcessLookupError):
            if not image_pid_exited(pidfd):
                raise
        finally:
            if pidfd is not None:
                os.close(pidfd)


def image_signal_and_wait(pidfds, signum):
    with selectors.DefaultSelector() as waiting:
        for pidfd in pidfds:
            try:
                signal.pidfd_send_signal(pidfd, signum)
            except ProcessLookupError:
                continue
            waiting.register(pidfd, selectors.EVENT_READ)
        deadline = time.monotonic() + IMAGE_SIGNAL_WAIT
        while waiting.get_map():
            ready = waiting.select(max(0, deadline - time.monotonic()))
            if not ready:
                return
            for key, _ in ready:
                waiting.unregister(key.fileobj)


def image_stop_processes(uid, matches):
    with contextlib.ExitStack() as held:
        selected = {}
        for signum in (signal.SIGTERM, signal.SIGKILL):
            selected = {pid: fd for pid, fd in selected.items() if not image_pid_exited(fd)}
            image_processes(uid, matches, held, selected)
            if not selected:
                return
            image_signal_and_wait(selected.values(), signum)
        if any(not image_pid_exited(fd) for fd in selected.values()):
            raise TimeoutError()
        selected.clear()
        image_processes(uid, matches, held, selected)
        if selected:
            raise TimeoutError()


def image_all_workload_processes(_process):
    return True


def image_stop_workload(controller_name, workload_name):
    controller = image_controller(controller_name)
    workload = image_workload(controller, workload_name)
    image_stop_processes(workload.pw_uid, image_all_workload_processes)
    return '__SANDBOX_IMAGE_WORKLOAD_STOPPED__'
