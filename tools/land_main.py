#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Land main to every host, author guard first (house layer 2).

Runs tools/assert_main_authors.py on the exact range each host is
missing, stops on exit 1, then pushes main to GitHub, GitLab and
Gitea so all three tips stay equal. Usage: land_main.py [--dry-run]
Remotes are taken from the environment so no host address is baked in:
EASYKEY_GITHUB_REMOTE, EASYKEY_GITLAB_REMOTE, EASYKEY_GITEA_REMOTE
(each a git remote name or URL; unset hosts are skipped and named).
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
GUARD = os.path.join(HERE, "assert_main_authors.py")
HOSTS = (
    ("GitHub", "EASYKEY_GITHUB_REMOTE", "origin"),
    ("GitLab", "EASYKEY_GITLAB_REMOTE", None),
    ("Gitea", "EASYKEY_GITEA_REMOTE", None),
)


def git(*args):
    return subprocess.run(["git", *args], stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE)


def remote_tip(remote):
    proc = git("ls-remote", remote, "refs/heads/main")
    if proc.returncode != 0:
        return None, proc.stderr.decode("utf-8", errors="replace")
    line = proc.stdout.decode("utf-8").strip()
    return (line.split()[0] if line else ""), ""


def main(argv):
    dry = "--dry-run" in argv[1:]
    head = git("rev-parse", "HEAD").stdout.decode("utf-8").strip()
    for name, env, default in HOSTS:
        remote = os.environ.get(env, default)
        if not remote:
            print("%s: skipped, %s unset" % (name, env))
            continue
        tip, err = remote_tip(remote)
        if tip is None:
            print("%s: cannot read tip: %s" % (name, err.strip()), file=sys.stderr)
            return 2
        if tip == head:
            print("%s: already at %s" % (name, head[:7]))
            continue
        # A host without main gets the whole history, so that is what is checked.
        base = tip or git("rev-list", "--max-parents=0", head).stdout.decode("utf-8").split()[-1]
        rng = "%s..%s" % (base, head)
        guard = subprocess.run([sys.executable, GUARD, rng])
        if guard.returncode != 0:
            print("%s: author guard blocked land of %s" % (name, rng),
                  file=sys.stderr)
            return guard.returncode
        if dry:
            print("%s: dry-run, would push main %s -> %s" % (name, tip[:7], head[:7]))
            continue
        push = git("push", remote, "HEAD:refs/heads/main")
        sys.stdout.write(push.stdout.decode("utf-8", errors="replace"))
        sys.stderr.write(push.stderr.decode("utf-8", errors="replace"))
        if push.returncode != 0:
            return push.returncode
        new_tip, _ = remote_tip(remote)
        print("%s: main now %s" % (name, (new_tip or "")[:7]))
        if new_tip != head:
            print("%s: tip mismatch after push" % name, file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
