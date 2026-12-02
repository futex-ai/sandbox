"""Fill a private tmpfs and verify PTY output still drains during shutdown."""

import fcntl
import json
import os
import subprocess
import sys

loader, storage, workspace, capture_path, *arguments = sys.argv[1:]
supervise, identity = arguments[:7], arguments[7:]
python = ['/usr/bin/python3', '-I', '-S', '-c', loader]
os.mkdir(storage, 0o700)
subprocess.run(['/usr/bin/mount', '-t', 'tmpfs', '-o', 'size=64k,mode=0700',
                'tmpfs', storage], check=True)

reader, writer = os.pipe()
term_bytes = 4 * fcntl.fcntl(reader, fcntl.F_GETPIPE_SZ)
os.close(reader)
os.close(writer)
profile = os.path.join(os.path.dirname(storage), 'transcript-failure-profile')
with open(profile, 'w') as output:
    output.write(f"""exec /usr/bin/python3 -I -S -c '
import os,signal

def stop(_signum, _frame):
    remaining = memoryview(b"t" * {term_bytes})
    while remaining:
        remaining = remaining[os.write(1, remaining):]
    with open("term-output-drained", "w") as marker:
        marker.write(str({term_bytes}))
    while True:
        signal.pause()

signal.signal(signal.SIGTERM, stop)
while True:
    os.write(1, b"x" * 65536)
'
""")
os.chmod(profile, 0o644)
subprocess.run(['/usr/bin/mount', '--bind', profile, '/etc/profile'], check=True)

result = subprocess.run([*python, *supervise],
                        capture_output=True, timeout=10)
assert (result.returncode, result.stdout, result.stderr) == (49, b'', b'')
assert os.statvfs(storage).f_bavail == 0, 'the transcript did not fill the filesystem'
marker = os.path.join(workspace, 'term-output-drained')
assert os.path.exists(marker), 'the workload could not finish its TERM output'
with open(marker) as source:
    assert source.read() == str(term_bytes)

result = subprocess.run([*python, *identity], capture_output=True, timeout=10)
assert (result.returncode, result.stderr) == (0, b'')
state = json.loads(result.stdout)['state']
assert state == 'failed', f'expected failed capture, got {state}'
with open(capture_path) as source:
    assert json.load(source)['state'] == 'pending'
