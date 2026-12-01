"""Remove controller startup assignments without executing the startup files."""

import os
import re
import stat
from typing import NamedTuple, Optional

IMAGE_ASSIGNMENT = re.compile(rb'([A-Za-z_][A-Za-z_0-9]*)(?:\[[^\]\n]+\])?\+?=')
IMAGE_TOKEN = b'ASCII_TOKEN'
IMAGE_SHELL_PREFIXES = {b'if', b'elif', b'then', b'else', b'while', b'until', b'do', b'{', b'!'}
IMAGE_DECLARATIONS = {b'export', b'declare', b'typeset', b'local', b'readonly'}
IMAGE_HEREDOCS = (b'<<', b'<<-')
IMAGE_REDIRECT_FD = re.compile(rb'[0-9]+|\{[A-Za-z_][A-Za-z_0-9]*\}')
IMAGE_VARIABLE_NAME = re.compile(rb'[A-Za-z_][A-Za-z_0-9]*')
IMAGE_BLANKS = b' \t'
IMAGE_OPERATORS = (
    b'<<<', b'<<-', b'<<', b'&>>', b'&>', b'>>', b'>&', b'<&', b'<>', b'>|',
    b';;&', b';;', b';&', b'&&', b'||', b'|&',
    b'\n', b';', b'&', b'|', b'(', b')', b'<', b'>',
)
IMAGE_METACHARACTERS = b'\n;&|()<>'


class ImageShellBoundary(Exception):
    """Leave the rest of the startup file for the residual token check."""


class ImageShellToken(NamedTuple):
    spelling: bytes
    start: int
    end: int
    gap_start: int
    literal: Optional[bytes] = None
    quoted: bool = False
    opaque: bool = False


class ImageShellLexer:
    """Read shell words and here-documents while retaining source spans."""

    def __init__(self, script, *, bash):
        self.script = script
        self.bash = bash
        self.position = 0

    def after_joins(self, position):
        while self.script.startswith(b'\\\n', position):
            position += 2
        return position

    def token(self):
        gap_start = self.position
        while True:
            self.position = self.after_joins(self.position)
            if self.position == len(self.script):
                return None
            if self.script[self.position] not in IMAGE_BLANKS:
                break
            self.position += 1
        if self.script[self.position] == ord('#'):
            end = self.script.find(b'\n', self.position)
            self.position = len(self.script) if end < 0 else end
            if end < 0:
                return None
        start = self.position
        first = self.script[start]
        if first not in IMAGE_METACHARACTERS:
            return self.word(start, gap_start)
        following = self.after_joins(start + 1)
        if first in b'<(>' and self.script.startswith(b'(', following):
            self.position = following + 1 if first != ord('(') else start + 1
            self.parentheses()
            value = self.script[start:self.position]
            return ImageShellToken(value, start, self.position, gap_start, value, opaque=True)
        for operator in IMAGE_OPERATORS:
            if operator[0] != first:
                continue
            end = start + 1
            for byte in operator[1:]:
                end = self.after_joins(end)
                if end == len(self.script) or self.script[end] != byte:
                    break
                end += 1
            else:
                self.position = end
                return ImageShellToken(operator, start, end, gap_start)
        raise ImageShellBoundary()

    def word(self, start, gap_start):
        spelling, literal = bytearray(), bytearray()
        quoted = opaque = False
        while self.position < len(self.script):
            self.position = self.after_joins(self.position)
            if self.position == len(self.script):
                break
            part = self.position
            first = self.script[part]
            following = self.after_joins(part + 1)
            if first == ord('(') and spelling and spelling[-1] in b'=@?*+!':
                self.position += 1
                self.parentheses()
                opaque = True
                value = self.script[part:self.position]
            elif first in IMAGE_BLANKS or first in IMAGE_METACHARACTERS:
                break
            elif first == ord('\\'):
                if part + 1 == len(self.script):
                    raise ImageShellBoundary()
                self.position += 2
                value = self.script[part + 1:self.position]
                quoted = True
            elif first == ord("'"):
                self.position += 1
                value = self.quoted_bytes(first)
                quoted = True
            elif first == ord('"'):
                self.position += 1
                value, expansion = self.double_quoted()
                quoted = True
                opaque |= expansion
            elif first == ord('$') and self.script.startswith(b"'", following):
                if not self.bash:
                    raise ImageShellBoundary()
                self.position = following + 1
                value, unknown = self.ansi_quoted()
                quoted = True
                opaque |= unknown
            elif self.bash and first == ord('$') and self.script.startswith(b'"', following):
                self.position = following + 1
                value, _ = self.double_quoted()
                quoted = opaque = True
            else:
                expansion = self.expansion()
                if expansion is None:
                    self.position += 1
                else:
                    opaque |= expansion
                value = self.script[part:self.position]
            spelling.extend(self.script[part:self.position])
            literal.extend(value)
        return ImageShellToken(bytes(spelling), start, self.position, gap_start,
                               bytes(literal), quoted, opaque)

    def quoted_bytes(self, quote, *, escape=False):
        start = self.position
        while self.position < len(self.script):
            byte = self.script[self.position]
            self.position += 1
            if byte == quote:
                return self.script[start:self.position - 1]
            if escape and byte == ord('\\'):
                self.position += 1
        raise ImageShellBoundary()

    def ansi_quoted(self):
        raw = self.quoted_bytes(ord("'"), escape=True)
        value = bytearray()
        position = 0
        while position < len(raw):
            byte = raw[position]
            position += 1
            if byte == ord('\\'):
                byte = raw[position]
                position += 1
                if byte not in b"'\\":  # Other ANSI escapes need shell-specific decoding.
                    return raw, True
            value.append(byte)
        return bytes(value), False

    def double_quoted(self):
        value = bytearray()
        opaque = False
        while self.position < len(self.script):
            start = self.position
            byte = self.script[start]
            if byte == ord('"'):
                self.position += 1
                return bytes(value), opaque
            if byte == ord('\\') and start + 1 < len(self.script):
                escaped = self.script[start + 1]
                if escaped in b'$"`\\\n':
                    self.position += 2
                    if escaped != ord('\n'):
                        value.append(escaped)
                    continue
            expansion = self.expansion()
            if expansion is None:
                self.position += 1
            else:
                opaque |= expansion
            value.extend(self.script[start:self.position])
        raise ImageShellBoundary()

    def expansion(self):
        byte = self.script[self.position]
        if byte == ord('`'):
            self.position += 1
            self.quoted_bytes(byte, escape=True)
            return True
        if byte == ord('$'):
            following = self.after_joins(self.position + 1)
            if self.script.startswith(b'(', following):
                self.position = following + 1
                self.parentheses()
                return True
            if self.script.startswith(b'{', following):
                self.position = following + 1
                self.parameter()
                return False
        return None

    def parentheses(self):
        depth = 1
        while depth:
            token = self.token()
            if token is None or token.spelling in (b'case', *IMAGE_HEREDOCS):
                raise ImageShellBoundary()
            depth += (token.spelling == b'(') - (token.spelling == b')')

    def parameter(self):
        depth = 1
        while depth:
            self.position = self.after_joins(self.position)
            if self.position == len(self.script):
                raise ImageShellBoundary()
            byte = self.script[self.position]
            self.position += 1
            if byte == ord('}'):
                depth -= 1
            elif byte in b"'\"`\\":
                raise ImageShellBoundary()
            elif byte == ord('$'):
                following = self.after_joins(self.position)
                if self.script.startswith(b'(', following):
                    raise ImageShellBoundary()
                if self.script.startswith(b'{', following):
                    self.position = following + 1
                    depth += 1

    def here_document(self, delimiter, *, strip_tabs):
        line = bytearray()
        while self.position < len(self.script):
            end = self.script.find(b'\n', self.position)
            part = self.script[self.position:] if end < 0 else self.script[self.position:end]
            self.position = len(self.script) if end < 0 else end + 1
            if (not delimiter.quoted and end >= 0
                    and (len(part) - len(part.rstrip(b'\\'))) % 2):
                line.extend(part[:-1])
                continue
            line.extend(part)
            if (line.lstrip(b'\t') if strip_tabs else line) == delimiter.literal:
                return
            line.clear()
        raise ImageShellBoundary()


def image_declaration_edits(words):
    command = words[0].literal
    arguments = words[1:]
    if command in (b'builtin', b'command') and arguments:
        command = arguments[0].literal
        arguments = arguments[1:]
    if command not in IMAGE_DECLARATIONS:
        return
    exported = command == b'export'
    parsing_options = True
    token_words = []
    other_names = False
    for argument in arguments:
        word = argument.literal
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
            yield from image_noop_words(words)


def image_remove_words(words):
    for word in words:
        yield word.start, word.end, b''


def image_noop_words(words):
    start, end = words[0].start, words[0].end
    replacement = b':'
    for word in words[1:]:
        if word.gap_start != end:
            yield start, end, replacement
            start = word.start
            replacement = b''
        end = word.end
    yield start, end, replacement


def image_command_edits(words):
    index = 0
    while index < len(words) and words[index].spelling in IMAGE_SHELL_PREFIXES:
        index += 1
    words = words[index:]
    token_words = []
    for index, raw in enumerate(words):
        assignment = IMAGE_ASSIGNMENT.match(raw.spelling)
        if assignment is None:
            yield from image_remove_words(token_words)
            yield from image_declaration_edits(words[index:])
            return
        if assignment[1] == IMAGE_TOKEN:
            token_words.append(raw)
    if token_words and len(token_words) == len(words):
        yield from image_noop_words(words)
    else:
        yield from image_remove_words(token_words)


def image_token_edits(lexer):
    words = []
    heredocs = []
    cases = []
    redirect = None
    conditional = opaque = False
    while True:
        token = lexer.token()
        if token is None:
            if not opaque:
                yield from image_command_edits(words)
            return
        value = token.spelling
        opaque |= token.opaque
        if conditional:
            conditional = value != b']]'
            continue
        if token.literal is not None:
            if redirect is not None:
                if redirect in IMAGE_HEREDOCS:
                    if token.opaque:
                        return
                    heredocs.append((token, redirect == b'<<-'))
                redirect = None
                continue
            if cases and cases[-1] == 'subject':
                cases[-1] = 'in'
                continue
            if cases and cases[-1] == 'in':
                if value == b'in':
                    cases[-1] = 'pattern'
                continue
            command_start = all(word.spelling in IMAGE_SHELL_PREFIXES for word in words)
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
            elif (value == b'{' and len(words) >= 2 and words[-2].spelling == b'function'
                  and all(word.spelling in IMAGE_SHELL_PREFIXES for word in words[:-2])):
                words.clear()
            else:
                words.append(token)
            continue
        if redirect in IMAGE_HEREDOCS:
            return
        if cases and cases[-1] == 'pattern':
            if value == b')':
                cases[-1] = 'body'
                opaque = False
        elif value.startswith((b'<', b'>', b'&>')):
            if (value[0] != ord('&') and words and words[-1].end == token.start
                    and IMAGE_REDIRECT_FD.fullmatch(words[-1].spelling)):
                words.pop()
            redirect = value
        else:
            if not opaque:
                yield from image_command_edits(words)
            words.clear()
            redirect = None
            opaque = False
            if cases and value in (b';;', b';&', b';;&'):
                cases[-1] = 'pattern'
        if value == b'\n' and heredocs:
            for delimiter, strip_tabs in heredocs:
                lexer.here_document(delimiter, strip_tabs=strip_tabs)
            heredocs.clear()


def image_without_token(script, *, bash):
    retained = []
    previous = 0
    try:
        for start, end, replacement in image_token_edits(ImageShellLexer(script, bash=bash)):
            retained.extend((script[previous:start], replacement))
            previous = end
    except ImageShellBoundary:
        pass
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
            scrubbed = image_without_token(contents, bash=name == '.bashrc')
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
