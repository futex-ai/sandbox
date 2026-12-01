"""Run the restored cleanup action with a terminal and a real bind mount."""

import json
import os
import pwd
import select
import shutil
import signal
import subprocess
import sys
import time

scenario, loader, storage, terminal_id, capture_path, workload_name, process_name, drive, mount, *attempts = sys.argv[1:]
python = ['/usr/bin/python3', '-I', '-S', '-c']
launch = [*python, loader, *attempts[:7]]
restore = [*python, loader, *attempts[7:]]


def bind_drive(source):
    os.mkdir(mount)
    subprocess.run(['/usr/bin/mount', '--bind', source, mount], check=True)


def retry_after_drive_failure(supervisor, helper):
    result = subprocess.run(restore, capture_output=True, timeout=10)
    assert (result.returncode, result.stdout, result.stderr) == (46, b'', b'')
    assert supervisor.poll() == 143, 'drive failure left the terminal supervisor running'
    assert not os.path.lexists(storage)
    assert helper.poll() is None
    assert os.path.isdir(drive)
    os.unlink(mount)

    drive_target = drive + '-target'
    os.rename(drive, drive_target)
    os.symlink(drive_target, drive)
    bind_drive(drive_target)
    return os.path.join(drive_target, 'keep')


def assert_drive_retained_on_helper_check_failure(supervisor, helper):
    pgrep = '/usr/bin/pgrep'
    saved = os.path.join(os.path.dirname(drive), 'pgrep-real')
    wrapper = os.path.join(os.path.dirname(drive), 'pgrep-wrapper')
    shutil.copy2(pgrep, saved)
    with open(wrapper, 'w') as output:
        output.write(f'''#!/usr/bin/python3 -I
import os
import sys
if os.path.basename(sys.argv[0]) == 'pkill':
    os.execv({saved!r}, sys.argv)
sys.exit(2)
''')
    os.chmod(wrapper, 0o700)
    subprocess.run(['/usr/bin/mount', '--bind', wrapper, pgrep], check=True)

    result = subprocess.run(restore, capture_output=True, timeout=10)
    completion = (result.returncode, result.stdout, result.stderr)
    assert completion == (49, b'', b''), completion
    assert supervisor.poll() == 143, 'drive helper check failure left the terminal supervisor running'
    assert not os.path.lexists(storage), 'drive helper check failure left terminal storage behind'
    assert os.path.isdir(drive), 'drive directory was removed before the helper stop check completed'
    assert select.select([helper.stdout], [], [], 10)[0], 'drive helper did not receive TERM'
    assert helper.stdout.read(1) == b'T'


profile = os.path.join(os.path.dirname(drive), 'restored-profile')
with open(profile, 'w') as output:
    output.write("""exec /usr/bin/python3 -I -S -c '
import os,signal
os.write(1,b"restored-ready\\n")
signal.pause()
'
""")
os.chmod(profile, 0o644)
os.mkdir(drive)
sentinel = os.path.join(os.path.dirname(drive), 'keep')
with open(sentinel, 'w') as output:
    output.write('keep')
os.symlink(sentinel, os.path.join(drive, 'keep'))
subprocess.run(['/usr/bin/mount', '--bind', profile, '/etc/profile'], check=True)
if scenario == 'symlink':
    os.symlink(drive, mount)
else:
    bind_drive(drive)
helper = subprocess.Popen(
    [*python, """import os,signal
signal.signal(signal.SIGTERM, lambda *_: os.write(1,b'T'))
os.write(1,b'R')
while True: signal.pause()
""", 'sandbox-' + 'drive-fixture'],
    stdout=subprocess.PIPE,
)
supervisor = subprocess.Popen(launch, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
children = [supervisor, helper]
try:
    assert select.select([helper.stdout], [], [], 10)[0]
    assert helper.stdout.read(1) == b'R'
    socket = os.path.join(storage, terminal_id + '.sock')
    record = os.path.join(storage, terminal_id + '.identity.json')
    transcript = os.path.join(storage, terminal_id + '.log')
    deadline = time.monotonic() + 10
    while True:
        assert supervisor.poll() is None
        if os.path.exists(transcript):
            with open(transcript, 'rb') as source:
                if b'restored-ready\r\n' in source.read():
                    break
        assert time.monotonic() < deadline
        time.sleep(0.01)
    assert os.path.isfile(record)
    assert os.path.exists(socket)
    assert os.path.isfile(capture_path), 'capture outcome was not created before restored cleanup'
    with open(record) as source:
        identity = json.load(source)
    os.unlink(record)
    tag = identity['tag']
    prefix = tag.removesuffix(terminal_id)
    for stale_id, changes in (
        ('00000000-0000-0000-0000-000000000001', {'schema': identity['schema'] + '-unrecognized'}),
        ('00000000-0000-0000-0000-000000000002', {'extra': True}),
    ):
        stale = {**identity, **changes, 'terminal_id': stale_id, 'tag': prefix + stale_id}
        with open(os.path.join(storage, stale_id + '.identity.json'), 'w') as target:
            json.dump(stale, target)
            os.fchmod(target.fileno(), 0o600)
    malformed = os.path.join(storage, '00000000-0000-0000-0000-000000000003.identity.json')
    with open(malformed, 'wb') as target:
        target.write(b'{')
        os.fchmod(target.fileno(), 0o600)

    workload = pwd.getpwnam(workload_name)
    probe_command = [*python, """import ctypes,os,signal,sys
assert ctypes.CDLL(None).prctl(15,sys.argv[1].encode('ascii'),0,0,0) == 0
os.write(1,b'R')
while True: signal.pause()
""", process_name, 'terminal-supervise']
    probes = []
    for probe_tag, credentials in (
        ('other-' + tag, {}),
        (tag + '-extra', {}),
        (tag, dict(user=workload.pw_uid, group=workload.pw_gid, extra_groups=[])),
    ):
        probe = subprocess.Popen([*probe_command, probe_tag], stdout=subprocess.PIPE, **credentials)
        children.append(probe)
        probes.append(probe)
        assert select.select([probe.stdout], [], [], 10)[0]
        assert probe.stdout.read(1) == b'R'

    if scenario == 'pgrep_failure':
        assert_drive_retained_on_helper_check_failure(supervisor, helper)
        sys.exit(0)
    retained_drive_entries = []
    if scenario == 'symlink':
        retained_drive_entries.append(retry_after_drive_failure(supervisor, helper))
    for _ in range(2):
        result = subprocess.run(restore, capture_output=True, timeout=10)
        assert (result.returncode, result.stdout, result.stderr) == (0, b'', b''), result.returncode
        assert supervisor.poll() == 143
        assert all(probe.poll() is None for probe in probes)
        assert not os.path.lexists(storage)
        assert not os.path.lexists(drive)
    assert helper.wait(timeout=10) == -signal.SIGKILL
    assert helper.stdout.read() == b'T'
    assert supervisor.communicate(timeout=10) == (b'', b'')
    assert supervisor.returncode == 143
    assert subprocess.run(['/usr/bin/mountpoint', '-q', '--', mount]).returncode == 32
    with open(sentinel) as source:
        assert source.read() == 'keep'
    for path in retained_drive_entries:
        assert os.readlink(path) == sentinel
finally:
    for child in children:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=10)
