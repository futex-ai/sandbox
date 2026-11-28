"""Bind a test login profile inside the fixture's mount namespace."""

import os
import subprocess
import sys

profile, loader, *arguments = sys.argv[1:]
subprocess.run(['/usr/bin/mount', '--bind', profile, '/etc/profile'], check=True)
os.execve('/usr/bin/python3', ['/usr/bin/python3', '-I', '-S', '-c', loader, *arguments], {})
