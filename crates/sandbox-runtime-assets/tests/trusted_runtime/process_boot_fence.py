"""Exercise cleanup against a stale boot record with a live matching PID."""

import json
import os
import pathlib
import pwd
import select
import subprocess
import sys

override, loader, workload, staging, state, controller, attempt, digest, _ = sys.argv[1:]
os.umask(0o077)
account = pwd.getpwnam(workload)
state_path = pathlib.Path(state, attempt)
boot_id = pathlib.Path('/proc/sys/kernel/random/boot_id').read_text().strip()


def handoff():
    os.setgroups([])
    os.setgid(account.pw_gid)
    os.setuid(account.pw_uid)


def start_tick(pid):
    path = pathlib.Path('/proc', str(pid), 'stat')
    return path.read_text().rsplit(') ', 1)[1].split()[19]


def run_helper(action, boot_source=''):
    return subprocess.run(
        [sys.executable, '-I', '-S', '-c', override, loader, str(boot_source), '',
         staging, state, controller, attempt, digest, action],
        capture_output=True, timeout=10,
    )


def confirm_alive(child):
    child.stdin.write(b'x')
    child.stdin.flush()
    assert select.select([child.stdout], [], [], 10)[0], 'workload did not answer'
    assert child.stdout.read(1) == b'x'


echo = 'import os\nwhile data := os.read(0, 1): os.write(1, data)'
with subprocess.Popen([sys.executable, '-I', '-S', '-c', echo],
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                      preexec_fn=handoff, start_new_session=True) as child:
    confirm_alive(child)
    identity = {'attempt': attempt, 'pid': child.pid, 'start': start_tick(child.pid),
                'supervisor': os.getpid(), 'supervisor_start': start_tick(os.getpid()),
                'boot_id': boot_id}
    (state_path / 'child.json').write_text(json.dumps(identity))
    (state_path / 'claimed').write_text(attempt)

    other_boot = state_path / 'another-boot'
    other_boot.write_text('00000000-0000-0000-0000-000000000000\n')
    assert boot_id != other_boot.read_text().strip()
    stale = run_helper('terminate', other_boot)
    assert stale.returncode == 0, ('stale boot terminate', stale.returncode, stale.stderr)
    confirm_alive(child)

    cancel = state_path / 'cancel'
    assert cancel.read_text() == attempt
    cancel.unlink()
    unreadable = run_helper('terminate', state_path / 'missing-boot-source')
    assert unreadable.returncode == 44, (
        'unreadable boot terminate', unreadable.returncode, unreadable.stderr,
    )
    confirm_alive(child)
    assert cancel.read_text() == attempt

    clean = run_helper('clean')
    assert clean.returncode == 0, ('clean', clean.returncode, clean.stderr)
    assert not state_path.exists()
    assert not pathlib.Path(staging, attempt).exists()
    confirm_alive(child)
