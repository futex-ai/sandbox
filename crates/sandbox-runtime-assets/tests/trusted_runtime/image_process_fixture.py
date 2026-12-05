"""Real-UID process, mount, and credential probes in private Linux namespaces."""

import contextlib
import ctypes
import grp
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
CLONE_NEWUSER = 0x10000000

def check_namespace_call(result, operation):
    if result == -1:
        code = ctypes.get_errno()
        raise OSError(code, f'{operation}: {os.strerror(code)}')

name, mode, tag = sys.argv[1:]
assert libc.prctl(15, name.encode('ascii'), 0, 0, 0) == 0
if mode == 'trace':
    assert libc.ptrace(0, 0, None, None) == 0
    os.kill(os.getpid(), signal.SIGSTOP)
if mode == 'userns-owner':
    check_namespace_call(libc.unshare(CLONE_NEWUSER), 'cannot create the workload user namespace')
elif mode == 'subordinate-userns':
    with open(tag, 'rb') as namespace:
        check_namespace_call(libc.setns(namespace.fileno(), CLONE_NEWUSER),
                             'cannot join the workload user namespace')
    os.setresgid(0, 0, 0)
    os.setresuid(0, 0, 0)
    check_namespace_call(libc.unshare(CLONE_NEWUSER),
                         'cannot create a nested workload user namespace')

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

def fork_chain():
    if os.fork() != 0:
        return
    signal.signal(signal.SIGUSR1, signal.SIG_IGN)
    if os.fork() == 0:
        os.write(1, b'F')
    while True:
        signal.pause()

def restore_uid(*_):
    os.seteuid(os.getuid())
    os.write(1, b'T')

fork_signal = {signal.SIGUSR1}
if mode == 'fork-chain':
    signal.pthread_sigmask(signal.SIG_BLOCK, fork_signal)
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
elif mode in ('credential-on-term', 'cache-on-term'):
    signal.signal(signal.SIGTERM, write_on_term)
elif mode == 'restore-uid-on-term':
    signal.signal(signal.SIGTERM, restore_uid)
elif mode not in ('term', 'userns-owner', 'subordinate-userns'):
    signal.signal(signal.SIGTERM, lambda *_: os.write(1, b'T'))
if mode in ('effective-uid', 'restore-uid-on-term'):
    os.seteuid(int(tag))
os.write(1, b'R')
if mode == 'fork-chain':
    while True:
        signal.sigwait(fork_signal)
        fork_chain()
while True:
    signal.pause()
"""

LAUNCHER = """
import ctypes, subprocess, sys
name, *command = sys.argv[1:]
assert ctypes.CDLL(None).prctl(15, name.encode('ascii'), 0, 0, 0) == 0
sys.exit(subprocess.call(command))
"""

QUIESCE = """
from types import SimpleNamespace

def image_fixture_quiesce(controller_name, workload_name, home, tmp, var_tmp):
    controller = image_controller(controller_name)
    account = image_workload(controller, workload_name)
    workload = SimpleNamespace(pw_uid=account.pw_uid, pw_gid=account.pw_gid, pw_dir=home)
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
    result = image_fixture_quiesce(controller_name, workload_name, home, tmp, var_tmp)
    assert spawned
    return result
"""

WITHOUT_WORKLOAD_BROADCAST = """
def image_broadcast_signal(_signum):
    pass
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


def scrub_command(paths, names=('image-one', 'image-two'), prefix=()):
    _, mount, drive, _, _ = paths
    return image_helper_command('image_scrub_entry', controller_name, workload_name, *names,
                                mount, drive, prefix=prefix)


def scrub(paths, **options):
    return subprocess.run(scrub_command(paths, **options), capture_output=True, timeout=10)


def clean_workload(paths, *, extra=''):
    workload_home, _, _, tmp, var_tmp = paths
    return image_helper('image_fixture_quiesce', controller_name, workload_name,
                        workload_home, tmp, var_tmp, extra=QUIESCE + extra)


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


def scrub_own_name():
    paths = scrub_paths()
    assert libc.prctl(15, b'image-fixture', 0, 0, 0) == 0
    with probe(workload, 'python3', 'term') as match:
        expect_output(scrub(paths, names=('python3', 'image-two')),
                      0, b'__SANDBOX_IMAGE_SCRUBBED__')
        assert match.poll() == -signal.SIGTERM


def scrub_parent_name():
    paths = scrub_paths()
    name = 'sandbox-drive-p'
    with probe(workload, name, 'term') as match:
        expect_output(scrub(paths, names=(name, 'image-two'), prefix=(*python, LAUNCHER, name)),
                      0, b'__SANDBOX_IMAGE_SCRUBBED__')
        assert match.poll() == -signal.SIGTERM


def scrub_credentials():
    paths = scrub_paths()
    workload_home = paths[0]
    (workload_home / '.ssh').mkdir()
    for name in ('.git-credentials', '.netrc', '.ssh/id_rsa'):
        path = workload_home / name
        make_file(path, b'private-placeholder', workload)
        expect_output(clean_workload(paths), 49)
        path.unlink()
    ssh = workload_home / '.ssh'
    make_file(ssh / 'id_rsa', b'private-placeholder', workload)
    ssh.chmod(0)
    expect_output(clean_workload(paths), 49)
    ssh.chmod(0o755)
    (ssh / 'id_rsa').unlink()
    ssh.rmdir()
    make_file(ssh, b'not-a-directory', workload)
    expect_output(clean_workload(paths), 0, b'__SANDBOX_IMAGE_QUIESCED__')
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
    workload_home = bind_workload_home_for_quiescence()
    command = ('image_quiesce_entry', controller_name, workload_name)
    prefix = ('/usr/bin/setpriv', '--groups', '0', '--')
    ssh = workload_home / 'ssh-target'
    ssh.mkdir()
    (workload_home / '.ssh').symlink_to(ssh)
    expect_output(image_helper(*command, prefix=prefix), 0, b'__SANDBOX_IMAGE_QUIESCED__')

    target = workload_home / 'credential-target'
    link = workload_home / '.netrc'
    link.symlink_to(target)
    expect_output(image_helper(*command, prefix=prefix), 0, b'__SANDBOX_IMAGE_QUIESCED__')
    make_file(target, b'private-placeholder', workload)
    expect_output(image_helper(*command, prefix=prefix), 49)

    protected = workload_home.parents[1] / 'protected'
    protected.mkdir(mode=0o750)
    os.chown(protected, 0, 0)
    protected.chmod(0o750)
    target = protected / 'netrc'
    target.write_bytes(b'private-placeholder')
    link.unlink()
    link.symlink_to(target)
    # The workload cannot reach this target, so it cannot prove the credential absent.
    # Preparation fails closed and keeps both the link and the target.
    expect_output(image_helper(*command, prefix=prefix), 49)
    assert link.readlink() == target
    assert target.read_bytes() == b'private-placeholder'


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


def quiesce_uid_change():
    paths = scrub_paths()
    with probe(None, 'restored-user', 'restore-uid-on-term', str(workload.pw_uid)) as child:
        expect_output(clean_workload(paths), 0, b'__SANDBOX_IMAGE_QUIESCED__')
        assert select.select([child.stdout], [], [], 10)[0]
        assert child.stdout.read(1) == b'T', 'the TERM handler did not restore its real UID'
        assert child.poll() == -signal.SIGKILL, 'the original TERM target survived quiescence'


def quiesce_subordinate_namespace():
    paths = scrub_paths()
    assigned_ids = {account.pw_uid for account in pwd.getpwall()}
    assigned_ids.update(group.gr_gid for group in grp.getgrall())
    subordinate = next(uid for uid in range(1_000_000_000, 1_000_000_100)
                       if uid not in assigned_ids)
    with probe(workload, 'namespace-owner', 'userns-owner') as owner:
        proc = Path(f'/proc/{owner.pid}')
        for mapping in ('uid_map', 'gid_map'):
            (proc / mapping).write_text(f'0 {subordinate} 1\n', encoding='ascii')
        with probe(None, 'subordinate', 'subordinate-userns', str(proc / 'ns/user')) as child:
            status = Path(f'/proc/{child.pid}/status').read_text(encoding='ascii')
            uids = next(line.split()[1:] for line in status.splitlines() if line.startswith('Uid:'))
            assert uids == [str(subordinate)] * 4, uids
            owner.terminate()
            assert owner.wait(timeout=10) == -signal.SIGTERM
            expect_output(clean_workload(paths, extra=WITHOUT_WORKLOAD_BROADCAST),
                          0, b'__SANDBOX_IMAGE_QUIESCED__')
            assert child.poll() == -signal.SIGTERM, 'subordinate process survived quiescence'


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
        assert select.select([child.stdout], [], [], 10)[0], 'the probe did not create the initial fork chain'
        assert child.stdout.read(1) == b'F'
        report = child.stdout.fileno()
        command = image_helper_command('image_fixture_fork_race', controller_name, workload_name,
                                       workload_home, tmp, var_tmp, str(child.pid), str(report),
                                       extra=QUIESCE + FORK_RACE)
        result = subprocess.run(command, pass_fds=(report,), capture_output=True, timeout=10)
        expect_output(result, 0, b'__SANDBOX_IMAGE_QUIESCED__')
        assert child.wait(timeout=10) == -signal.SIGKILL
        assert select.select([child.stdout], [], [], 10)[0]
        assert child.stdout.read(1) == b'', 'a fork descendant survived'


{'scrub': scrub_helpers, 'survivor': scrub_survivor,
 'scrub-own-name': scrub_own_name, 'scrub-parent-name': scrub_parent_name,
 'credentials': scrub_credentials, 'quiesce': quiesce, 'quiesce-uid-change': quiesce_uid_change,
 'quiesce-subordinate-namespace': quiesce_subordinate_namespace,
 'empty-credential': empty_credential, 'credential-links': credential_links,
 'credential-on-term': credential_on_term, 'cache-on-term': cache_on_term,
 'fork-chain': quiesce_fork_chain}[case]()
