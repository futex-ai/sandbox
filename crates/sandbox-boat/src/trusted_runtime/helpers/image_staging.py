"""Discard only staging with a trusted process-completion record."""

import contextlib
import os
import re
import stat

IMAGE_ATTEMPT_ID = re.compile(r'[0-9a-f]{32}\Z')
IMAGE_WRITE_TEMPORARY = re.compile(r'\.write_[0-9a-f]{32}\Z')


def image_require_private(directory, uid):
    info = os.fstat(directory)
    if info.st_uid != uid or stat.S_IMODE(info.st_mode) & 0o077:
        raise ValueError()


@contextlib.contextmanager
def image_staging_directory(parent, name, uid):
    try:
        directory = os.open(name, IMAGE_DIR_FLAGS, dir_fd=parent)
    except FileNotFoundError:
        yield None
        return
    try:
        image_require_private(directory, uid)
        yield directory
    finally:
        os.close(directory)


def image_finished(directory, attempt):
    """Older runtimes may have left a partial completion marker."""
    try:
        marker = os.open('finished', IMAGE_FILE_FLAGS, dir_fd=directory)
    except FileNotFoundError:
        return False
    with os.fdopen(marker, 'rb') as source:
        info = os.fstat(source.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0
                or stat.S_IMODE(info.st_mode) != 0o600):
            raise ValueError()
        value = source.read(len(attempt) + 1)
    expected = attempt.encode('ascii')
    if not expected.startswith(value):
        raise ValueError()
    return value == expected


def image_remove_staging_directory(parent, name, directory, uid):
    for entry in os.listdir(directory):
        info = image_entry(directory, entry)
        if info is not None:
            # A crash before fchown can leave a root-owned temporary in the upload directory.
            root_temporary = info.st_uid == 0 and IMAGE_WRITE_TEMPORARY.fullmatch(entry)
            if not stat.S_ISREG(info.st_mode) or (info.st_uid != uid and not root_temporary):
                raise ValueError()
            try:
                image_require_entry(directory, entry, info)
                os.unlink(entry, dir_fd=directory)
            except FileNotFoundError:
                pass
    os.fsync(directory)
    try:
        image_require_entry(parent, name, os.fstat(directory))
        os.rmdir(name, dir_fd=parent)
    except FileNotFoundError:
        pass
    os.fsync(parent)


def image_remove_completed_staging(stage_path, state_path, controller_uid):
    with image_directory(state_path, absent=True) as state, \
            image_directory(stage_path, absent=True) as stage:
        if state is not None:
            image_require_private(state, 0)
            if stage is not None:
                image_require_private(stage, controller_uid)
            with image_staging_directory(state, 'fences', 0) as fences:
                for attempt in os.listdir(state):
                    if not IMAGE_ATTEMPT_ID.fullmatch(attempt):
                        continue
                    if fences is not None and image_entry(fences, attempt) is not None:
                        continue
                    with image_staging_directory(state, attempt, 0) as directory:
                        if directory is None or not image_finished(directory, attempt):
                            continue
                        if stage is not None:
                            with image_staging_directory(stage, attempt, controller_uid) as upload:
                                if upload is not None:
                                    image_remove_staging_directory(stage, attempt, upload,
                                                                   controller_uid)
                        image_remove_staging_directory(state, attempt, directory, 0)
    return '__SANDBOX_IMAGE_STAGING_CLEANED__'


def image_staging_entry(controller_name):
    controller = image_controller(controller_name)
    stage = os.path.join(controller.pw_dir, '.sandbox-boat')
    return image_remove_completed_staging(stage, '/var/lib/sandbox-boat', controller.pw_uid)
