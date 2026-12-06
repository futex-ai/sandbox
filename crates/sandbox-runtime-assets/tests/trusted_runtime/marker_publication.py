import os
import sys

loader, marker, *loader_args = sys.argv[1:]
write = os.write


def observe_partial_write(fd, data):
    os.write = write
    written = write(fd, data[:1])
    try:
        with open(marker, 'rb') as source:
            visible = source.read(64)
    except FileNotFoundError:
        print('absent')
    else:
        print(f'visible with {len(visible)} bytes')
    return written


os.write = observe_partial_write
sys.argv = [sys.argv[0], *loader_args]
exec(compile(loader, '<production-loader>', 'exec'), {'__name__': '__main__'})
