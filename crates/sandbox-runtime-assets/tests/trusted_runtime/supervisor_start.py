"""Run both supervisor modes with ordered release and acknowledgment."""

import base64
import json
import os
import pathlib
import signal
import subprocess
import sys

loader, mode, scenario, workspace, *arguments = sys.argv[1:]
_, state, _, attempt, _, action = arguments
directory = pathlib.Path(state, attempt)
for marker in ('release', 'ack'):
    (directory / marker).write_text(attempt)

INJECT = '''
import errno, os, sys
loader = sys.argv.pop(1)
link = os.link
def fail_child_record(src, dst, **kwargs):
    if dst == 'child.json':
        link(src, 'unpublished-child.json', **kwargs)
        raise OSError(errno.ENOSPC, 'injected child record failure')
    return link(src, dst, **kwargs)
os.link = fail_child_record
exec(compile(loader, '<production-loader>', 'exec'))
'''

python = [sys.executable, '-I', '-S', '-c']
command = [*python, INJECT, loader] if scenario == 'record-failure' else [*python, loader]
detached = mode == 'detached'
result = subprocess.run([*command, *arguments, *(['detached'] if detached else [])],
                        capture_output=True, timeout=10)
if detached:
    assert (result.returncode, result.stdout, result.stderr) == (0, b'', b'')
    attached = subprocess.run([*python, loader, *arguments[:-1], 'attach', '0:10000'],
                              capture_output=True, timeout=10)
    assert attached.returncode == 0, attached.stderr
    frames = [json.loads(line) for line in attached.stdout.splitlines()]
    assert frames[-1]['kind'] == 'end', frames[-1]
    output = b''.join(base64.b64decode(frame['data']) for frame in frames[:-1])
else:
    output = result.stdout

if scenario == 'record-failure':
    child = json.loads((directory / 'unpublished-child.json').read_text())
    try:
        pidfd = os.pidfd_open(child['pid'])
    except ProcessLookupError:
        pass
    else:
        try:
            stat = pathlib.Path('/proc', str(child['pid']), 'stat')
            fields = stat.read_text().rsplit(') ', 1)[1].split()
            if fields[19] == child['start']:
                signal.pidfd_send_signal(pidfd, signal.SIGKILL)
                raise AssertionError('owned child was left behind after child.json failed')
        except (FileNotFoundError, ProcessLookupError):
            pass
        finally:
            os.close(pidfd)
    assert not (directory / 'child.json').exists()

events = [json.loads(line) for line in output.splitlines()]
if scenario == 'workspace':
    assert result.returncode == 0
    assert [event['kind'] for event in events] == ['hello', 'started', 'stdout', 'exited', 'success']
    assert base64.b64decode(events[2]['data']).decode() == workspace + '\n'
else:
    assert [event['kind'] for event in events] == ['hello'], [event['kind'] for event in events]
    assert result.returncode == (0 if detached else 49), result.returncode
assert (directory / 'finished').read_text() == attempt
