#!/usr/bin/env python3
# Verifies the Authenticode signature of a file against the pinned EasyKey certificate.
#
# Fails when the file is unsigned, its hash does not match, the signer is not the pinned
# certificate, or there is no timestamp. A self-signed root that this machine does not trust
# is accepted (status UnknownError/NotTrusted) because the thumbprint pin is the real check.
# With -JsonPath, writes signature.json.
# SPDX-License-Identifier: GPL-3.0-only OR MIT

import json
from pathlib import Path
import sys

from common import get_pinned_thumbprint, verify_signature


def parse_args(argv):
    values = {"path": None, "expectedthumbprint": None, "jsonpath": None}
    i = 0
    while i < len(argv):
        arg = argv[i]
        low = arg.lower()
        if low in ("-h", "-?", "--help"):
            print("Usage: verify.py -Path <file> [-ExpectedThumbprint <sha1>] [-JsonPath <file>]")
            raise SystemExit(0)
        matched = False
        for key in values:
            name = "-" + key
            if low == name or low == "-" + name:
                i += 1
                if i >= len(argv):
                    raise ValueError(f"Missing value for {arg}")
                values[key] = argv[i]
                matched = True
                break
            for sep in (":", "="):
                prefix = name + sep
                if low.startswith(prefix) or low.startswith("-" + prefix):
                    values[key] = arg[len(prefix) + (1 if low.startswith("--") else 0):]
                    matched = True
                    break
            if matched:
                break
        if not matched:
            raise ValueError(f"Unknown argument: {arg}")
        i += 1
    if not values["path"]:
        raise ValueError("Missing mandatory argument: -Path")
    return values


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_args(argv)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1

    try:
        path = str(Path(args["path"]).resolve(strict=True))
        pinned = get_pinned_thumbprint()
        expected = args["expectedthumbprint"]
        if expected and expected.upper() != pinned:
            raise RuntimeError(f"Expected thumbprint {expected} does not match the committed public certificate ({pinned}).")

        info = verify_signature(path, pinned)
        print(f"Signature OK: {path}")
        print(f"  Signer     : {info['signer']}")
        print(f"  Thumbprint : {info['thumbprintSha1']}")
        print(f"  Timestamp  : {info['timestampAuthority']}")
        print(f"  Status     : {info['status']} (self-signed roots are only trusted where installed)")

        if args["jsonpath"]:
            out = {
                "file": info["file"],
                "sha256": info["sha256"],
                "signer": info["signer"],
                "thumbprintSha1": info["thumbprintSha1"],
                "keyAlgorithm": info["keyAlgorithm"],
                "signatureAlgorithm": info["signatureAlgorithm"],
                "certificateNotAfter": info["certificateNotAfter"],
                "selfSigned": info["selfSigned"],
                "timestampAuthority": info["timestampAuthority"],
                "status": info["status"],
                "verifiedAt": info["verifiedAt"],
            }
            Path(args["jsonpath"]).write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8")
            print(f"Wrote {args['jsonpath']}")
        return 0
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
