"""Scrub inherited workload helpers, drive state, and credential locations."""

import contextlib
import os
import stat
import subprocess

IMAGE_CREDENTIAL_VARS = {
    b'GIT_ASKPASS', b'SSH_ASKPASS', b'SSH_AUTH_SOCK',
    b'AWS_ACCESS_KEY_ID', b'GOOGLE_APPLICATION_CREDENTIALS',
}
IMAGE_CREDENTIAL_FILES = ('.git-credentials', '.netrc', '.ssh/id_rsa')
IMAGE_DRIVE_PREFIX = b'sandbox-drive-'


def image_comm(process):
    with open(process + '/comm', 'rb') as name:
        return name.read().removesuffix(b'\n')


def image_drive_helper(process):
    if image_comm(process).startswith(IMAGE_DRIVE_PREFIX):
        return True
    with open(process + '/cmdline', 'rb') as argv:
        return IMAGE_DRIVE_PREFIX in argv.read()


def image_mount_command(program, *args):
    return subprocess.run([program, *args], stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                          env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'},
                          timeout=2).returncode


def image_unmount(path, controller_uid):
    parent, name = os.path.split(path)
    try:
        with image_directory(parent) as directory:
            info = image_entry(directory, name)
            if info is None:
                return
            owner = os.fstat(directory)
            if (owner.st_uid not in (0, controller_uid) or owner.st_mode & 0o022
                    or not stat.S_ISDIR(info.st_mode)):
                raise ValueError()
    except FileNotFoundError:
        return
    mounted = image_mount_command('/usr/bin/mountpoint', '-q', '--', path)
    if mounted == 32:
        return
    if mounted != 0:
        raise ValueError()
    try:
        unmounted = image_mount_command('/usr/bin/fusermount3', '-u', path)
    except (FileNotFoundError, subprocess.TimeoutExpired):
        unmounted = 1
    if unmounted != 0 and image_mount_command('/usr/bin/umount', '-l', '--', path) != 0:
        raise ValueError()
    if image_mount_command('/usr/bin/mountpoint', '-q', '--', path) != 32:
        raise ValueError()


def image_remove_drive(path):
    parent, name = os.path.split(path)
    with image_directory(parent) as directory:
        info = image_entry(directory, name)
        if info is not None:
            image_remove_entry(directory, name, info)


def image_workload_files(workload, temporary_dirs):
    for path in temporary_dirs:
        with image_directory(path) as directory:
            for name in os.listdir(directory):
                info = image_entry(directory, name)
                if info is not None and info.st_uid == workload.pw_uid:
                    image_remove_entry(directory, name, info)
    for name in IMAGE_CREDENTIAL_FILES:
        path = os.path.join(workload.pw_dir, name)
        parent, leaf = os.path.split(path)
        try:
            with image_directory(parent) as directory:
                if image_entry(directory, leaf) is not None:
                    raise ValueError()
        except FileNotFoundError:
            pass


def image_scrub_workload_files(workload, temporary_dirs):
    child = os.fork()
    if child == 0:
        try:
            image_handoff(workload)
            image_workload_files(workload, temporary_dirs)
        except BaseException:
            os._exit(49)
        os._exit(0)
    _, status = os.waitpid(child, 0)
    if not os.WIFEXITED(status) or os.WEXITSTATUS(status) != 0:
        raise ValueError()


def image_credential_environment(process):
    with open(process + '/environ', 'rb') as environment:
        return any(entry.partition(b'=')[0] in IMAGE_CREDENTIAL_VARS
                   for entry in environment.read().split(b'\0'))


def image_scrub(controller, workload, names, drive_mount='/drives/me',
                drive_directory='/tmp/sandbox-drive', temporary_dirs=('/tmp', '/var/tmp')):
    process_names = {name.encode('ascii') for name in names}
    image_stop_processes(workload.pw_uid, lambda process: image_comm(process) in process_names)
    image_unmount(drive_mount, controller.pw_uid)
    image_stop_processes(workload.pw_uid, image_drive_helper)
    image_remove_drive(drive_directory)
    image_scrub_workload_files(workload, temporary_dirs)
    with contextlib.ExitStack() as held:
        credentials = {}
        image_processes(workload.pw_uid, image_credential_environment, held, credentials)
        if credentials:
            raise ValueError()
    return '__SANDBOX_IMAGE_SCRUBBED__'


def image_scrub_entry(controller_name, workload_name, helper_name, agent_name):
    controller = image_controller(controller_name)
    workload = image_workload(controller, workload_name)
    return image_scrub(controller, workload, (helper_name, agent_name))
