#!/usr/bin/env python3
"""Test engine for the corpus line protocol.

Reads one JSON case per stdin line and writes the joined keys as the
produced text. Against composed expect_text this
yields per-case MISMATCH lines and rc 1.
"""
from __future__ import annotations

import json
import sys


def main() -> int:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        case = json.loads(line)
        keys = case.get("keys") or []
        # Join key tokens; special tokens stay literal so they cannot
        # accidentally match Vietnamese expect_text in fixtures.
        text = "".join(str(k) for k in keys)
        sys.stdout.write(text + "\n")
        sys.stdout.flush()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
