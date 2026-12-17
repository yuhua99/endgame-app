#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""Per-segment, per-sensor rate, totals, direction, squal and shutter. stats.py LOG"""
import math
import sys

from parse import load

segs = load(sys.argv[1])
print(f"{'seg':22} {'s':>1} {'n':>5} {'hz':>5} {'dx':>6} {'dy':>6} {'ang':>5} {'|d|':>6} {'d/rd':>5} {'sq':>4} {'shut':>5}  angdiff ratio")
for k, r in segs.items():
    if not r:
        print(k, "EMPTY")
        continue
    dur = (r[-1][0] - r[0][0]) / 1e6 or 1
    row = {}
    for s in (0, 1):
        e = [x for x in r if x[1] == s]
        dx = sum(x[2] for x in e); dy = sum(x[3] for x in e)
        mag = math.hypot(dx, dy); ang = math.degrees(math.atan2(dy, dx))
        sq = sum(x[4] for x in e) * 2 / max(len(e), 1); sh = sum(x[5] for x in e) / max(len(e), 1)
        row[s] = (ang, mag)
        print(f"{k:22} {s} {len(e):5} {len(e)/dur:5.0f} {dx:6} {dy:6} {ang:5.0f} {mag:6.0f} {mag/max(len(e),1):5.1f} {sq:4.0f} {sh:5.0f}", end="")
        if s == 1:
            d = (row[1][0] - row[0][0] + 540) % 360 - 180
            print(f"  {d:5.0f} {row[1][1]/max(row[0][1],1):5.2f}", end="")
        print()
