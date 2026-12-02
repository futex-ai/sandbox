import os
import sys

try:
    os.chdir(sys.argv[1])
    os.execvpe(sys.argv[2], sys.argv[2:], os.environ)
except (OSError, ValueError):
    raise SystemExit(126)
