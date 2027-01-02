"""Edit JSON tokens in place in memory, then exchange files in one directory."""
import ctypes
import fcntl
import json
import os
import re
import secrets
import stat
import sys
from contextlib import contextmanager
from pathlib import Path


class Refusal(Exception):
    pass


class Changed(Refusal):
    """Somebody else saved the file first. Nothing of this edit is in it."""


def unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate key")
    return obj


def invalid(value):
    raise ValueError(value)


def parse(text):
    return json.loads(text, object_pairs_hook=unique, parse_constant=invalid)


REMOVE = object()


def patch(text, edits):
    # JSON has already been validated. Track offsets even for escaped keys,
    # repeated values and numbers that would lose precision on serialization.
    tokens = iter(re.finditer(r'"(?:[^"\\]|\\.)*"|[{}\[\],:]|[^\s{}\[\],:"]+', text))
    changes = []

    def visit(path, token):
        start = token.start()
        if token[0] in ("{", "["):
            obj = token[0] == "{"
            token = next(tokens)
            i = 0
            comma = None
            while token[0] not in ("}", "]"):
                member = token.start()
                key = json.loads(token[0]) if obj else i
                if obj:
                    next(tokens)  # colon
                    token = next(tokens)
                sub = (*path, key)
                remove = edits.get(sub) is REMOVE
                if remove:
                    del edits[sub]
                visit(sub, token)
                i += 1
                token = next(tokens)
                if remove:
                    if token[0] == ",":
                        changes.append((member, token.end(), ""))
                    else:
                        first = member if comma is None else comma
                        changes.append((first, len(text[:token.start()].rstrip()), ""))
                if token[0] == ",":
                    comma = token.start()
                    token = next(tokens)
            if path in edits and callable(edits[path]):
                end = len(text[:token.start()].rstrip())
                changes.append((end, end, edits.pop(path)(i)))
        if path in edits:
            changes.append((start, token.end(), json.dumps(edits.pop(path))))

    visit((), next(tokens))
    if edits:
        raise ValueError("missing edit")
    for start, end, value in sorted(changes, reverse=True):
        text = text[:start] + value + text[end:]
    parse(text)
    return text


@contextmanager
def directory(path, writing=False):
    flags = os.O_DIRECTORY | os.O_NOFOLLOW
    fd = os.open("/", flags)
    try:
        for part in Path(path).parent.parts[1:]:
            child = os.open(part, flags, dir_fd=fd)
            os.close(fd)
            fd = child
        if writing:
            fcntl.flock(fd, fcntl.LOCK_EX)
        yield fd
    finally:
        os.close(fd)


def snapshot(fd, name):
    for _ in range(5):
        with os.fdopen(os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK,
                               dir_fd=fd), "rb") as source:
            info = os.fstat(source.fileno())
            # A save by rename replaced it since it was opened, so the new one is there now.
            if info.st_nlink == 0:
                continue
            if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                raise Refusal("Use a regular file without hard links.")
            return source.read().decode(), info
    raise Changed("The file never rests.")


def exchange(fd, first, second):
    # Darwin RENAME_SWAP and Linux RENAME_EXCHANGE are both 0x2.
    libc = ctypes.CDLL(None, use_errno=True)
    rename = libc.renameatx_np if sys.platform == "darwin" else libc.renameat2
    if rename(fd, os.fsencode(first), fd, os.fsencode(second), 2) != 0:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code))


def check_exchange(fd, temp):
    # Test two empty names on this volume before writing any content.
    probe = ".orchard-" + secrets.token_hex(12)
    os.close(os.open(probe, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600, dir_fd=fd))
    try:
        exchange(fd, temp, probe)
        exchange(fd, temp, probe)
    except (AttributeError, OSError):
        raise Refusal("Orchard cannot safely replace files in this folder. Nothing was saved.")
    finally:
        os.unlink(probe, dir_fd=fd)


def install(fd, name, before, info, after):
    if info.st_uid != os.geteuid() or info.st_mode & 0o7000:
        raise Refusal("Only ordinary files owned by this account can be replaced.")
    temp = ".orchard-" + secrets.token_hex(12)
    out = os.open(temp, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600, dir_fd=fd)
    cleanup = True
    try:
        with os.fdopen(out, "wb") as stream:
            check_exchange(fd, temp)
            stream.write(after.encode())
            stream.flush()
            os.fchown(out, -1, info.st_gid)
            os.fchmod(out, stat.S_IMODE(info.st_mode))
            os.fsync(out)
        current, latest = snapshot(fd, name)
        if (current != before or not os.path.samestat(info, latest)
                or latest.st_ctime_ns != info.st_ctime_ns):
            raise Changed("The file changed during this edit.")
        # Linux has no replace-if-version. Keep the displaced inode if a
        # non-locking writer beat us between the final read and the swap.
        exchange(fd, temp, name)
        cleanup = False
        try:
            old, displaced = snapshot(fd, temp)
            if old != before or not os.path.samestat(info, displaced):
                raise Refusal()
            os.unlink(temp, dir_fd=fd)
            os.fsync(fd)
        except (OSError, ValueError, Refusal):
            return {"unsure": f"Check the saved file and look for a copy named {temp} in the same folder."}
    finally:
        if cleanup:
            os.unlink(temp, dir_fd=fd)
