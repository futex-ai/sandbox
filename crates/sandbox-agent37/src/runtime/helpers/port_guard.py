# Check ownership of the requested TCP port before the full listener guard.

import sys

PORT_REFUSED = 65


def tcp_listeners_on(port):
    return {
        inode: entry
        for kind in ('tcp', 'tcp6')
        for inode, entry in ip_listeners(kind)
        if entry[1] == port
    }


def guard_listeners_without_workload():
    observed = listeners()
    owners = socket_owners(observed) if observed else {}
    if observed != listeners() or any(not rows for rows in owners.values()):
        raise ValueError()
    for inode, (kind, location, uid) in observed.items():
        if kind == 'unix' and not location.startswith(b'@'):
            continue
        if not is_ssh(owners[inode], kind, location, uid):
            raise SystemExit(LISTENER_REFUSED)


def port_guard(controller_name, workload_name, port_text):
    if os.getresuid() != (0, 0, 0) or not re.fullmatch(r'[1-9][0-9]{0,4}', port_text):
        raise ValueError()
    port = int(port_text)
    if port > 65535:
        raise ValueError()

    controller = pwd.getpwnam(controller_name)
    try:
        workload = pwd.getpwnam(workload_name)
    except KeyError:
        workload = None
    if workload is not None:
        uid = workload.pw_uid
        if uid in (0, controller.pw_uid) or any(
                row.pw_uid == uid and row.pw_name != workload_name for row in pwd.getpwall()):
            raise SystemExit(PRIVILEGES_REFUSED)

    observed = tcp_listeners_on(port)
    owners = socket_owners(observed) if observed else {}
    if observed != tcp_listeners_on(port) or any(not rows for rows in owners.values()):
        raise ValueError()
    for inode, (_, _, table_uid) in observed.items():
        if workload is None or table_uid != workload.pw_uid:
            raise SystemExit(PORT_REFUSED)
        if any(socket_uid != table_uid or uids != (table_uid,) * 4
               for socket_uid, uids, _ in owners[inode]):
            raise SystemExit(PORT_REFUSED)

    if workload is None:
        guard_listeners_without_workload()
    else:
        guard_listeners(workload)


if __name__ == '__main__':
    try:
        port_guard(*sys.argv[1:])
    except Exception:
        raise SystemExit(SELF_CHECK_FAILED)
