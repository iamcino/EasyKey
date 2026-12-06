#!/usr/bin/env python3
import sys
import re
import os

ROOT = os.getcwd()


def fail(msg):
    print("ERROR: " + msg)
    sys.exit(1)


def read_bytes(path):
    with open(path, "rb") as f:
        return f.read()


def write_bytes(path, data):
    with open(path, "wb") as f:
        f.write(data)


def split_bom(data):
    if data.startswith(b"\xef\xbb\xbf"):
        return True, data[3:]
    return False, data


def decode(data):
    has_bom, body = split_bom(data)
    text = body.decode("utf-8")
    return has_bom, text


def encode(has_bom, text):
    body = text.encode("utf-8")
    if has_bom:
        return b"\xef\xbb\xbf" + body
    return body


def detect_nl(text):
    if "\r\n" in text:
        return "\r\n"
    return "\n"


def bump_version_json(version, code):
    path = os.path.join(ROOT, "version.json")
    data = read_bytes(path)
    has_bom, text = decode(data)
    # versionName
    pat_name = re.compile(r'("versionName"\s*:\s*")[^"]*(")')
    if len(pat_name.findall(text)) != 1:
        fail("version.json: versionName pattern not found exactly once")
    text = pat_name.sub(lambda m: m.group(1) + version + m.group(2), text, count=1)
    # versionCode
    pat_code = re.compile(r'("versionCode"\s*:\s*)\d+')
    if len(pat_code.findall(text)) != 1:
        fail("version.json: versionCode pattern not found exactly once")
    text = pat_code.sub(lambda m: m.group(1) + str(code), text, count=1)
    write_bytes(path, encode(has_bom, text))
    print("version.json: updated versionName=" + version + " versionCode=" + str(code))


def bump_rc(version, code):
    path = os.path.join(ROOT, "Sources", "EasyKey", "win32", "EasyKey", "EasyKey", "EasyKey.rc")
    data = read_bytes(path)
    has_bom, text = decode(data)
    parts = version.split(".")
    while len(parts) < 3:
        parts.append("0")
    comma = ",".join(parts[:3]) + ",0"
    dot = version + ".0"
    # FILEVERSION
    pat_fv = re.compile(r"FILEVERSION\s+\d+,\d+,\d+,\d+")
    if len(pat_fv.findall(text)) != 1:
        fail("EasyKey.rc: FILEVERSION pattern not found exactly once")
    text = pat_fv.sub("FILEVERSION " + comma, text, count=1)
    # PRODUCTVERSION
    pat_pv = re.compile(r"PRODUCTVERSION\s+\d+,\d+,\d+,\d+")
    if len(pat_pv.findall(text)) != 1:
        fail("EasyKey.rc: PRODUCTVERSION pattern not found exactly once")
    text = pat_pv.sub("PRODUCTVERSION " + comma, text, count=1)
    # FileVersion string
    pat_fvs = re.compile(r'("FileVersion"\s*,\s*")[^"]*(")')
    if len(pat_fvs.findall(text)) != 1:
        fail("EasyKey.rc: FileVersion string pattern not found exactly once")
    text = pat_fvs.sub(lambda m: m.group(1) + dot + m.group(2), text, count=1)
    # ProductVersion string
    pat_pvs = re.compile(r'("ProductVersion"\s*,\s*")[^"]*(")')
    if len(pat_pvs.findall(text)) != 1:
        fail("EasyKey.rc: ProductVersion string pattern not found exactly once")
    text = pat_pvs.sub(lambda m: m.group(1) + dot + m.group(2), text, count=1)
    write_bytes(path, encode(has_bom, text))
    print("EasyKey.rc: updated FILEVERSION/PRODUCTVERSION=" + comma + " FileVersion/ProductVersion=" + dot)


def bump_changelog(path, version, date):
    full = os.path.join(ROOT, path)
    data = read_bytes(full)
    has_bom, text = decode(data)
    nl = detect_nl(text)
    pat = re.compile(r"^## \d+\.\d+\.\d+ - \d{4}-\d{2}-\d{2}", re.MULTILINE)
    m = pat.search(text)
    if not m:
        fail(path + ": top version heading not found")
    new_block = "## " + version + " - " + date + nl + nl + "- TODO: author release notes." + nl + nl
    text = text[:m.start()] + new_block + text[m.start():]
    write_bytes(full, encode(has_bom, text))
    print(path + ": inserted heading " + version + " - " + date)


def bump_design(path, version, code):
    full = os.path.join(ROOT, path)
    data = read_bytes(full)
    has_bom, text = decode(data)
    pat = re.compile(r"(versionName\s+)[\d.]+(,\s*versionCode\s+)\d+")
    if len(pat.findall(text)) != 1:
        fail(path + ": version header pattern not found exactly once")
    text = pat.sub(lambda m: m.group(1) + version + m.group(2) + str(code), text, count=1)
    write_bytes(full, encode(has_bom, text))
    print(path + ": updated header version=" + version + " code=" + str(code))


def bump_whats_new(version):
    path = os.path.join(ROOT, "Sources", "EasyKey", "win32", "EasyKey", "EasyKey", "AppDelegate.cpp")
    data = read_bytes(path)
    has_bom, text = decode(data)
    placeholder = "TODO: author what's new for " + version + "."
    for macro in ("WHATS_NEW_VI", "WHATS_NEW_EN"):
        pat = re.compile(r"(#define\s+" + macro + r"\s+L\")[^\"]*(\")")
        if len(pat.findall(text)) != 1:
            fail("AppDelegate.cpp: " + macro + " pattern not found exactly once")
        text = pat.sub(lambda m: m.group(1) + placeholder + m.group(2), text, count=1)
    write_bytes(path, encode(has_bom, text))
    print("AppDelegate.cpp: WHATS_NEW_VI/WHATS_NEW_EN placeholder=" + placeholder)


def main():
    if len(sys.argv) != 4:
        print("Usage: python tools/bump-version.py <version> <code> <date>")
        sys.exit(2)
    version = sys.argv[1]
    code = sys.argv[2]
    date = sys.argv[3]
    bump_version_json(version, code)
    bump_rc(version, code)
    bump_changelog("CHANGELOG.md", version, date)
    bump_changelog("CHANGELOG.en.md", version, date)
    bump_whats_new(version)
    # DESIGN: mirror finding - update if mechanical header exists
    for p in ("docs/DESIGN.md", "docs/DESIGN.en.md"):
        full = os.path.join(ROOT, p)
        if not os.path.exists(full):
            print(p + ": file missing, skip")
            continue
        data = read_bytes(full)
        _, text = decode(data)
        pat = re.compile(r"(versionName\s+)[\d.]+(,\s*versionCode\s+)\d+")
        if len(pat.findall(text)) != 1:
            print(p + ": no mechanical header found, skip")
            continue
        bump_design(p, version, code)


if __name__ == "__main__":
    main()
