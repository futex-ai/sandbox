"""Check image startup, cache, and size helpers on real files and UIDs."""

import stat

def token_symlink():
    bind(home, controller.pw_dir)
    target = base / 'private-root-file'
    sentinel = b'export ASCII_TOKEN=private-placeholder\n'
    target.write_bytes(sentinel)
    target.chmod(0o600)
    startup = home / '.bashrc'
    startup.symlink_to(target)
    expect_output(image_helper('image_token_entry', controller_name), 49)
    assert startup.is_symlink()
    assert startup.readlink() == target
    assert target.stat().st_uid == 0
    assert target.read_bytes() == sentinel


def token_rewrite():
    bind(home, controller.pw_dir)
    keep_start = (b'# export OTHER_TOKEN=comment\r\n'
                  b'printf "%s\\n" \'; export OTHER_TOKEN=literal\'\n'
                  b"""alias report='printf "%s" "$(printf "nested()")"'\n"""
                  b'cat <<\'EXAMPLE\'\nexport OTHER_TOKEN=heredoc\nEXAMPLE\n')
    keep_end = b'export OTHER="OTHER_TOKEN=literal"\n# retain binary byte \xff'
    bashrc = home / '.bashrc'
    make_file(bashrc, keep_start + b'export ASCII_TOKEN="private-placeholder"\r\n'
              b'export ASCII_TOKEN=placeholder\n'
              b'ASCII_TOKEN=private-placeholder\n'
              b'export OTHER=abc#xyz ASCII_TOKEN=private-placeholder\n'
              b'export ASCII_TOKEN\n'
              b'echo setup; export ASCII_TOKEN=private-placeholder\n'
              b'if true; then export ASCII_TOKEN=placeholder; fi\n'
              b'fixture_setup() {\n\t  export ASCII_TOKEN=placeholder\n}\n'
              b'function other_setup { export ASCII_TOKEN=placeholder; }\n'
              b'true && export ASCII_TOKEN=placeholder && echo chain\n'
              b'ASCII_TOKEN=placeholder echo prefixed\n'
              b"export ASCII_TOKEN=placeholder <<'TABLE'\nkeep the body\nTABLE\n"
              b'export ASCII_TOKEN=placeholder 2>&1\n' + keep_end,
              controller, mode=0o640, group=0)
    profile = home / '.profile'
    expected = b'# other startup line\n:\n:\ndeclare -x  KEPT=yes\nexport KEPT=yes\n'
    make_file(profile, b'# other startup line\n'
              b'export \\\n  ASCII_TOKEN="private\nplaceholder"\n'
              b'declare -x ASCII_TOKEN=private-placeholder\n'
              b'declare -x ASCII_TOKEN=private-placeholder KEPT=yes\n'
              b'export KEPT=yes\n', controller, mode=0o751)
    with bashrc.open('rb') as old:
        previous = os.fstat(old.fileno())
        expect_output(image_helper('image_token_entry', controller_name),
                      0, b'__SANDBOX_IMAGE_TOKEN_REMOVED__')
        assert bashrc.stat().st_ino != previous.st_ino
        assert b'private-placeholder' in old.read()
    expected_bashrc = (keep_start + b':\n:\n:\nexport OTHER=abc#xyz \n:\necho setup; :\n'
                       b'if true; then :; fi\n'
                       b'fixture_setup() {\n\t  :\n}\n'
                       b'function other_setup { :; }\n'
                       b'true && : && echo chain\n'
                       b' echo prefixed\n'
                       b": <<'TABLE'\nkeep the body\nTABLE\n"
                       b': 2>&1\n' + keep_end)
    assert bashrc.read_bytes() == expected_bashrc, 'startup code outside token spans was lost'
    assert profile.read_bytes() == expected
    info = bashrc.stat()
    assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (controller.pw_uid, 0, 0o640)
    info = profile.stat()
    assert (info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)) == (
        controller.pw_uid, controller.pw_gid, 0o751)


def token_residue():
    bind(home, controller.pw_dir)
    lines = (
        b'eval "export ASCII_TOKEN=abc"\n',
        b'printf -v ASCII_TOKEN %s abc\n',
        b'source <(echo ASCII_TOKEN=abc)\n',
        b'# ASCII_TOKEN=abc\n',
        b'echo $(export ASCII_TOKEN=abc)\n',
        b'echo "$(echo "x; export ASCII_TOKEN=abc; echo x")"\n',
        b'echo $(cat <<EOF\n)\nexport ASCII_TOKEN=abc\nEOF\n)\n',
        b'export ASCII_TOKEN=abc $maybe_name\n',
        b'[[ ready && ASCII_TOKEN=placeholder ]]\n',
        b'case value in ASCII_TOKEN=abc|other) echo pattern;; esac\n',
    )
    for name in ('.bashrc', '.profile'):
        startup = home / name
        for line in lines:
            contents = b'export ASCII_TOKEN=placeholder\n' + line
            assert_token_refused(startup, contents)
            startup.unlink()


def assert_token_refused(startup, contents):
    make_file(startup, contents, controller)
    before = startup.stat()
    expect_output(image_helper('image_token_entry', controller_name), 49)
    after = startup.stat()
    assert startup.read_bytes() == contents
    assert (after.st_ino, after.st_mtime_ns, after.st_ctime_ns) == (
        before.st_ino, before.st_mtime_ns, before.st_ctime_ns)


def assert_token_rewritten(startup, contents, expected):
    make_file(startup, contents, controller)
    expect_output(image_helper('image_token_entry', controller_name),
                  0, b'__SANDBOX_IMAGE_TOKEN_REMOVED__')
    assert startup.read_bytes() == expected, startup.read_bytes()


def token_continued_heredoc():
    bind(home, controller.pw_dir)
    startup = home / '.bashrc'
    assert_token_refused(startup, b'cat <<EOF\njoined\\\nEOF\nexport ASCII_TOKEN=abc\nEOF\n')
    assert_token_refused(startup, b'cat <<-EOF\n\tjoined\\\n\tEOF\n\texport ASCII_TOKEN=abc\n\tEOF\n')
    command = b'export ASCII_TOKEN=abc\n'
    for prefix in (b'cat <<-EOF\n\tE\\\nOF\n',
                   b'cat <<EOF\nbody\\\\\nEOF\n',
                   b'cat <<E"OF"\nbody\\\nEOF\n',
                   b"cat <<$'EOF'\nbody\\\nEOF\n"):
        assert_token_rewritten(startup, prefix + command, prefix + b':\n')


def token_cr_heredoc():
    bind(home, controller.pw_dir)
    assert_token_refused(home / '.bashrc', b'cat <<EOF\nEOF\r\nexport ASCII_TOKEN=abc\nEOF\n')


def token_ansi_quote():
    bind(home, controller.pw_dir)
    quoted = b": $'it\\'s; export ASCII_TOKEN=abc; it\\'s'\n"
    bashrc, profile = home / '.bashrc', home / '.profile'
    assert_token_refused(bashrc, quoted)
    bashrc.unlink()
    assert_token_refused(profile, quoted)

    prefix = b": $'it\\'s'\n"
    contents = prefix + b'export ASCII_TOKEN=abc\n'
    assert_token_refused(profile, contents)
    profile.unlink()
    assert_token_rewritten(bashrc, contents, prefix + b':\n')


def token_cr_value():
    bind(home, controller.pw_dir)
    assert_token_rewritten(home / '.bashrc', b'export ASCII_TOKEN=first\rsecond\n',
                           b':\n')


def token_preflight():
    bind(home, controller.pw_dir)
    bashrc, profile = home / '.bashrc', home / '.profile'
    bashrc_contents = b'export ASCII_TOKEN=placeholder\n'
    profile_contents = b'printf -v ASCII_TOKEN %s placeholder\n'
    make_file(bashrc, bashrc_contents, controller)
    make_file(profile, profile_contents, controller)
    before = bashrc.stat()
    expect_output(image_helper('image_token_entry', controller_name), 49)
    assert bashrc.read_bytes() == bashrc_contents, '.bashrc was replaced before .profile passed'
    assert profile.read_bytes() == profile_contents
    after = bashrc.stat()
    assert (after.st_ino, after.st_mtime_ns, after.st_ctime_ns) == (
        before.st_ino, before.st_mtime_ns, before.st_ctime_ns)


def clean_caches():
    workload_home = bind_workload_home_for_quiescence()
    target = workload_home / 'outside-cache'
    target.mkdir()
    os.chown(target, workload.pw_uid, workload.pw_gid)
    sentinel = target / '_cacache'
    make_file(sentinel, b'keep', workload)
    cache = workload_home / '.cache'
    cache.mkdir()
    os.chown(cache, workload.pw_uid, workload.pw_gid)
    make_file(cache / 'ordinary', b'cache', workload)
    (cache / 'escape').symlink_to(target)
    npm = workload_home / '.npm'
    npm.mkdir()
    os.chown(npm, workload.pw_uid, workload.pw_gid)
    (npm / '_cacache').symlink_to(target)

    def clean():
        return image_helper('image_quiesce_entry', controller_name, workload_name)

    expect_output(clean(), 0, b'__SANDBOX_IMAGE_QUIESCED__')
    assert not cache.exists()
    assert not os.path.lexists(npm / '_cacache')
    assert sentinel.read_bytes() == b'keep'
    npm.rmdir()
    npm.symlink_to(target)
    expect_output(clean(), 49)
    assert npm.is_symlink()
    assert sentinel.read_bytes() == b'keep'


def cache_entry_refused():
    expect_output(image_helper('image_cache_cleanup', make_workload_home()), 49)


def measure_size():
    measured = make_workload_home()
    hidden = measured / 'directory'
    hidden.mkdir()
    os.chown(hidden, workload.pw_uid, workload.pw_gid)
    visible = measured / 'visible'
    make_file(visible, b'five!', workload)
    make_file(hidden / 'hidden', b'along with this', workload)
    expect_output(image_helper('image_measure', visible), 0, b'__SANDBOX_IMAGE_SIZE__=5')
    hidden.chmod(0)
    limited = ['/usr/bin/setpriv', '--bounding-set=-dac_override,-dac_read_search', '--']
    partial = subprocess.run([*limited, '/usr/bin/du', '-sbx', '--', measured],
                             capture_output=True, timeout=10, env={'LC_ALL': 'C'})
    assert partial.returncode != 0
    assert partial.stdout.partition(b'\t')[0].isdigit()
    assert partial.stderr
    expect_output(image_helper('image_measure', measured, prefix=limited), 49)


{'token-symlink': token_symlink, 'token-rewrite': token_rewrite, 'token-residue': token_residue,
 'token-preflight': token_preflight, 'token-continued-heredoc': token_continued_heredoc,
 'token-cr-heredoc': token_cr_heredoc, 'token-ansi-quote': token_ansi_quote,
 'token-cr-value': token_cr_value, 'cache': clean_caches,
 'cache-entry-refused': cache_entry_refused, 'size': measure_size}[case]()
