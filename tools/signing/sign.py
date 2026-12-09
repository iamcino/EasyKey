#!/usr/bin/env python3
# Signs a file with the EasyKey code signing certificate, timestamps it (RFC 3161) and verifies it.
#
# Local : uses the certificate in CurrentUser\My that matches docs\signing\EasyKey-codesign.cer.
# CI    : pass -PfxPath; the password is read from the EASYKEY_SIGN_PFX_PASSWORD environment variable.
# Each timestamp server is tried 3 times before the next one. No timestamp means failure.
# SPDX-License-Identifier: GPL-3.0-only OR MIT

import os
from pathlib import Path
import re
import subprocess
import sys
import time

from common import (
    DEFAULT_TIMESTAMP_URLS,
    find_cert,
    free_cert,
    get_pinned_thumbprint,
    get_signtool,
    import_pfx,
    remove_cert,
    store_close,
    store_open,
)


def parse_args(argv):
    values = {"path": None, "pfxpath": None, "expectedthumbprint": None, "timestampurl": []}
    keymap = {"path": "path", "pfxpath": "pfxpath", "expectedthumbprint": "expectedthumbprint", "timestampurl": "timestampurl"}
    i = 0
    while i < len(argv):
        arg = argv[i]
        low = arg.lower()
        if low in ("-h", "-?", "--help"):
            print("Usage: sign.py -Path <file> [-PfxPath <file>] [-ExpectedThumbprint <sha1>] [-TimestampUrl <url>[,<url>...]]")
            raise SystemExit(0)
        matched = False
        for key in keymap:
            name = "-" + key
            value = None
            if low == name or low == "-" + name:
                i += 1
                if i >= len(argv):
                    raise ValueError(f"Missing value for {arg}")
                value = argv[i]
                matched = True
            else:
                for sep in (":", "="):
                    prefix = name + sep
                    if low.startswith(prefix) or low.startswith("-" + prefix):
                        value = arg[len(prefix) + (1 if low.startswith("--") else 0):]
                        matched = True
                        break
            if matched:
                if key == "timestampurl":
                    values[key].extend(part for part in value.split(",") if part)
                else:
                    values[key] = value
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

    imported_cert = False
    pinned = None
    try:
        path = str(Path(args["path"]).resolve(strict=True))
        pinned = get_pinned_thumbprint()
        expected = args["expectedthumbprint"]
        if expected and expected.upper() != pinned:
            raise RuntimeError(f"Expected thumbprint {expected} does not match the committed public certificate ({pinned}).")
        urls = [u for u in args["timestampurl"] if u]
        if not urls:
            urls = list(DEFAULT_TIMESTAMP_URLS)
        for url in urls:
            if re.search(r"example\.(com|org|net)", url, re.IGNORECASE):
                raise RuntimeError(f"Refusing documentation-only domain as timestamp server: {url}")

        signtool = get_signtool()
        if args["pfxpath"]:
            password = os.environ.get("EASYKEY_SIGN_PFX_PASSWORD")
            if not password:
                raise RuntimeError("EASYKEY_SIGN_PFX_PASSWORD is not set.")
            # Import into the store and sign by thumbprint: the password never reaches
            # the signtool command line, where any process list could read it (A8-1).
            actual, imported_cert = import_pfx(args["pfxpath"], password, pinned, exportable=True)
        else:
            store = store_open()
            try:
                existing = find_cert(store, pinned)
                if not existing:
                    raise RuntimeError(f"Certificate {pinned} not found in CurrentUser\\My.")
                free_cert(existing)
            finally:
                store_close(store)

        signed = False
        try:
            for url in urls:
                for attempt in range(1, 4):
                    if signed:
                        break
                    result = subprocess.run([
                        signtool, "sign", "/fd", "sha256", "/tr", url, "/td", "sha256",
                        "/sha1", pinned, "/s", "My", path
                    ])
                    if result.returncode == 0:
                        signed = True
                        print(f"Signed and timestamped by {url}", flush=True)
                    else:
                        print(f"WARNING: Signing with timestamp server {url} failed (attempt {attempt} of 3)", file=sys.stderr)
                        time.sleep(2 * attempt)
                if signed:
                    break
            if not signed:
                raise RuntimeError("Signing failed on every timestamp server; not publishing an untimestamped file.")

            verify = subprocess.run([
                sys.executable, str(Path(__file__).with_name("verify.py")),
                "-Path", path, "-ExpectedThumbprint", pinned
            ])
            if verify.returncode != 0:
                raise RuntimeError(f"verify.py failed with exit code {verify.returncode}")
        finally:
            # The imported key lives in the store only for this signing run; a cert
            # that was already installed (the local route) stays.
            if imported_cert and pinned:
                store = store_open()
                try:
                    remove_cert(store, pinned, delete_key=True)
                finally:
                    store_close(store)
        return 0
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
