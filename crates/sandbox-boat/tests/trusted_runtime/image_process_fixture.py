"""Real-UID process, mount, and credential probes in private Linux namespaces."""

import contextlib
import ctypes
import select
import signal

PTRACE_CONT = 7
PTRACE_SETOPTIONS = 0x4200
PTRACE_GETEVENTMSG = 0x4201
PTRACE_EVENT_EXIT = 6
PTRACE_O_TRACEEXIT = 0x40
PTRACE_O_EXITKILL = 0x100000
libc = ctypes.CDLL(None, use_errno=True)

PROBE = """
import ctypes, os, signal, sys
libc = ctypes.CDLL(None, use_errno=True)
assert libc.prctl(15, sys.argv[1].encode('ascii'), 0, 0, 0) == 0
if sys.argv[2] == 'trace':
    assert libc.ptrace(0, 0, None, None) == 0
    os.kill(os.getpid(), signal.SIGSTOP)
if sys.argv[2] != 'term':
    signal.signal(signal.SIGTERM, lambda *_: os.write(1, b'T'))
os.write(1, b'R')
while True:
    signal.pause()
"""

SCRUB = """
from types import SimpleNamespace

def image_fixture_scrub(controller_name, workload_name, home, mount, drive, tmp, var_tmp, *names):
    controller = image_controller(controller_name)
    account = image_workload(controller, workload_name)
    workload = SimpleNamespace(pw_uid=account.pw_uid, pw_gid=account.pw_gid, pw_dir=home)
    return image_scrub(controller, workload, names, mount, drive, (tmp, var_tmp))
"""


def ptrace(request, pid, data=None):
    if libc.ptrace(request, pid, None, data) == -1:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code))


@contextlib.contextmanager
def probe(account, name, mode='ignore', tag='', env=None):
    identity = {} if account is None else {
        'user': account.pw_uid, 'group': account.pw_gid, 'extra_groups': [],
    }
    trace = mode == 'trace'
    child = subprocess.Popen([*python, PROBE, name, mode, tag], stdout=subprocess.PIPE,
                             stdin=subprocess.DEVNULL, env=env or {}, **identity)
    try:
        if trace:
            _, status = os.waitpid(child.pid, 0)
            assert os.WIFSTOPPED(status)
            ptrace(PTRACE_SETOPTIONS, child.pid,
                   ctypes.c_void_p(PTRACE_O_TRACEEXIT | PTRACE_O_EXITKILL))
            ptrace(PTRACE_CONT, child.pid)
        assert select.select([child.stdout], [], [], 10)[0]
        assert child.stdout.read(1) == b'R'
        yield child
    finally:
        if trace and child.returncode is None:
            try:
                os.kill(child.pid, signal.SIGKILL)
                ptrace(PTRACE_CONT, child.pid)
            except ProcessLookupError:
                pass
            while True:
                _, status = os.waitpid(child.pid, 0)
                if not os.WIFSTOPPED(status):
                    child.returncode = os.waitstatus_to_exitcode(status)
                    break
                ptrace(PTRACE_CONT, child.pid)
        if child.poll() is None:
            child.kill()
            child.wait(timeout=10)
        child.stdout.close()


def scrub_paths():
    mount, drive, tmp, var_tmp = (base / name for name in ('mount', 'drive', 'tmp', 'var-tmp'))
    for directory in (tmp, var_tmp):
        directory.mkdir()
        directory.chmod(0o1777)
    return make_workload_home(), mount, drive, tmp, var_tmp


def scrub_command(paths):
    return image_helper_command('image_fixture_scrub', controller_name, workload_name, *paths,
                                'image-one', 'image-two', extra=SCRUB)


def scrub(paths):
    return subprocess.run(scrub_command(paths), capture_output=True, timeout=10)


def scrub_helpers():
    paths = scrub_paths()
    _, mount, drive, tmp, var_tmp = paths
    drive.mkdir()
    mount.mkdir()
    keep = base / 'keep'
    keep.write_bytes(b'keep')
    (drive / 'link').symlink_to(keep)
    bind(drive, mount)
    make_file(tmp / '.hidden-workload', b'workload', workload)
    make_file(var_tmp / 'ordinary-workload', b'workload', workload)
    make_file(tmp / 'controller-private', b'controller', controller)
    with probe(workload, 'image-one') as first, \
            probe(workload, 'image-two', 'term') as second, \
            probe(workload, 'drive-fixture', 'term', 'sandbox-drive-image') as drive_helper, \
            probe(controller, 'image-one') as controller_process, \
            probe(workload, 'other-workload') as other:
        expect_output(scrub(paths), 0, b'__SANDBOX_IMAGE_SCRUBBED__')
        assert first.poll() == -signal.SIGKILL
        assert first.stdout.read() == b'T'
        assert second.poll() == -signal.SIGTERM
        assert drive_helper.poll() == -signal.SIGTERM
        assert controller_process.poll() is None
        assert other.poll() is None
    assert subprocess.run(['/usr/bin/mountpoint', '-q', '--', mount]).returncode == 32
    assert not drive.exists()
    assert keep.read_bytes() == b'keep'
    assert not (tmp / '.hidden-workload').exists()
    assert not (var_tmp / 'ordinary-workload').exists()
    assert (tmp / 'controller-private').read_bytes() == b'controller'


def scrub_survivor():
    paths = scrub_paths()
    with probe(workload, 'image-one', 'trace') as child, \
            subprocess.Popen(scrub_command(paths), stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE) as helper:
        _, status = os.waitpid(child.pid, 0)
        assert os.WIFSTOPPED(status) and os.WSTOPSIG(status) == signal.SIGTERM
        ptrace(PTRACE_CONT, child.pid, ctypes.c_void_p(signal.SIGTERM))
        _, status = os.waitpid(child.pid, 0)
        assert os.WIFSTOPPED(status) and status >> 16 == PTRACE_EVENT_EXIT
        signal_status = ctypes.c_ulong()
        ptrace(PTRACE_GETEVENTMSG, child.pid, ctypes.byref(signal_status))
        assert os.waitstatus_to_exitcode(signal_status.value) == -signal.SIGKILL
        assert helper.communicate(timeout=10) == (b'', b'')
        assert helper.returncode == 49
        fd = os.pidfd_open(child.pid)
        try:
            assert not select.select([fd], [], [], 0)[0]
        finally:
            os.close(fd)
        ptrace(PTRACE_CONT, child.pid)
        assert child.wait(timeout=10) == -signal.SIGKILL
        assert child.stdout.read() == b'T'


def scrub_credentials():
    paths = scrub_paths()
    workload_home = paths[0]
    (workload_home / '.ssh').mkdir()
    for name in ('.git-credentials', '.netrc', '.ssh/id_rsa'):
        path = workload_home / name
        make_file(path, b'private-placeholder', workload)
        expect_output(scrub(paths), 49)
        path.unlink()
    for name in ('GIT_ASKPASS', 'SSH_ASKPASS', 'SSH_AUTH_SOCK',
                 'AWS_ACCESS_KEY_ID', 'GOOGLE_APPLICATION_CREDENTIALS'):
        with probe(workload, 'other-workload', env={name: ''}) as child:
            expect_output(scrub(paths), 49)
            assert child.poll() is None
    expect_output(scrub(paths), 0, b'__SANDBOX_IMAGE_SCRUBBED__')


def quiesce():
    with probe(workload, 'ordinary-one', 'term') as first, \
            probe(workload, 'ordinary-two') as second, \
            probe(controller, 'ordinary-two') as controller_process, \
            probe(None, 'ordinary-two') as root_process:
        expect_output(image_helper('image_stop_workload', controller_name, workload_name),
                      0, b'__SANDBOX_IMAGE_WORKLOAD_STOPPED__')
        assert first.poll() == -signal.SIGTERM
        assert second.poll() == -signal.SIGKILL
        assert controller_process.poll() is None
        assert root_process.poll() is None


{'scrub': scrub_helpers, 'survivor': scrub_survivor,
 'credentials': scrub_credentials, 'quiesce': quiesce}[case]()
