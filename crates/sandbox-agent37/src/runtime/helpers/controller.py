import sys
import json


def controller_identity(name, inert):
    account = pwd.getpwuid(os.geteuid())
    if account.pw_uid == 0 or os.getuid() != account.pw_uid or account.pw_name != name:
        raise SystemExit(ACCOUNT_REFUSED)
    check_exec_tokens(inert)
    print(json.dumps({'home': account.pw_dir}))


if __name__ == '__main__':
    try:
        controller_identity(*sys.argv[1:])
    except Exception:
        raise SystemExit(SELF_CHECK_FAILED)
