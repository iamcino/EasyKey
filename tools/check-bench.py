"""Allocation-only gate. Latency is measured on the rig, never gated in CI."""
import argparse
import json
from pathlib import Path

def check(baseline, results):
    errors = []
    seen = set()
    for result in results:
        mode = result['mode']
        if mode in seen or mode not in baseline['modes']:
            raise ValueError('duplicate or unknown mode: ' + mode)
        seen.add(mode)
        rows = result['repetitions']
        if len(rows) < 20:
            raise ValueError('need at least 20 repetitions')
        limits = baseline['modes'][mode]['allocations']
        counts = {'pre_main': result['pre_main']}
        for field in ('per_key', 'per_word'):
            counts[field] = max(row[field] for row in rows)
        workload = baseline['modes'][mode]['workload']
        if any(any(row[field] != workload[field] for field in ('keys', 'words')) for row in rows):
            raise ValueError('workload mismatch: ' + mode)
        for field, value in counts.items():
            if not isinstance(value, int) or value < 0:
                raise ValueError('invalid allocation count')
            if value > limits[field]:
                errors.append(f'{mode}.{field}: {value} > {limits[field]}')
    if seen != set(baseline['modes']):
        raise ValueError('all baseline modes must be supplied')
    return errors

if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--baseline', default='tools/bench-baseline.json')
    p.add_argument('results', nargs='+')
    args = p.parse_args()
    try:
        errors = check(json.loads(Path(args.baseline).read_text(encoding='utf-8')),
                       [json.loads(Path(f).read_text(encoding='utf-8')) for f in args.results])
        print('\n'.join(errors) if errors else 'Allocation gate PASS (latency not gated)')
        raise SystemExit(1 if errors else 0)
    except (ValueError, KeyError, TypeError, OSError) as exc:
        print('Allocation gate ERROR:', exc)
        raise SystemExit(2)
