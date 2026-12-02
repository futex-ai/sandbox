
# This source runs after the copied process source in the digest-bound resize bundle.

pinned_wait_marker = wait_marker
pinned_handoff = handoff


def resize_remaining():
    remaining = bundle['resize_cutoff']['boot_nanoseconds'] - time.clock_gettime_ns(time.CLOCK_BOOTTIME)
    if remaining <= 0:
        raise TimeoutError()
    return remaining / 1_000_000_000


def wait_marker(name, until):
    if name != 'release':
        return pinned_wait_marker(name, until)
    with open('/proc/sys/kernel/random/boot_id', encoding='ascii') as source:
        if source.read().strip() != bundle['resize_cutoff']['boot_id']:
            raise ValueError()
    until = min(until, time.monotonic() + resize_remaining())
    pinned_wait_marker(name, until)
    resize_remaining()


def handoff():
    pinned_handoff()
    resize_remaining()


def terminate_group():
    # Killing the resize supervisor would leave its separately grouped helper running.
    pass
