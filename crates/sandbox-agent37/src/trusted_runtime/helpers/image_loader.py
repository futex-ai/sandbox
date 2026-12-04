"""Run one embedded image helper with encoded arguments and a silent failure."""

import base64
import sys

try:
    source, entry, *arguments = sys.argv[1:]
    helpers = {}
    exec(compile(base64.b64decode(source, validate=True), '<image-helper>', 'exec'), helpers)
    result = helpers[entry](*(base64.b64decode(value, validate=True).decode('utf-8')
                              for value in arguments))
    sys.stdout.write(result)
    sys.stdout.flush()
except Exception:
    raise SystemExit(49) from None
