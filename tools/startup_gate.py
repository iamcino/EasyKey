"""Compare fresh-process startup traces in ms from the Windows desktop probe.

Run with two filename prefixes, e.g. python startup_gate.py current fixed.
Each PREFIX-PID.txt has one milestone and elapsed ms per line. The candidate
also reports done 1 after the cleanup worker returns. Use the same machine,
build configuration and profile for both groups.
"""
import math
from pathlib import Path
from statistics import median
import sys


def samples(prefix, candidate=False):
    rows = []
    for path in Path(prefix).parent.glob(Path(prefix).name + "-*.txt"):
        marks = {}
        for line in path.read_text(encoding="ascii").splitlines():
            key, value = line.split()
            marks[key] = float(value)
        if candidate and marks.get("done") != 1:
            raise ValueError(f"{path} missing cleanup completion")
        times = [marks[k] for k in ("config", "installed", "added", "ready")]
        if not all(math.isfinite(t) and t >= 0 for t in times) or times != sorted(times):
            raise ValueError(f"{path} invalid startup trace")
        rows.append((times[1] - times[0], times[3] - times[0]))
    if len(rows) < 6:
        raise ValueError(f"{prefix} needs at least six launches")
    return tuple(map(median, zip(*rows)))


if __name__ == "__main__":
    before = samples(sys.argv[1])
    after = samples(sys.argv[2], candidate=True)
    print("Median config to hooks and tray (ms)", before, after)
    if after[0] >= before[0] * 0.5 or after[1] >= before[1]:
        sys.exit("FAIL - hook latency must halve and tray latency must improve")
    print("PASS")
