"""Check for the exact workspace path in the mount table."""


def require_workspace_mount(workspace):
    encoded = os.fsencode(workspace)
    for line in read_proc('/proc/self/mountinfo', 4 * 1024 * 1024).splitlines():
        mount = re.sub(rb'\\([0-7]{3})', lambda match: bytes([int(match[1], 8)]), line.split()[4])
        if mount == encoded:
            return
    raise ValueError()
