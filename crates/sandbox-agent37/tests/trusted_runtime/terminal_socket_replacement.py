"""Substitute a root socket with the wrong PID and check for input disclosure."""

import os
import signal
import socket
import sys

path = sys.argv[1]
original = path + '.original'
signal.alarm(15)
os.rename(path, original)
try:
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        listener.bind(path)
        os.chmod(path, 0o600)
        listener.listen()
        listener.settimeout(10)
        os.write(1, b'ready')
        connection, _ = listener.accept()
        with connection:
            connection.settimeout(10)
            assert connection.recv(1) == b''
finally:
    os.rename(original, path)
