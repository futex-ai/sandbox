"""Remove stored port tokens and check workload access and ownership of the credential."""

import os


def image_port_tokens_entry(state_path, store):
    if os.geteuid() != 0:
        raise PermissionError()
    if store in ('', '.', '..') or '/' in store or '\0' in store:
        raise ValueError()
    with image_directory(state_path, absent=True) as state:
        if state is not None:
            image_require_private(state, 0)
            info = image_entry(state, store)
            if info is not None:
                image_remove_entry(state, store, info)
            os.fsync(state)
            if image_entry(state, store) is not None:
                raise ValueError()
    return '__SANDBOX_IMAGE_PORT_TOKENS_REMOVED__'


def image_check_port_agent(path):
    if os.access(path, os.R_OK):
        raise PermissionError()


def image_port_agent_entry(controller_name, workload_name, path):
    controller = image_controller(controller_name)
    workload = image_workload(controller, workload_name)
    try:
        owner = os.stat(path).st_uid
    except FileNotFoundError:
        owner = None
    if owner == workload.pw_uid:
        raise PermissionError()
    image_as_workload(workload, image_check_port_agent, path)
    return '__SANDBOX_IMAGE_PORT_AGENT_PRIVATE__'
