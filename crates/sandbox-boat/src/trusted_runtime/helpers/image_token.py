"""Remove controller startup assignments without executing the startup files."""

import os
import re
import shlex
import stat

IMAGE_ASSIGNMENT = re.compile(rb'([A-Za-z_][A-Za-z_0-9]*)(?:\[[^\]\n]+\])?\+?=')
IMAGE_TOKEN = b'ASCII_TOKEN'
IMAGE_SHELL_WORDS = re.compile(rb"""
      (?P<comment>\#[^\n]*)
    | (?P<line>\n)
    | (?P<operator><<<|<<-|<<|[;&|()<>])
    | (?P<word>(?:[^ \t\r\n;&|()<>'"\\]+|'[^']*'|"(?:[^"\\]|\\.)*"|\\.)+)
    | (?P<invalid>[^ \t\r])
""", re.VERBOSE | re.DOTALL)
IMAGE_SHELL_PREFIXES = {b'if', b'elif', b'then', b'else', b'while', b'until', b'do', b'{', b'!'}


def image_shell_word(word):
    words = shlex.split(word.replace(b'\\\n', b'').decode('latin-1'))
    if len(words) != 1:
        raise ValueError()
    return words[0].encode('latin-1')


def image_declares_token(command, arguments):
    if command not in (b'export', b'declare', b'typeset', b'local', b'readonly'):
        return False
    exported = command == b'export'
    parsing_options = True
    for raw in arguments:
        word = image_shell_word(raw)
        if parsing_options and word == b'--':
            parsing_options = False
            continue
        if parsing_options and word.startswith((b'-', b'+')):
            if command == b'export' and word.startswith(b'-') and b'n' in word[1:]:
                exported = False
            if command in (b'declare', b'typeset') and b'x' in word[1:]:
                exported = word.startswith(b'-')
            continue
        parsing_options = False
        assignment = IMAGE_ASSIGNMENT.match(word)
        if (assignment is not None and assignment[1] == IMAGE_TOKEN
                or exported and word == IMAGE_TOKEN):
            return True
    return False


def image_command_sets_token(words):
    for index, raw in enumerate(words):
        word = raw.replace(b'\\\n', b'')
        if word in IMAGE_SHELL_PREFIXES:
            continue
        assignment = IMAGE_ASSIGNMENT.match(word)
        if assignment is not None:
            if assignment[1] == IMAGE_TOKEN:
                return True
            continue
        command = image_shell_word(word)
        arguments = words[index + 1:]
        if command in (b'builtin', b'command') and arguments:
            command = image_shell_word(arguments[0])
            arguments = arguments[1:]
        return image_declares_token(command, arguments)
    return False


def image_skip_heredocs(script, position, heredocs):
    for delimiter, strip_tabs in heredocs:
        while position < len(script):
            end = script.find(b'\n', position)
            end = len(script) if end < 0 else end + 1
            line = script[position:end].rstrip(b'\r\n')
            position = end
            if (line.lstrip(b'\t') if strip_tabs else line) == delimiter:
                break
        else:
            raise ValueError()
    return position


def image_token_lines(script):
    words = []
    heredocs = []
    heredoc = None
    redirect = False
    nested = 0
    start = position = 0
    while True:
        token = IMAGE_SHELL_WORDS.search(script, position)
        if token is None:
            if image_command_sets_token(words):
                yield start, len(script)
            return
        position = token.end()
        if token.lastgroup == 'invalid':
            raise ValueError()
        if token.lastgroup == 'comment':
            continue
        value = token[0]
        if token.lastgroup == 'word':
            if value == b'\\\n':
                continue
            if heredoc is not None:
                heredocs.append((image_shell_word(value), heredoc == b'<<-'))
                heredoc = None
            elif not redirect and not nested:
                if not words:
                    start = script.rfind(b'\n', 0, token.start()) + 1
                words.append(value)
            redirect = False
            continue
        if value == b'(' and (nested or words
                              and words[-1].endswith((b'=', b'=$'))):
            nested += 1
        elif nested:
            if value == b')':
                nested -= 1
        elif value in (b'<<', b'<<-'):
            heredoc = value
        elif value in (b'<', b'>', b'<<<'):
            redirect = True
        else:
            if image_command_sets_token(words):
                end = script.find(b'\n', token.start())
                yield start, len(script) if end < 0 else end + 1
            words.clear()
            redirect = False
        if value == b'\n' and heredocs:
            position = image_skip_heredocs(script, position, heredocs)
            heredocs.clear()


def image_without_token(script):
    retained = []
    previous = 0
    for start, end in image_token_lines(script):
        if start > previous:
            retained.append(script[previous:start])
        previous = max(previous, end)
    retained.append(script[previous:])
    return b''.join(retained)


def image_read_startup(directory, name, owner):
    fd = os.open(name, IMAGE_FILE_FLAGS, dir_fd=directory)
    with os.fdopen(fd, 'rb') as source:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != owner:
            raise ValueError()
        return source.read(), info


def image_startup_identity(info):
    return info.st_uid, info.st_gid, stat.S_IMODE(info.st_mode)


def image_replace_startup(directory, name, previous, contents):
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC
    temporary = '.image-token-' + os.urandom(16).hex()
    fd = os.open(temporary, flags, 0o600, dir_fd=directory)
    try:
        with os.fdopen(fd, 'wb') as target:
            target.write(contents)
            target.flush()
            owner, group, mode = image_startup_identity(previous)
            os.fchown(fd, owner, group)
            os.fchmod(fd, mode)
            os.fsync(fd)
        current = os.stat(name, dir_fd=directory, follow_symlinks=False)
        if (not image_same_inode(current, previous) or current.st_ctime_ns != previous.st_ctime_ns):
            raise ValueError()
        os.replace(temporary, name, src_dir_fd=directory, dst_dir_fd=directory)
        os.fsync(directory)
    finally:
        try:
            os.unlink(temporary, dir_fd=directory)
        except FileNotFoundError:
            pass


def image_remove_token(controller):
    with image_directory(controller.pw_dir) as home:
        directory = os.fstat(home)
        if directory.st_uid != controller.pw_uid or directory.st_mode & 0o022:
            raise ValueError()
        for name in ('.bashrc', '.profile'):
            try:
                contents, before = image_read_startup(home, name, controller.pw_uid)
            except FileNotFoundError:
                continue
            scrubbed = image_without_token(contents)
            if IMAGE_TOKEN in scrubbed:
                raise ValueError()
            if scrubbed != contents:
                image_replace_startup(home, name, before, scrubbed)
            verified, after = image_read_startup(home, name, controller.pw_uid)
            if image_startup_identity(before) != image_startup_identity(after) or verified != scrubbed:
                raise ValueError()
    return '__SANDBOX_IMAGE_TOKEN_REMOVED__'


def image_token_entry(controller_name):
    return image_remove_token(image_controller(controller_name))
