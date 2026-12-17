#!/usr/bin/env -S uv run --script
# /// script
# dependencies = ["numpy"]
# ///
"""Offline fusion methods on whole segments (not real-time). fuse.py LOG"""
import sys

import numpy as np

from mix import LABEL, M, ang, wrap
from parse import load

segs = load(sys.argv[1])


def bins(r, w=16000):
    t0 = r[0][0]; n = (r[-1][0] - t0) // w + 1
    d = np.zeros((n, 2, 2))
    for t, s, x, y, _, _ in r:
        d[(t - t0) // w, s] += (x, y)
    return d


fit = [k for k in segs if k.startswith("red/") and k.split("/")[1] in list(LABEL) + ["free", "circle", "flick"]]
if fit:
    D = np.concatenate([bins(segs[k]) for k in fit])
    T = D[:, 0] @ M[0].T + D[:, 1] @ M[1].T
    C = [np.linalg.lstsq(D[:, s], T, rcond=None)[0].T / 2 for s in (0, 1)]
else:
    C = M
print("C0", np.round(C[0], 2).tolist(), "C1", np.round(C[1], 2).tolist())


def fuse(d, how):
    e0, e1 = d[:, 0] @ C[0].T, d[:, 1] @ C[1].T
    if how == "sum": return (d[:, 0] @ M[0].T + d[:, 1] @ M[1].T).sum(0)
    if how == "s0": return 2 * e0.sum(0)
    if how == "s1": return 2 * e1.sum(0)
    if how == "max":
        n0, n1 = np.linalg.norm(e0, axis=1), np.linalg.norm(e1, axis=1)
        return 2 * np.where((n0 >= n1)[:, None], e0, e1).sum(0)
    if how == "gain":
        a0 = np.abs(e0).sum(); a1 = np.abs(e1).sum()
        g = max(a0, a1)
        return (e0 * g / a0 + e1 * g / a1).sum(0)


hows = ["sum", "s0", "s1", "max", "gain"]
print(f"{'dir':11}" + "".join(f"{h:>13}" for h in hows))
for ball in sorted({k.split("/")[0] for k in segs}, reverse=True):
    errs = {h: [] for h in hows}
    for d, L in LABEL.items():
        b = bins(segs[f"{ball}/{d}"])
        row = f"{ball[0]}:{d:9}"
        for h in hows:
            v = fuse(b, h); e = wrap(ang(v) - L); errs[h].append(abs(e))
            row += f" {e:5.0f}/{np.linalg.norm(v):6.0f}"
        print(row)
    print(f"{ball} mean|err|" + "".join(f"{np.mean(errs[h]):13.1f}" for h in hows))
