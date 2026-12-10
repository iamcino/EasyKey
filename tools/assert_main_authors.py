#!/usr/bin/env python3
"""Author guard: every commit in the given range must be authored AND
committed by the owner identity. Usage: assert_main_authors.py BASE..HEAD
Exit 0 when the range is clean, 1 on any violation."""
import subprocess
import sys

OWNER_NAME = "Cino"
OWNER_EMAIL = "duongtheson@proton.me"


def main() -> int:
    if len(sys.argv) != 2 or ".." not in sys.argv[1]:
        print("usage: assert_main_authors.py BASE..HEAD", file=sys.stderr)
        return 2
    rng = sys.argv[1]
    out = subprocess.check_output(
        ["git", "log", "--format=%H%x09%an%x09%ae%x09%cn%x09%ce", rng],
        text=True,
    )
    bad = []
    count = 0
    for line in out.splitlines():
        if not line.strip():
            continue
        count += 1
        sha, an, ae, cn, ce = line.split("\t")
        if (an, ae) != (OWNER_NAME, OWNER_EMAIL) or (cn, ce) != (OWNER_NAME, OWNER_EMAIL):
            bad.append(f"{sha} author={an} <{ae}> committer={cn} <{ce}>")
    if bad:
        print(f"assert_main_authors FAIL on {rng}:")
        for b in bad:
            print(" ", b)
        return 1
    print(f"assert_main_authors OK: {count} commit(s) in {rng} author+committer {OWNER_NAME} <{OWNER_EMAIL}>")
    return 0


if __name__ == "__main__":
    sys.exit(main())
