import stat

UNIX_ROW = re.compile(
    rb'(?:0x)?[0-9A-Fa-f]+:[ \t]+(?:[0-9A-Fa-f]+[ \t]+){2}'
    rb'([0-9A-Fa-f]+)[ \t]+([0-9A-Fa-f]+)[ \t]+[0-9A-Fa-f]+[ \t]+([0-9]+)(?: (.*))?'
)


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
    header, *lines, end = read_proc('/proc/net/unix', 4 * 1024 * 1024).split(b'\n')
    if end or header.split()[:7] != [b'Num', b'RefCount', b'Protocol', b'Flags',
                                     b'Type', b'St', b'Inode']:
        raise ValueError()
    seen = set()
    for line in lines:
        row = UNIX_ROW.fullmatch(line)
        if row is None:
            raise ValueError()
        flags, kind, inode, path = row.groups()
        inode = int(inode)
        # The kernel prints newlines in socket names. A second row cannot replace an inode.
        if inode and inode in seen:
            raise ValueError()
        if inode:
            seen.add(inode)
        accepting = int(flags, 16) & 0x10000
        if accepting and not path:
            raise ValueError()
        if path and (accepting or int(kind, 16) == 2):
            yield inode, ('unix', path, None)


def listeners():
    entries = dict(unix_listeners())
    for kind in ('tcp', 'tcp6', 'udp', 'udp6'):
        for inode, entry in ip_listeners(kind):
            if inode in entries:
                raise ValueError()
            entries[inode] = entry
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
                            result[inode].add((sock.st_uid, uids, task))
                        except (FileNotFoundError, ProcessLookupError):
                            continue
                except (FileNotFoundError, ProcessLookupError):
                    continue
        except (FileNotFoundError, ProcessLookupError):
            continue
    return result


def root_executable(owners, executables):
    for sock_uid, uids, task in owners:
        if sock_uid != 0 or uids != (0, 0, 0, 0):
            return False
        try:
            executable = os.readlink(task + '/exe')
        except (FileNotFoundError, ProcessLookupError):
            return False
        if executable not in executables:
            return False
    return True


def is_ssh(owners, kind, port, uid):
    if not kind.startswith('tcp') or port != 22022 or uid != 0:
        return False
    return root_executable(owners, ('/usr/sbin/sshd', '/usr/bin/sshd', '/.agent37/bin/sshd'))


def is_platform_init(owners, kind, location):
    # Agent37's init serves exec on this abstract socket and runs each client as its peer.
    return (kind == 'unix' and location == b'@agent37-init'
            and root_executable(owners, ('/.agent37/bin/agent37-init',)))


def is_terminal_socket(owners, location, state):
    bound = re.fullmatch(rb'/proc/self/fd/([0-9]+)/([^/\0]+)', location)
    if bound is None or any(uid != 0 or uids != (0, 0, 0, 0) for uid, uids, _ in owners):
        return False
    descriptor, name = map(os.fsdecode, bound.groups())
    directory = None
    try:
        directory = open_directory(state + '/terminals', checked_ancestors=True)
        expected = os.fstat(directory)
        if expected.st_uid != 0 or stat.S_IMODE(expected.st_mode) != 0o700:
            return False
        for _, _, task in owners:
            if not os.path.samestat(expected, os.stat(f'{task}/fd/{descriptor}')):
                return False
        leaf = os.stat(name, dir_fd=directory, follow_symlinks=False)
        return leaf.st_uid == 0 and leaf.st_nlink == 1 and stat.S_ISSOCK(leaf.st_mode)
    except (FileNotFoundError, NotADirectoryError, ProcessLookupError):
        return False
    finally:
        if directory is not None:
            os.close(directory)


def guard_listeners(workload, state):
    observed = listeners()
    owners = socket_owners(observed) if observed else {}
    current = listeners()
    if workload is None and observed != current:
        raise ValueError()
    workload_uid = workload.pw_uid if workload is not None else None
    for inode, (kind, location, uid) in current.items():
        if observed.get(inode) != (kind, location, uid) or not owners[inode]:
            raise ValueError()
        if workload_uid is not None and uid in (None, workload_uid) and all(
                sock_uid == workload_uid and uids == (workload_uid,) * 4
                for sock_uid, uids, _ in owners[inode]):
            continue
        if is_ssh(owners[inode], kind, location, uid):
            continue
        if is_platform_init(owners[inode], kind, location):
            continue
        if kind == 'unix' and is_terminal_socket(owners[inode], location, state):
            continue
        raise SystemExit(LISTENER_REFUSED)
