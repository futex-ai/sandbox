"""Exercise the staged resize process source with independent sandbox clocks."""

import select


def stage_resize(root, controller, workload, args):
    home, state, workspace = [root / part for part in ('home', 'state', 'workspace')]
    home.mkdir(mode=0o700)
    os.chown(home, controller.pw_uid, controller.pw_gid)
    stage = home / '.private'
    result = run(PINNED_BOOTSTRAP, home, stage, state, workspace,
                 controller.pw_name, workload.pw_name, ID)
    assert result == (0, b'', b'')
    sources = {
        'common': PINNED_COMMON, 'process': PINNED_PROCESS + '\n' + RESIZE_PROCESS,
        'files': PINNED_FILES,
    }
    boot_id = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
    bundle = json.dumps({
        'version': 1, 'attempt': ID, 'workspace': str(workspace),
        'workload_user': workload.pw_name,
        'resize_cutoff': {'boot_id': boot_id, 'boot_nanoseconds': 5_000_000_000},
        'sources': {key: base64.b64encode(src.encode()).decode() for key, src in sources.items()},
        'manifest': {
            'operation': 'process', 'command': PYTHON[0],
            'args': [*PYTHON[1:], WORKLOAD_EXEC, str(workspace), *args],
            'cwd': '/', 'envs': {}, 'timeout_ms': 10_000,
        },
    }).encode()
    digest = hashlib.sha256(bundle).hexdigest()
    assert run(CHUNK, stage / ID, 0, len(bundle), digest,
               base64.b64encode(bundle).decode(), user=controller) == (0, b'', b'')
    return (str(stage), str(state), controller.pw_name, ID, digest)


def clock_source(clock, function, value):
    return f"""
import os, subprocess, time
time.{function} = lambda *args: {value} if os.path.exists({str(clock)!r}) else 0
"""


def late_resize_release(root, controller, workload):
    args = stage_resize(root, controller, workload,
                        [*PYTHON, "open('workload-started', 'x').close()"])
    cutoff = root / 'launch-cutoff'
    source = clock_source(cutoff, 'clock_gettime_ns', 5_000_000_000) + PINNED_LOADER
    with managed_actor(source, *args, 'supervise') as process:
        assert json.loads(process.stdout.readline())['kind'] == 'hello'
        cutoff.touch()
        assert run(PINNED_LOADER, *args, 'release') == (0, b'', b'')
        assert run(PINNED_LOADER, *args, 'ack') == (0, b'', b'')
        frames, _ = process.communicate(timeout=10)
        assert not (root / 'workspace' / 'workload-started').exists(), (
            'workload started after the sandbox launch cutoff', frames)
        assert process.returncode == 49


def resize_runner_timeout(root, controller, workload):
    runner_cutoff = root / 'runner-cutoff'
    helper_cutoff = root / 'helper-cutoff'
    loader_source = clock_source(runner_cutoff, 'monotonic', 11) + PINNED_LOADER
    resize_source = clock_source(helper_cutoff, 'monotonic', 2) + RESIZE_SUPERVISOR
    helper = "import os,signal; os.write(1, str(os.getpid()).encode()); signal.pause()"
    args = stage_resize(root, controller, workload,
                        [*PYTHON, resize_source, '1000', *PYTHON, helper])
    loader_source = clock_source(root / 'unused', 'clock_gettime_ns', 0) + loader_source
    with managed_actor(loader_source, *args, 'supervise') as process:
        assert json.loads(process.stdout.readline())['kind'] == 'hello'
        assert run(PINNED_LOADER, *args, 'release') == (0, b'', b'')
        started = json.loads(process.stdout.readline())
        output = json.loads(process.stdout.readline())
        assert (started['kind'], output['kind']) == ('started', 'stdout')
        helper_pid = int(base64.b64decode(output['data']))
        supervisor_fd = os.pidfd_open(started['pid'], 0)
        helper_fd = os.pidfd_open(helper_pid, 0)
        try:
            runner_cutoff.touch()
            process.communicate(timeout=10)
            assert process.returncode == 49
            poll = select.poll()
            poll.register(supervisor_fd, select.POLLIN)
            assert poll.poll(0) == [], 'the runner killed the resize supervisor at its timeout'
            helper_cutoff.touch()
            poll.unregister(supervisor_fd)
            poll.register(helper_fd, select.POLLIN)
            assert any(fd == helper_fd and event & select.POLLIN for fd, event in poll.poll(10_000)), (
                'resize helper did not exit')
        finally:
            os.close(supervisor_fd)
            os.close(helper_fd)


