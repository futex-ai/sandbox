import stat


def ip_listeners(kind):
    lines = read_proc('/proc/net/' + kind, 4 * 1024 * 1024).splitlines()
    if not lines or not lines[0].split()[:4] in (
            [b'sl', b'local_address', b'rem_address', b'st'],
            [b'sl', b'local_address', b'rem_address', b'state'],
            [b'sl', b'local_address', b'remote_address', b'st']):
        raise ValueError()
    for line in lines[1:]:
        fields = line.split()
        port = int(fields[1].split(b':')[1], 16)
        if not port or (kind.startswith('tcp') and fields[3] != b'0A'):
            continue
        if kind.startswith('udp') and int(fields[2].replace(b':', b''), 16):
            continue
        yield int(fields[9]), (kind, port, int(fields[7]))


def unix_listeners():
    lines = read_proc('/proc/net/unix', 4 * 1024 * 1024).split(b'\n')
    if not lines or lines[0].split()[:7] != [b'Num', b'RefCount', b'Protocol', b'Flags',
                                            b'Type', b'St', b'Inode']:
        raise ValueError()
    for line in lines[1:]:
        if not line:
            continue
        fields = line.split(None, 7)
        if len(fields) < 7:
            raise ValueError()
        flags, kind = int(fields[3], 16), int(fields[4], 16)
        if len(fields) == 8 and (flags & 0x10000 or kind == 2):
            yield int(fields[6]), ('unix', fields[7], None)


def listeners():
    entries = dict(unix_listeners())
    for kind in ('tcp', 'tcp6', 'udp', 'udp6'):
        entries.update(ip_listeners(kind))
    if 0 in entries:
        raise ValueError()
    return entries


def socket_owners(inodes):
    result = {inode: set() for inode in inodes}
    for pid in os.listdir('/proc'):
        if not pid.isdecimal():
            continue
        try:
            for tid in os.listdir(f'/proc/{pid}/task'):
                task = f'/proc/{pid}/task/{tid}'
                try:
                    for fd in os.listdir(task + '/fd'):
                        path = task + '/fd/' + fd
                        try:
                            link = os.readlink(path)
                            if not link.startswith('socket:[') or not link.endswith(']'):
                                continue
                            inode = int(link[8:-1])
                            if inode not in result:
                                continue
                            sock = os.stat(path)
                            if (sock.st_ino != inode or not stat.S_ISSOCK(sock.st_mode)):
                                continue
                            uids = proc_uids(tid)
                            result[inode].add((sock.st_uid, uids, int(pid)))
                        except (FileNotFoundError, ProcessLookupError):
                            continue
                except (FileNotFoundError, ProcessLookupError):
                    continue
        except (FileNotFoundError, ProcessLookupError):
            continue
    return result


def is_ssh(owners, kind, port, uid):
    if not kind.startswith('tcp') or port != 22022 or uid != 0:
        return False
    for sock_uid, uids, pid in owners:
        if sock_uid != 0 or uids != (0, 0, 0, 0):
            return False
        try:
            executable = os.readlink(f'/proc/{pid}/exe')
        except (FileNotFoundError, ProcessLookupError):
            return False
        if executable not in ('/usr/sbin/sshd', '/usr/bin/sshd'):
            return False
    return True


def may_connect(path):
    if not path.startswith(b'/'):
        return True
    try:
        mode = os.stat(path).st_mode
    except OSError as error:
        if error.errno in (errno.EACCES, errno.ENOENT, errno.ENOTDIR):
            return False
        raise
    return stat.S_ISSOCK(mode) and os.access(path, os.W_OK)


def guard_listeners(workload):
    observed = listeners()
    if not observed:
        return
    owners = socket_owners(observed)
    current = listeners()
    for inode, (kind, location, uid) in current.items():
        if observed.get(inode) != (kind, location, uid) or not owners[inode]:
            raise ValueError()
        owned = all(sock_uid == workload.pw_uid and all(u == workload.pw_uid for u in uids)
                    for sock_uid, uids, _ in owners[inode])
        if owned and (uid is None or uid == workload.pw_uid):
            continue
        if is_ssh(owners[inode], kind, location, uid):
            continue
        if kind == 'unix' and not unix_reachable(workload, location):
            continue
        raise SystemExit(LISTENER_REFUSED)


def unix_reachable(workload, location):
    if location.startswith(b'/'):
        try:
            if os.stat(location).st_nlink > 1:
                return True
        except (FileNotFoundError, NotADirectoryError):
            pass
    return as_workload(workload, lambda: may_connect(location))
