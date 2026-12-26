#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Author guard: every commit in a push range must be authored by Cino.

Every commit entering main is authored by the owner under one of the house addresses. The committer is an owner identity or the
GitHub web-flow committer of a squash merge whose author is the owner;
an owner committer never cures a foreign author. Exit 0 only when the range is clean
(an empty range prints its count and exits 0). Exit 1 names each
offending commit. Exit 2 on usage/git errors, never exit 0 on error.
Git output is captured as bytes and decoded UTF-8 explicitly.
"""
import hashlib
import subprocess
import sys

# The owner's name with each house address, and the name web merges write.
# This repository is public, so the addresses stand here only as digests; a
# commit is made with the noreply address. `digest` makes one for a new address.
OWNER_NOREPLY = "3177672+iamcino@users.noreply.github.com"
OWNER_IDENTITIES = {("Cino", OWNER_NOREPLY), ("iamcino", OWNER_NOREPLY)}
OWNER_DIGESTS = {
    "34c36e89d6e09d49ebf3ac748feb94d47a6b01aa7aa5586f106aa606db2e9ae1",
    "a0d19e13e9f975be07be9d23753842cd4cdbce57ea1a5f0e5cb1b9775381023b",
    "0c41defe83a49db7131f093178d62884350a02d4e66a05c41756306aa59c0f24",
    "8b3ab58354e0a736bd3cde4615f0b35311ab07e9452df793bb61d59186806b05",
    "b7e871ddfe688718892ca085dfeb67e6883c51d0fa68c100fcd18f6827abb663",
    "f584c40b3fc6dd6b29c278ae1188f67b3e9bac050f94795ba91077f434d8e9b9",
    "1bf0526f07a4c6e2f19007ec9fc4afc6854f14f4c52ff4af2a0e1d77d9a10a70",
}


def digest(name, email):
    text = "easykey author guard\0%s\0%s" % (name, email)
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def is_owner(name, email):
    return (name, email) in OWNER_IDENTITIES or digest(name, email) in OWNER_DIGESTS


# Committer of a GitHub web squash-merge; acceptable only because the
# author check binds the commit to the owner first.
WEB_FLOW_COMMITTER = ("GitHub", "noreply@github.com")


def author_ok(name, email):
    return is_owner(name, email)


def committer_ok(name, email):
    return is_owner(name, email) or (name, email) == WEB_FLOW_COMMITTER

USAGE = "usage: assert_main_authors.py <old>..<new>"


def git_log(range_expr):
    proc = subprocess.run(
        ["git", "log", range_expr, "--format=%H%x00%an%x00%ae%x00%cn%x00%ce%x1e"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return proc.returncode, proc.stdout, proc.stderr


def main(argv):
    if len(argv) != 2 or argv[1] in ("-h", "--help"):
        print(USAGE, file=sys.stderr)
        return 2
    range_expr = argv[1]
    # Both ends must be named: git reads a missing one as HEAD, and "..HEAD"
    # would then check nothing and pass.
    old, dots, new = range_expr.partition("..")
    if not dots or not old or not new or new.startswith(".") or old.startswith("-"):
        print("error: range must look like <old>..<new>", file=sys.stderr)
        print(USAGE, file=sys.stderr)
        return 2
    try:
        code, out, err = git_log(range_expr)
    except OSError as exc:
        print("error: cannot run git: %s" % exc, file=sys.stderr)
        return 2
    if code != 0:
        sys.stderr.write(err.decode("utf-8", errors="replace"))
        print("error: git log failed for range %s" % range_expr, file=sys.stderr)
        return 2
    try:
        text = out.decode("utf-8")
    except UnicodeDecodeError as exc:
        print("error: git output is not valid UTF-8: %s" % exc, file=sys.stderr)
        return 2
    commits = []
    for record in text.split("\x1e"):
        record = record.strip()
        if not record:
            continue
        parts = record.split("\x00")
        if len(parts) != 5:
            print("error: cannot parse git log output", file=sys.stderr)
            return 2
        commits.append(parts)
    offenders = [
        (sha, name, email, cname, cemail)
        for (sha, name, email, cname, cemail) in commits
        if not author_ok(name, email) or not committer_ok(cname, cemail)
    ]
    if offenders:
        for sha, name, email, cname, cemail in offenders:
            print("foreign author: %s by %s <%s> (committer %s <%s>)"
                  % (sha, name, email, cname, cemail))
        return 1
    print("clean: %d commit(s) in range %s, all owner-authored"
          % (len(commits), range_expr))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
