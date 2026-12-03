"""Run the production loader with time advanced at socket or PTY events."""

import selectors
import socket
import struct
import time


def run(loader, peer, expires, budget_ms):
    real_monotonic = time.monotonic
    budget = budget_ms / 1000
    payload_start = real_monotonic()
    cutoff = payload_start + budget
    now = payload_start if peer == 'sender' else None
    watching = peer == 'supervisor'
    header = bytearray()
    header_size = None

    def advance():
        nonlocal now
        now = cutoff if expires else payload_start + 1.5

    class ClockedSocket(socket.socket):
        def shutdown(self, how):
            super().shutdown(how)
            if peer == 'sender':
                advance()

        def recv(self, size):
            nonlocal header_size, payload_start, cutoff, now
            data = super().recv(size)
            if watching and now is None:
                if header_size is None:
                    header_size = size
                header.extend(data)
                if len(header) == header_size:
                    payload_start = now = real_monotonic()
                    # The original header has only the terminal ID and size.
                    cutoff = (struct.unpack('!d', header[-8:])[0] if header_size == 48
                              else payload_start + budget)
            return data

        def __exit__(self, *error):
            nonlocal now, watching
            super().__exit__(*error)
            if watching and header_size is not None:
                watching = False
                now = None

    class ClockedSelector(selectors.DefaultSelector):
        def select(self, timeout=None):
            ready = super().select(timeout)
            if watching and any(mask & selectors.EVENT_WRITE for _, mask in ready):
                advance()
            return ready

    time.monotonic = lambda: real_monotonic() if now is None else now
    socket.socket = ClockedSocket
    selectors.DefaultSelector = ClockedSelector
    exec(compile(loader, '<production-loader>', 'exec'), {'__name__': '__main__'})
