#!/usr/bin/env python3
# Trusts (or with -Remove, untrusts) the EasyKey signing certificate for the current Windows user.
#
# Developer machines only. Imports docs\signing\EasyKey-codesign.cer into CurrentUser\Root and
# CurrentUser\TrustedPublisher. Windows asks for confirmation when adding a root.
# Never ask other people to do this: anyone holding the private key could then sign code their
# machine trusts.
# SPDX-License-Identifier: GPL-3.0-only OR MIT

import sys

from common import PUBLIC_CERT_PATH, add_cert, free_cert, get_pinned_thumbprint, load_cert, remove_cert, store_close, store_open


def parse_args(argv):
    remove = False
    for arg in argv:
        low = arg.lower()
        if low in ("-h", "-?", "--help"):
            print("Usage: trust-dev.py [-Remove]")
            raise SystemExit(0)
        if low in ("-remove", "--remove"):
            remove = True
        else:
            raise ValueError(f"Unknown argument: {arg}")
    return remove


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        remove = parse_args(argv)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1

    try:
        thumbprint = get_pinned_thumbprint()
        for store_name in ("Root", "TrustedPublisher"):
            store = store_open(store_name)
            try:
                if remove:
                    if remove_cert(store, thumbprint):
                        print(f"Removed {thumbprint} from CurrentUser\\{store_name}")
                else:
                    cert = load_cert(PUBLIC_CERT_PATH)
                    try:
                        add_cert(store, cert)
                    finally:
                        free_cert(cert)
                    print(f"Trusted {thumbprint} in CurrentUser\\{store_name}")
            finally:
                store_close(store)
        return 0
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
