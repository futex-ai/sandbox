"""Measure the retained root filesystem and mounted Agent37 data disk."""


def image_measure_retained(root, workspace):
    if (os.geteuid() != 0 or not workspace.startswith(root.rstrip('/') + '/')
            or workspace == root):
        raise ValueError()
    with image_directory(workspace), image_directory(root) as root_directory:
        root_device = os.fstat(root_directory).st_dev
        path = workspace
        while path != root:
            with image_directory(path) as directory:
                if os.fstat(directory).st_dev != root_device:
                    break
            path = os.path.dirname(path)
        require_workspace_mount(workspace)
        if path == root:
            return image_measure(root)
        total = image_filesystem_size(root) + image_filesystem_size(workspace)
        if total == 0:
            raise ValueError()
        return IMAGE_SIZE_PREFIX + str(total)


def image_filesystem_size(path):
    # A filesystem can have zero apparent bytes even when the full image is nonempty.
    result = subprocess.run(
        ['/usr/bin/du', '-sbx', '--', path],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'},
    )
    total, separator, name = result.stdout.partition(b'\t')
    if (result.returncode != 0 or result.stderr or not separator
            or name != os.fsencode(path) + b'\n' or not total.isdigit()
            or (len(total) > 1 and total.startswith(b'0'))):
        raise ValueError()
    return int(total)
