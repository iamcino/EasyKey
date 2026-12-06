"""Summarize a real EASYKEY_HOOK_PROFILE CSV; never synthesizes samples."""
import argparse
import csv
import json
from pathlib import Path
import statistics

def report(path):
    with path.open(encoding='utf-8', newline='') as f:
        first = next(csv.reader(f))
        if first[0] != 'qpc_hz' or int(first[1]) <= 0:
            raise ValueError('missing QPC frequency')
        hz = int(first[1])
        rows = [{k: int(v) for k, v in row.items()} for row in csv.DictReader(f)]
    if len(rows) < 1000 or any(row['ticks'] < 0 or row['admitted'] != 1 for row in rows):
        raise ValueError('need >=1000 nonnegative samples with rig admission enabled')
    values = sorted(1000 * row['ticks'] / hz for row in rows)
    def pct(p): return values[min(len(values)-1, int((len(values)-1)*p+.5))]
    tail = sorted(rows, key=lambda r: r['ticks'], reverse=True)[:max(1, len(rows)//100)]
    contributors = {}
    for label, end, start in [('foreground','foreground',None), ('password_flush','flush','foreground'),
                              ('pre_engine','engine_start','flush'),('engine','engine_end','engine_start'),
                              ('post_engine','ticks','engine_end')]:
        samples = [1000*(r[end]-(r[start] if start else 0))/hz for r in tail
                   if r[end]>0 and (not start or r[start]>0) and r[end]>=(r[start] if start else 0)]
        contributors[label]={'observed_tail_samples':len(samples),'mean_ms':statistics.mean(samples) if samples else None}
    return {'events':len(rows),'keydown_events':sum(r['down'] for r in rows),'qpc_hz':hz,
            'tick_ns':1e9/hz,'p50_ms':pct(.5),'p95_ms':pct(.95),'p99_ms':pct(.99),
            'bar_ms':.5,'bar_pass':pct(.99)<.5,'slow_tail_stage_means':contributors,
            'limits':'Rig-marked injected replay, callback scope only; QPC/mark overhead not subtracted, timer/replay/device/physical keyboard latency excluded. Zero stage timestamps are unvisited or below tick resolution, not zero-cost evidence. Stage means condition on reached marks and do not necessarily sum.'}

if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('csv',type=Path)
    p.add_argument('-o','--output',type=Path)
    args=p.parse_args()
    result=report(args.csv)
    text=json.dumps(result,indent=2)+'\n'
    if args.output:args.output.write_text(text,encoding='utf-8')
    print(text,end='')
