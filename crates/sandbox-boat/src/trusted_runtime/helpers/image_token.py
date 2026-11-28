"""Remove controller startup assignments without executing the startup files."""

import os
import re
import shlex
import stat

IMAGE_ASSIGNMENT = re.compile(rb'([A-Za-z_][A-Za-z_0-9]*)(?:\[[^\]\n]+\])?\+?=')
IMAGE_TOKEN = b'ASCII_TOKEN'
IMAGE_SINGLE_QUOTE = rb"'[^']*'"
IMAGE_DOUBLE_QUOTE = rb'"(?:[^"\\]|\\.)*"'
IMAGE_BACKTICKS = rb'`(?:[^`\\]|\\.)*`'
IMAGE_ESCAPE = rb'\\.'
IMAGE_SHELL_WORDS = re.compile(rb"""
      (?P<comment>\#[^\n]*)
    | (?P<line>\n)
    | (?P<operator><<<|<<-|<<|&>>|&>|>>|>&|<&|<>|>\||;;&|;;|;&|[;&|()<>])
    | (?P<word>(?:[^ \t\r\n;&|()<>'"`\\]+|%s|%s|%s|%s)+)
    | (?P<invalid>[^ \t\r])
""" % (IMAGE_SINGLE_QUOTE, IMAGE_DOUBLE_QUOTE, IMAGE_BACKTICKS, IMAGE_ESCAPE),
    re.VERBOSE | re.DOTALL)
IMAGE_WORD_QUOTES = re.compile(
    rb'%s|(?P<double>%s)|(?P<backticks>%s)|%s'
    % (IMAGE_SINGLE_QUOTE, IMAGE_DOUBLE_QUOTE, IMAGE_BACKTICKS, IMAGE_ESCAPE), re.DOTALL)
IMAGE_SHELL_PREFIXES = {b'if', b'elif', b'then', b'else', b'while', b'until', b'do', b'{', b'!'}
IMAGE_DECLARATIONS = {b'export', b'declare', b'typeset', b'local', b'readonly'}
IMAGE_HEREDOCS = (b'<<', b'<<-')
IMAGE_WORD_GAP = re.compile(rb'(?:[ \t\r]|\\\n)*')
IMAGE_REDIRECT_FD = re.compile(rb'[0-9]+|\{[A-Za-z_][A-Za-z_0-9]*\}')
IMAGE_VARIABLE_NAME = re.compile(rb'[A-Za-z_][A-Za-z_0-9]*')
IMAGE_SIMPLE_EXPANSION = re.compile(rb"""\$\((?:[^()"'`\\#\n]|'[^'\n]*')*\)|`[^`"\\\n]*`""")


def image_shell_word(word):
    words = shlex.split(word.replace(b'\\\n', b'').decode('latin-1'))
    if len(words) != 1:
        raise ValueError()
    return words[0].encode('latin-1')


def image_declaration_edits(script, words):
    command = image_shell_word(words[0][0])
    arguments = words[1:]
    if command in (b'builtin', b'command') and arguments:
        command = image_shell_word(arguments[0][0])
        arguments = arguments[1:]
    if command not in IMAGE_DECLARATIONS:
        return
    exported = command == b'export'
    parsing_options = True
    token_words = []
    other_names = False
    for argument in arguments:
        word = image_shell_word(argument[0])
        if parsing_options and word == b'--':
            parsing_options = False
            continue
        if parsing_options and word.startswith((b'-', b'+')):
            if any(option in word[1:] for option in (b'f', b'F', b'p')):
                return
            if command == b'export' and word.startswith(b'-') and b'n' in word[1:]:
                exported = False
            if command in (b'declare', b'typeset') and b'x' in word[1:]:
                exported = word.startswith(b'-')
            continue
        parsing_options = False
        assignment = IMAGE_ASSIGNMENT.match(word)
        if (assignment is not None and assignment[1] == IMAGE_TOKEN
                or exported and word == IMAGE_TOKEN):
            token_words.append(argument)
        else:
            if assignment is None and not IMAGE_VARIABLE_NAME.fullmatch(word):
                return
            other_names = True
    if token_words:
        if other_names:
            yield from image_remove_words(token_words)
        else:
            yield from image_noop_words(script, words)


def image_remove_words(words):
    for word in words:
        yield word.start(), word.end(), b''


def image_noop_words(script, words):
    start, end = words[0].span()
    replacement = b':'
    for word in words[1:]:
        if not IMAGE_WORD_GAP.fullmatch(script, end, word.start()):
            yield start, end, replacement
            start = word.start()
            replacement = b''
        end = word.end()
    yield start, end, replacement


def image_command_edits(script, words):
    index = 0
    while index < len(words) and words[index][0] in IMAGE_SHELL_PREFIXES:
        index += 1
    words = words[index:]
    token_words = []
    for index, raw in enumerate(words):
        word = raw[0].replace(b'\\\n', b'')
        assignment = IMAGE_ASSIGNMENT.match(word)
        if assignment is None:
            yield from image_remove_words(token_words)
            yield from image_declaration_edits(script, words[index:])
            return
        if assignment[1] == IMAGE_TOKEN:
            token_words.append(raw)
    if token_words and len(token_words) == len(words):
        yield from image_noop_words(script, words)
    else:
        yield from image_remove_words(token_words)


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


def image_quoted_expansion(word):
    """Return None when an expansion makes the matched word boundary uncertain."""
    if b'$(' not in word and b'`' not in word:
        return False
    opaque = False
    for quote in IMAGE_WORD_QUOTES.finditer(word):
        if quote.lastgroup == 'backticks':
            opaque = True
        elif quote.lastgroup == 'double':
            visible = re.sub(IMAGE_ESCAPE, b' ', quote[0], flags=re.DOTALL)
            remainder = IMAGE_SIMPLE_EXPANSION.sub(b'', visible)
            if (b'$(' in remainder or b'`' in remainder
                    or b'$(' in visible and b'case ' in visible):
                return None
            opaque |= remainder != visible
    return opaque


def image_token_edits(script):
    words = []
    heredocs = []
    cases = []
    redirect = None
    nested = 0
    conditional = opaque = False
    position = 0
    while True:
        token = IMAGE_SHELL_WORDS.search(script, position)
        if token is None:
            if not opaque:
                yield from image_command_edits(script, words)
            return
        position = token.end()
        if token.lastgroup == 'invalid':
            raise ValueError()
        if token.lastgroup == 'comment':
            continue
        value = token[0]
        if token.lastgroup == 'word' and redirect not in IMAGE_HEREDOCS:
            expanded = image_quoted_expansion(value)
            if expanded is None:
                return
            opaque |= expanded
        if nested:
            if value == b'case' or value in IMAGE_HEREDOCS:
                return
            nested += (value == b'(') - (value == b')')
            continue
        if conditional:
            conditional = value != b']]'
            continue
        start = token.start()
        if value == b'(' and (script[start:start + 2] == b'(('
                              or start and script[start - 1] in b'$=<>@?*+!'):
            # Keep expansions and compound values opaque to the command editor.
            opaque = True
            redirect = None
            nested = 1
            continue
        if token.lastgroup == 'word':
            if value == b'\\\n':
                continue
            if redirect is not None:
                if redirect in IMAGE_HEREDOCS:
                    heredocs.append((image_shell_word(value), redirect == b'<<-'))
                redirect = None
                continue
            if cases and cases[-1] == 'subject':
                cases[-1] = 'in'
                continue
            if cases and cases[-1] == 'in':
                if value == b'in':
                    cases[-1] = 'pattern'
                continue
            command_start = all(word[0] in IMAGE_SHELL_PREFIXES for word in words)
            if cases and value == b'esac' and command_start:
                cases.pop()
                words.clear()
                continue
            if cases and cases[-1] == 'pattern':
                continue
            if command_start and value == b'case':
                cases.append('subject')
                words.clear()
            elif command_start and value == b'[[':
                conditional = opaque = True
            elif (value == b'{' and len(words) >= 2 and words[-2][0] == b'function'
                  and all(word[0] in IMAGE_SHELL_PREFIXES for word in words[:-2])):
                words.clear()
            else:
                words.append(token)
            continue
        if cases and cases[-1] == 'pattern':
            if value == b')':
                cases[-1] = 'body'
                opaque = False
        elif value.startswith((b'<', b'>', b'&>')):
            if (value[0] != ord('&') and words and words[-1].end() == start
                    and IMAGE_REDIRECT_FD.fullmatch(words[-1][0])):
                words.pop()
            redirect = value
        else:
            if not opaque:
                yield from image_command_edits(script, words)
            words.clear()
            redirect = None
            opaque = False
            if cases and value in (b';;', b';&', b';;&'):
                cases[-1] = 'pattern'
        if value == b'\n' and heredocs:
            position = image_skip_heredocs(script, position, heredocs)
            heredocs.clear()


def image_without_token(script):
    retained = []
    previous = 0
    for start, end, replacement in image_token_edits(script):
        retained.extend((script[previous:start], replacement))
        previous = end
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
        checked = []
        for name in ('.bashrc', '.profile'):
            try:
                contents, before = image_read_startup(home, name, controller.pw_uid)
            except FileNotFoundError:
                continue
            scrubbed = image_without_token(contents)
            if IMAGE_TOKEN in scrubbed:
                raise ValueError()
            checked.append((name, before, contents, scrubbed))
        for name, before, contents, scrubbed in checked:
            if scrubbed != contents:
                image_replace_startup(home, name, before, scrubbed)
            verified, after = image_read_startup(home, name, controller.pw_uid)
            if image_startup_identity(before) != image_startup_identity(after) or verified != scrubbed:
                raise ValueError()
    return '__SANDBOX_IMAGE_TOKEN_REMOVED__'


def image_token_entry(controller_name):
    return image_remove_token(image_controller(controller_name))
