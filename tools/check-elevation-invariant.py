#!/usr/bin/env python3
# Elevation invariant guard.
#
# EasyKey's at-rest boundary is signature verification before elevation, not
# file location: the exe may live in any user-writable folder, and a swapped
# file only ever runs unelevated because every elevation path goes through
# Updater::launchElevatedVerified, which verifies the pinned signature on a
# held handle before the runas launch. This guard keeps that invariant true
# by construction: any elevation callsite outside the approved path fails.
#
# Rules over the scanned tree (comments stripped, strings honored):
#   - a "runas" verb literal may appear only in Updater.cpp, exactly once
#   - ShellExecuteEx may appear only in Updater.cpp
#   - __COMPAT_LAYER and TASK_RUNLEVEL_HIGHEST may appear nowhere
#   - ShellExecute's verb argument must be the literal "open" (or NULL)
#   - Updater::launchElevatedVerified() callers are exactly the allowlist
#     below; adding a caller is a deliberate act that updates this list
#
# Usage: check-elevation-invariant.py [-Root <dir>]   (default: Sources)
# Exit 0 = invariant holds; exit 1 = findings listed on stdout.
# SPDX-License-Identifier: GPL-3.0-only OR MIT

import re
import sys
from pathlib import Path

ALLOWED_CALLERS = ["main.cpp", "SettingsWindow.cpp"]
EXTENSIONS = {".cpp", ".h", ".hpp", ".c"}


def parse_args(argv):
    root = "Sources"
    i = 0
    while i < len(argv):
        arg = argv[i]
        low = arg.lower()
        if low in ("-root", "--root"):
            i += 1
            if i >= len(argv):
                raise ValueError("Missing value for -Root")
            root = argv[i]
        elif low.startswith("-root:") or low.startswith("--root:"):
            root = arg.split(":", 1)[1]
        elif low.startswith("-root=") or low.startswith("--root="):
            root = arg.split("=", 1)[1]
        elif low in ("-h", "-?", "--help"):
            print("Usage: check-elevation-invariant.py [-Root <dir>]   (default: Sources)")
            raise SystemExit(0)
        else:
            raise ValueError(f"Unknown argument: {arg}")
        i += 1
    return root


def strip_comments(text):
    out = []
    i = 0
    n = len(text)
    in_str = False
    in_char = False
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else "\0"
        if in_str:
            out.append(ch)
            if ch == "\\":
                if i + 1 < n:
                    out.append(nxt)
                    i += 1
            elif ch == '"':
                in_str = False
            i += 1
            continue
        if in_char:
            out.append(ch)
            if ch == "\\":
                if i + 1 < n:
                    out.append(nxt)
                    i += 1
            elif ch == "'":
                in_char = False
            i += 1
            continue
        if ch == '"':
            in_str = True
            out.append(ch)
            i += 1
            continue
        if ch == "'":
            in_char = True
            out.append(ch)
            i += 1
            continue
        if ch == "/" and nxt == "/":
            while i < n and text[i] != "\n":
                i += 1
            continue
        if ch == "/" and nxt == "*":
            i += 2
            while i + 1 < n and not (text[i] == "*" and text[i + 1] == "/"):
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            i += 2
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        root = parse_args(argv)
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        return 1

    root_path = Path(root)
    if not root_path.is_dir():
        print(f"Root not found: {root}", file=sys.stderr)
        return 1
    files = sorted(
        (p for p in root_path.rglob("*") if p.is_file() and p.suffix.lower() in EXTENSIONS),
        key=lambda p: str(p).lower(),
    )
    runas_in_updater = 0
    callers_found = []
    findings = []

    flags = re.IGNORECASE
    compat_re = re.compile(r"__COMPAT_LAYER", flags)
    runlevel_re = re.compile(r"TASK_RUNLEVEL_HIGHEST", flags)
    runas_re = re.compile(r'"runas"', flags)
    shellexecuteex_re = re.compile(r"ShellExecuteEx\s*\(", flags)
    shellexecute_re = re.compile(r"ShellExecute\s*\(", flags)
    openverb_re = re.compile(r'ShellExecute\s*\(\s*[^,]+,\s*(L|_T\s*\()?\s*"open"', flags)
    nullverb_re = re.compile(r"ShellExecute\s*\(\s*[^,]+,\s*NULL\s*,", flags)
    launcher_re = re.compile(r"Updater::launchElevatedVerified\s*\(\s*\)", flags)
    launcher_def_re = re.compile(r"bool\s+Updater::launchElevatedVerified", flags)

    for path in files:
        try:
            text = path.read_text(encoding="utf-8-sig", errors="replace")
        except OSError as exc:
            findings.append(f"{path}: unable to read file ({exc})")
            continue
        code = strip_comments(text)
        is_updater = path.name.lower() == "updater.cpp"
        lines = code.split("\n")
        for index, line in enumerate(lines):
            where = f"{path.resolve()}:{index + 1}"
            if compat_re.search(line):
                findings.append(f"{where} __COMPAT_LAYER is an elevation path outside the verified helper")
            if runlevel_re.search(line):
                findings.append(f"{where} TASK_RUNLEVEL_HIGHEST is an elevation path outside the verified helper")
            if runas_re.search(line):
                if is_updater:
                    runas_in_updater += 1
                else:
                    findings.append(f"{where} runas verb outside Updater.cpp")
            if shellexecuteex_re.search(line) and not is_updater:
                findings.append(f"{where} ShellExecuteEx outside Updater.cpp")
            if shellexecute_re.search(line):
                if not openverb_re.search(line) and not nullverb_re.search(line):
                    findings.append(f"{where} ShellExecute with a non-literal or non-open verb")
            if launcher_re.search(line) and not launcher_def_re.search(line):
                callers_found.append(path.name)
                if path.name not in ALLOWED_CALLERS:
                    findings.append(f"{where} launchElevatedVerified caller not on the allowlist ({path.name})")

    has_updater = any(p.name.lower() == "updater.cpp" for p in files)
    if has_updater:
        if runas_in_updater != 1:
            findings.append(f"Updater.cpp must contain exactly one runas verb literal (found {runas_in_updater})")
        for caller in ALLOWED_CALLERS:
            if caller not in callers_found:
                findings.append(f"approved caller {caller} no longer calls launchElevatedVerified; review the allowlist")

    if findings:
        print(f"ELEVATION INVARIANT VIOLATED ({len(findings)} finding(s)):")
        for finding in findings:
            print(f"  {finding}")
        return 1
    print(f"Elevation invariant holds under {root}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
