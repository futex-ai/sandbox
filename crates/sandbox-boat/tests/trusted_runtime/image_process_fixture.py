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
name, mode, tag = sys.argv[1:]
assert libc.prctl(15, name.encode('ascii'), 0, 0, 0) == 0
if mode == 'trace':
    assert libc.ptrace(0, 0, None, None) == 0
    os.kill(os.getpid(), signal.SIGSTOP)

def write_on_term(*_):
    if mode == 'credential-on-term':
        with open(tag, 'wb') as target:
            target.write(b'private-placeholder')
    else:
        try:
            os.rmdir(tag)
        except FileNotFoundError:
            pass
        os.mkdir(tag)
    os._exit(0)

def fork_chain(*_):
    if os.fork() != 0:
        return
    signal.signal(signal.SIGUSR1, signal.SIG_IGN)
    if os.fork() == 0:
        os.write(1, b'F')
    while True:
        signal.pause()

if mode == 'fork-chain':
    signal.signal(signal.SIGUSR1, fork_chain)
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
elif mode in ('credential-on-term', 'cache-on-term'):
    signal.signal(signal.SIGTERM, write_on_term)
elif mode != 'term':
    signal.signal(signal.SIGTERM, lambda *_: os.write(1, b'T'))
if mode == 'effective-uid':
    os.seteuid(int(tag))
os.write(1, b'R')
while True:
    signal.pause()
"""

SCRUB = """
from types import SimpleNamespace

def image_fixture_workload(controller_name, workload_name, home):
    controller = image_controller(controller_name)
    account = image_workload(controller, workload_name)
    workload = SimpleNamespace(pw_uid=account.pw_uid, pw_gid=account.pw_gid, pw_dir=home)
    return controller, workload

def image_fixture_scrub(controller_name, workload_name, home, mount, drive, *names):
    controller, workload = image_fixture_workload(controller_name, workload_name, home)
    return image_scrub(controller, workload, names, mount, drive)

def image_fixture_quiesce(controller_name, workload_name, home, tmp, var_tmp):
    _, workload = image_fixture_workload(controller_name, workload_name, home)
    return image_quiesce(workload, (tmp, var_tmp))
"""

FORK_RACE = """
import select

def image_fixture_fork_race(controller_name, workload_name, home, tmp, var_tmp, head, report):
    send = signal.pidfd_send_signal
    spawned = False

    def send_with_fork(pidfd, signum):
        nonlocal spawned
        # Fork after a per-PID sweep has selected its targets.
        if signum == signal.SIGKILL and not spawned:
            spawned = True
            os.kill(int(head), signal.SIGUSR1)
            fd = int(report)
            if not select.select([fd], [], [], 10)[0] or os.read(fd, 1) != b'F':
                raise ValueError()
        send(pidfd, signum)

    signal.pidfd_send_signal = send_with_fork
    return image_fixture_quiesce(controller_name, workload_name, home, tmp, var_tmp)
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
    return image_helper_command('image_fixture_scrub', controller_name, workload_name, *paths[:3],
                                'image-one', 'image-two', extra=SCRUB)


def scrub(paths):
    return subprocess.run(scrub_command(paths), capture_output=True, timeout=10)


def clean_workload(paths):
    workload_home, _, _, tmp, var_tmp = paths
    return image_helper('image_fixture_quiesce', controller_name, workload_name,
                        workload_home, tmp, var_tmp, extra=SCRUB)


def scrub_helpers():
    paths = scrub_paths()
    _, mount, drive, tmp, var_tmp = paths
    drive.mkdir()
    mount.mkdir()
    keep = base / 'keep'
    keep.write_bytes(b'keep')
    (drive / 'link').symlink_to(keep)
    bind(drive, mount)
    make_file(tmp / 'ordinary-workload', b'workload', workload)
    make_file(var_tmp / '.hidden-workload', b'workload', workload)
    temporary_tree = tmp / 'ordinary-directory'
    temporary_tree.mkdir()
    os.chown(temporary_tree, workload.pw_uid, workload.pw_gid)
    make_file(temporary_tree / '.hidden-child', b'workload', workload)
    make_file(tmp / 'controller-private', b'controller', controller)
    with probe(workload, 'image-one') as first, \
            probe(workload, 'image-two', 'term') as second, \
            probe(workload, 'drive-fixture', 'term', 'sandbox-drive-image') as drive_helper, \
            probe(controller, 'drive-fixture', 'term', 'sandbox-drive-controller') as controller_drive, \
            probe(None, 'sandbox-drive-r', 'term') as root_drive, \
            probe(controller, 'image-one', 'term') as controller_process, \
            probe(workload, 'other-workload') as other:
        expect_output(scrub(paths), 0, b'__SANDBOX_IMAGE_SCRUBBED__')
        assert first.poll() == -signal.SIGKILL
        assert first.stdout.read() == b'T'
        assert second.poll() == -signal.SIGTERM
        assert drive_helper.poll() == -signal.SIGTERM
        assert [child.poll() for child in (controller_drive, root_drive, controller_process)] == [
            -signal.SIGTERM, -signal.SIGTERM, -signal.SIGTERM], 'helpers across accounts survived'
        assert other.poll() is None
    expect_output(clean_workload(paths), 0, b'__SANDBOX_IMAGE_QUIESCED__')
    assert subprocess.run(['/usr/bin/mountpoint', '-q', '--', mount]).returncode == 32
    assert not drive.exists()
    assert keep.read_bytes() == b'keep'
    assert not (tmp / 'ordinary-workload').exists()
    assert (var_tmp / '.hidden-workload').is_file(), 'top-level dot entry was removed'
    assert not temporary_tree.exists(), 'visible directory with a dot entry was retained'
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
        expect_output(clean_workload(paths), 49)
        path.unlink()
    for name in ('GIT_ASKPASS', 'SSH_ASKPASS', 'SSH_AUTH_SOCK',
                 'AWS_ACCESS_KEY_ID', 'GOOGLE_APPLICATION_CREDENTIALS'):
        with probe(workload, 'other-workload', env={name: 'private-placeholder'}) as child:
            expect_output(scrub(paths), 49)
            assert child.poll() is None
    expect_output(scrub(paths), 0, b'__SANDBOX_IMAGE_SCRUBBED__')


def empty_credential():
    paths = scrub_paths()
    with probe(workload, 'other-workload', env={'GIT_ASKPASS': ''}) as child, \
            probe(controller, 'controller', env={'GIT_ASKPASS': 'private-placeholder'}) as other:
        expect_output(scrub(paths), 0, b'__SANDBOX_IMAGE_SCRUBBED__')
        assert child.poll() is None
        assert other.poll() is None


def credential_links():
    paths = scrub_paths()
    workload_home = paths[0]
    ssh = workload_home / 'ssh-target'
    ssh.mkdir()
    (workload_home / '.ssh').symlink_to(ssh)
    expect_output(clean_workload(paths), 0, b'__SANDBOX_IMAGE_QUIESCED__')

    target = workload_home / 'credential-target'
    (workload_home / '.netrc').symlink_to(target)
    expect_output(clean_workload(paths), 0, b'__SANDBOX_IMAGE_QUIESCED__')
    make_file(target, b'private-placeholder', workload)
    expect_output(clean_workload(paths), 49)


def quiesce():
    paths = scrub_paths()
    with probe(workload, 'ordinary-one', 'term') as first, \
            probe(workload, 'ordinary-two') as second, \
            probe(controller, 'ordinary-two') as controller_process, \
            probe(None, 'effective-user', 'effective-uid', str(workload.pw_uid)) as effective, \
            probe(None, 'ordinary-two') as root_process:
        expect_output(clean_workload(paths), 0, b'__SANDBOX_IMAGE_QUIESCED__')
        assert first.poll() == -signal.SIGTERM
        assert second.poll() == -signal.SIGKILL
        assert effective.poll() == -signal.SIGKILL
        assert controller_process.poll() is None
        assert root_process.poll() is None


def prepare_workload(paths):
    expect_output(scrub(paths), 0, b'__SANDBOX_IMAGE_SCRUBBED__')
    return clean_workload(paths)


def credential_on_term():
    paths = scrub_paths()
    credential = paths[0] / '.git-credentials'
    with probe(workload, 'term-writer', 'credential-on-term', str(credential)) as child:
        result = prepare_workload(paths)
        assert child.poll() == 0
        assert credential.read_bytes() == b'private-placeholder'
        expect_output(result, 49)


def cache_on_term():
    paths = scrub_paths()
    cache = paths[0] / '.cache'
    cache.mkdir()
    os.chown(cache, workload.pw_uid, workload.pw_gid)
    with probe(workload, 'term-writer', 'cache-on-term', str(cache)) as child:
        result = prepare_workload(paths)
        assert child.poll() == 0
        assert (result.returncode, result.stderr) == (0, b''), result
        assert not cache.exists(), 'TERM handler recreated the cache'


def quiesce_fork_chain():
    workload_home, _, _, tmp, var_tmp = scrub_paths()
    with probe(workload, 'fork-head', 'fork-chain') as child:
        os.kill(child.pid, signal.SIGUSR1)
        assert select.select([child.stdout], [], [], 10)[0]
        assert child.stdout.read(1) == b'F'
        report = child.stdout.fileno()
        command = image_helper_command('image_fixture_fork_race', controller_name, workload_name,
                                       workload_home, tmp, var_tmp, str(child.pid), str(report),
                                       extra=SCRUB + FORK_RACE)
        result = subprocess.run(command, pass_fds=(report,), capture_output=True, timeout=10)
        expect_output(result, 0, b'__SANDBOX_IMAGE_QUIESCED__')
        assert child.wait(timeout=10) == -signal.SIGKILL
        assert select.select([child.stdout], [], [], 10)[0]
        assert child.stdout.read(1) == b'', 'a fork descendant survived'


{'scrub': scrub_helpers, 'survivor': scrub_survivor,
 'credentials': scrub_credentials, 'quiesce': quiesce,
 'empty-credential': empty_credential, 'credential-links': credential_links,
 'credential-on-term': credential_on_term, 'cache-on-term': cache_on_term,
 'fork-chain': quiesce_fork_chain}[case]()
