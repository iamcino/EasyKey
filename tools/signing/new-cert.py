#!/usr/bin/env python3
# Creates the EasyKey self-signed code signing certificate (ECDSA P-256, SHA-256, 2 years). Run once.
#
# - Private key: CurrentUser\My (re-imported as non-exportable) and .signing\EasyKey-codesign.pfx
#   (password protected, for CI). .signing\ is git-ignored.
# - PFX password: random, stored with DPAPI under %LOCALAPPDATA%\EasyKey-signing, never printed.
# - Public certificate: docs\signing\EasyKey-codesign.cer (commit this one).
#
# A self-signed certificate does not remove SmartScreen or "Unknown publisher" warnings for other
# users; Windows only trusts certificates from CAs in the Microsoft Trusted Root Program.
# SPDX-License-Identifier: GPL-3.0-only OR MIT

from datetime import datetime, timezone
import sys

from common import LOCAL_PFX_PATH, PASSWORD_PATH, PUBLIC_CERT_PATH, SIGNING_DIR, create_certificate


def parse_args(argv):
    values = {"subject": "CN=EasyKey, O=Cino, OU=EasyKey - Bo go tieng Viet, C=VN", "years": 2, "force": False}
    i = 0
    while i < len(argv):
        arg = argv[i]
        low = arg.lower()
        if low in ("-h", "-?", "--help"):
            print("Usage: new-cert.py [-Subject <subject>] [-Years <count>] [-Force]")
            raise SystemExit(0)
        if low in ("-force", "--force"):
            values["force"] = True
        elif low in ("-subject", "--subject", "-years", "--years"):
            key = "subject" if "subject" in low else "years"
            i += 1
            if i >= len(argv):
                raise ValueError(f"Missing value for {arg}")
            values[key] = argv[i]
        elif low.startswith("-subject:") or low.startswith("--subject:") or low.startswith("-subject=") or low.startswith("--subject="):
            values["subject"] = arg.split(":" if ":" in arg else "=", 1)[1]
        elif low.startswith("-years:") or low.startswith("--years:") or low.startswith("-years=") or low.startswith("--years="):
            values["years"] = arg.split(":" if ":" in arg else "=", 1)[1]
        else:
            raise ValueError(f"Unknown argument: {arg}")
        i += 1
    try:
        values["years"] = int(values["years"])
    except (TypeError, ValueError):
        raise ValueError("Years must be an integer")
    return values


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_args(argv)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1

    try:
        if (LOCAL_PFX_PATH.exists() or PUBLIC_CERT_PATH.exists()) and not args["force"]:
            raise RuntimeError("A signing certificate already exists. Use -Force only when rotating it on purpose.")

        SIGNING_DIR.mkdir(parents=True, exist_ok=True)
        PUBLIC_CERT_PATH.parent.mkdir(parents=True, exist_ok=True)
        PASSWORD_PATH.parent.mkdir(parents=True, exist_ok=True)

        details = create_certificate(args["subject"], args["years"], PUBLIC_CERT_PATH, LOCAL_PFX_PATH, PASSWORD_PATH)
        thumbprint = details["thumbprintSha1"]
        expiry = datetime.strptime(details["certificateNotAfter"], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc).astimezone()
        print("Created code signing certificate")
        print(f"  Subject    : {details['signer']}")
        print(f"  Thumbprint : {thumbprint}")
        print(f"  Valid until: {expiry:%Y-%m-%d}")
        print(f"  Public cert: {PUBLIC_CERT_PATH} (commit)")
        print(f"  PFX        : {LOCAL_PFX_PATH} (never commit)")
        print(f"Set the GitHub variable EASYKEY_EXPECTED_THUMBPRINT to {thumbprint}")
        print("Run tools\\signing\\ci-secrets.py to copy the CI secrets to the clipboard.")
        return 0
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
