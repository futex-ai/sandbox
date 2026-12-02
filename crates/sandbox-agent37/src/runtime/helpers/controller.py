import sys
import json
import time


def controller_identity(name, inert, sample_clock=''):
    account = pwd.getpwuid(os.geteuid())
    if account.pw_uid == 0 or os.getuid() != account.pw_uid or account.pw_name != name:
        raise SystemExit(ACCOUNT_REFUSED)
    check_exec_tokens(inert)
    reply = {'home': account.pw_dir}
    if sample_clock:
        with open('/proc/sys/kernel/random/boot_id', encoding='ascii') as source:
            reply['resize_clock'] = {
                'boot_id': source.read().strip(),
                'boot_nanoseconds': time.clock_gettime_ns(time.CLOCK_BOOTTIME),
            }
    print(json.dumps(reply))


if __name__ == '__main__':
    try:
        controller_identity(*sys.argv[1:])
    except Exception:
        raise SystemExit(SELF_CHECK_FAILED)
