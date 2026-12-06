#!/usr/bin/env python3
import sys
import os
import re
import argparse


def read_text(root, rel):
    path = os.path.join(root, rel)
    if not os.path.exists(path):
        return None
    with open(path, "rb") as f:
        data = f.read()
    # strip BOM if present
    if data.startswith(b"\xef\xbb\xbf"):
        data = data[3:]
    return data.decode("utf-8")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=".")
    args = parser.parse_args()
    root = args.root

    mismatches = []

    # version.json
    vj_text = read_text(root, "version.json")
    if vj_text is None:
        mismatches.append("version.json: file missing")
        ref = None
        code = None
    else:
        m = re.search(r'"versionName"\s*:\s*"([^"]*)"', vj_text)
        if not m:
            mismatches.append("version.json: versionName not found")
            ref = None
        else:
            ref = m.group(1)
        mc = re.search(r'"versionCode"\s*:\s*(\d+)', vj_text)
        if not mc:
            mismatches.append("version.json: versionCode not found")
            code = None
        else:
            code = int(mc.group(1))
            if code <= 0:
                mismatches.append("version.json: versionCode not positive (" + str(code) + ")")

    # rc
    rc_rel = os.path.join("Sources", "EasyKey", "win32", "EasyKey", "EasyKey", "EasyKey.rc")
    rc_text = read_text(root, rc_rel)
    if rc_text is not None and ref is not None:
        comma = ref.replace(".", ",") + ",0"
        dot = ref + ".0"
        # FILEVERSION
        fv = re.findall(r"FILEVERSION\s+(\d+,\d+,\d+,\d+)", rc_text)
        if len(fv) < 1:
            mismatches.append("EasyKey.rc: FILEVERSION not found")
        else:
            for v in fv:
                if v != comma:
                    mismatches.append("EasyKey.rc: FILEVERSION " + v + " != " + comma)
        # PRODUCTVERSION
        pv = re.findall(r"PRODUCTVERSION\s+(\d+,\d+,\d+,\d+)", rc_text)
        if len(pv) < 1:
            mismatches.append("EasyKey.rc: PRODUCTVERSION not found")
        else:
            for v in pv:
                if v != comma:
                    mismatches.append("EasyKey.rc: PRODUCTVERSION " + v + " != " + comma)
        # FileVersion string
        fvs = re.findall(r'"FileVersion"\s*,\s*"([^"]*)"', rc_text)
        if len(fvs) < 1:
            mismatches.append("EasyKey.rc: FileVersion string not found")
        else:
            for v in fvs:
                if v != dot:
                    mismatches.append("EasyKey.rc: FileVersion string " + v + " != " + dot)
        # ProductVersion string
        pvs = re.findall(r'"ProductVersion"\s*,\s*"([^"]*)"', rc_text)
        if len(pvs) < 1:
            mismatches.append("EasyKey.rc: ProductVersion string not found")
        else:
            for v in pvs:
                if v != dot:
                    mismatches.append("EasyKey.rc: ProductVersion string " + v + " != " + dot)
    elif rc_text is None:
        # only report if file expected? skip if missing
        pass

    # changelogs
    for cl in ("CHANGELOG.md", "CHANGELOG.en.md"):
        cl_text = read_text(root, cl)
        if cl_text is None:
            continue
        m = re.search(r"^## (\S+) - (\d{4}-\d{2}-\d{2})", cl_text, re.MULTILINE)
        if not m:
            mismatches.append(cl + ": top version heading not found")
        else:
            top_ver = m.group(1)
            if ref is not None and top_ver != ref:
                mismatches.append(cl + ": top version " + top_ver + " != " + ref)
            # top version section must not contain the TODO placeholder bullet
            start = m.end()
            nxt = re.search(r"^## ", cl_text[start:], re.MULTILINE)
            section = cl_text[start:] if nxt is None else cl_text[start:start + nxt.start()]
            if "TODO" in section:
                mismatches.append(cl + ": top version section contains TODO placeholder")

    # AppDelegate.cpp WHATS_NEW
    ad_rel = os.path.join("Sources", "EasyKey", "win32", "EasyKey", "EasyKey", "AppDelegate.cpp")
    ad_text = read_text(root, ad_rel)
    if ad_text is not None:
        for macro in ("WHATS_NEW_VI", "WHATS_NEW_EN"):
            mm = re.search(r"#define\s+" + macro + r"\s+L\"(.*)\"", ad_text)
            if not mm:
                mismatches.append("AppDelegate.cpp: " + macro + " not found")
            else:
                val = mm.group(1)
                if val.strip() == "":
                    mismatches.append("AppDelegate.cpp: " + macro + " is empty")
                if "TODO" in val:
                    mismatches.append("AppDelegate.cpp: " + macro + " contains TODO marker")
                for tok in re.findall(r"\{[^}]*\}", val):
                    if tok != "{version}":
                        mismatches.append("AppDelegate.cpp: " + macro + " contains unknown token " + tok)

    # DESIGN.md / DESIGN.en.md header
    for d in ("docs/DESIGN.md", "docs/DESIGN.en.md"):
        d_text = read_text(root, d)
        if d_text is None:
            continue
        m = re.search(r"versionName\s+([\d.]+),\s*versionCode\s+(\d+)", d_text)
        if m:
            if ref is not None and m.group(1) != ref:
                mismatches.append(d + ": header version " + m.group(1) + " != " + ref)

    if mismatches:
        for mm in mismatches:
            print(mm)
        sys.exit(1)
    else:
        print("Version consistency: PASS (reference " + (ref or "") + ")")
        sys.exit(0)


if __name__ == "__main__":
    main()
