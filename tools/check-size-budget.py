#!/usr/bin/env python3
"""Enforce the unsigned Release artifact budget before signing."""
import argparse
import json
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('--budget', type=Path,
                        default=Path(__file__).with_name('size-budget.json'))
    args = parser.parse_args()
    try:
        budget = json.loads(args.budget.read_text(encoding='utf-8-sig'))['pre_sign_bytes']
        if type(budget) is not int or budget < 0:
            raise ValueError('pre_sign_bytes must be a nonnegative integer')
        size = args.exe.stat().st_size
    except (OSError, ValueError, KeyError) as exc:
        print(f'Size gate ERROR: {exc}', file=sys.stderr)
        return 2
    print(f'Pre-sign exe: {size} bytes; budget: {budget} bytes; delta: {size-budget:+d} bytes')
    if size > budget:
        print('Size gate FAIL: exe exceeds pre_sign_bytes', file=sys.stderr)
        return 1
    print('Size gate PASS')
    return 0


if __name__ == '__main__':
    sys.exit(main())
