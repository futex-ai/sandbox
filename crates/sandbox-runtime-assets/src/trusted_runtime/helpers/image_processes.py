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


def image_status_field(process, field):
    with open(process + '/status', 'rb') as status:
        for line in status:
            if line.startswith(field):
                return line[len(field):]
    raise ValueError()


def image_process_uids(process):
    real, effective, saved, filesystem = map(int, image_status_field(process, b'Uid:').split())
    return real, effective, saved, filesystem


def image_parent_pid(pid):
    return int(image_status_field('/proc/' + str(pid), b'PPid:'))


def image_launch_chain(held):
    chain = {}
    child, pid = None, os.getpid()
    while pid:
        pidfd = os.pidfd_open(pid)
        held.callback(os.close, pidfd)
        # Confirm the parent link after opening the candidate's PID descriptor.
        if child is not None and (image_parent_pid(child) != pid or image_pid_exited(chain[child])):
            raise ProcessLookupError()
        if image_pid_exited(pidfd):
            raise ProcessLookupError()
        chain[pid] = pidfd
        child, pid = pid, image_parent_pid(pid)
    return chain


def image_processes(matches, held, selected, launch_chain, *, account_uid):
    for pid, (pidfd, _) in list(selected.items()):
        if image_pid_exited(pidfd):
            del selected[pid]
    added = []
    for name in os.listdir('/proc'):
        if not name.isdecimal():
            continue
        pid = int(name)
        if pid in launch_chain and not image_pid_exited(launch_chain[pid]):
            continue
        if pid in selected and not image_pid_exited(selected[pid][0]):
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
                added.append(pidfd)
                pidfd = None
        except (FileNotFoundError, ProcessLookupError):
            if not image_pid_exited(pidfd):
                raise
        finally:
            if pidfd is not None:
                os.close(pidfd)
    return added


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


def image_stop_processes(matches, *, workload=None):
    uid = None if workload is None else workload.pw_uid
    with contextlib.ExitStack() as held:
        launch_chain = image_launch_chain(held)
        selected = {}
        for signum in (signal.SIGTERM, signal.SIGKILL):
            image_processes(matches, held, selected, launch_chain, account_uid=uid)
            if workload is None and not selected:
                return
            if workload is not None and signum == signal.SIGTERM:
                image_as_workload(workload, image_broadcast_signal, signum)
            for fd, uids in selected.values():
                # Linux signal permissions use the target's real and saved UIDs.
                if signum == signal.SIGKILL or uids is None or uid not in (uids[0], uids[2]):
                    image_signal_process(fd, signum)
            if workload is not None and signum == signal.SIGKILL:
                # Catch descendants created after the per-process selection.
                image_as_workload(workload, image_broadcast_signal, signum)
                for fd in image_processes(matches, held, selected, launch_chain, account_uid=uid):
                    image_signal_process(fd, signum)
            image_wait_for_exit(fd for fd, _ in selected.values())
        if any(not image_pid_exited(fd) for fd, _ in selected.values()):
            raise TimeoutError()
        selected.clear()
        image_processes(matches, held, selected, launch_chain, account_uid=uid)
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
    image_stop_processes(image_all_workload_processes, workload=workload)
