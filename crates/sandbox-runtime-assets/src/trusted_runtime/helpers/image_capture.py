"""Drain image command output and publish only its capture and exit facts."""

import subprocess
import sys


def run(limit, script):
    tail = bytearray()
    truncated = False
    reported = 0
    with subprocess.Popen(
        ["/bin/sh", "-c", script],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    ) as shell:
        while chunk := shell.stdout.read1(16384):
            tail.extend(chunk)
            if len(tail) > limit:
                del tail[:-limit]
                truncated = True
            # One zero per retained byte, plus one on truncation. Send counts
            # while draining so a deadline can preserve partial capture facts.
            count = len(tail) + int(truncated)
            if count > reported:
                sys.stdout.buffer.write(bytes(count - reported))
                sys.stdout.buffer.flush()
                reported = count
        return shell.wait()


try:
    status = run(int(sys.argv[1]), sys.argv[2])
except (OSError, ValueError):
    raise SystemExit(1) from None
print(status, file=sys.stderr, flush=True)
