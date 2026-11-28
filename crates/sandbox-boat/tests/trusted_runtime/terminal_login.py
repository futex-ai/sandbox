"""Bind a test login profile inside the fixture's mount namespace."""

import os
import subprocess
import sys

profile, loader, *arguments = sys.argv[1:]
subprocess.run(['/usr/bin/mount', '--bind', profile, '/etc/profile'], check=True)
probes = {'ASCII_TOKEN': 'test-placeholder', 'SUDO_FIXTURE': 'test-placeholder',
          'SUDO_COMMAND': 'test-placeholder', 'SUDO_USER': 'test-placeholder',
          'SUDO_UID': '12345', 'SUDO_GID': '12345'}
os.execve('/usr/bin/python3', ['/usr/bin/python3', '-I', '-S', '-c', loader, *arguments], probes)
