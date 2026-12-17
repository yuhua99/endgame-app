#!/usr/bin/env -S uv run --script
# /// script
# dependencies = ["numpy"]
# ///
"""Replays a raw log through a port of pointer_2s_mixer.c tick_work_cb. replay.py LOG [TAU_MS[/RATIO] ...]

TAU_MS 0 = current mixer; otherwise per-sensor gain balancing with that EMA time constant,
boosting the weaker sensor only by the part of the magnitude ratio above RATIO (default 1)."""
import math
import sys

import numpy as np

from mix import LABEL, M, ang, wrap
from parse import REC

REPORT_MS, TWIST_R, TWIST_K, EXIT_MS, WINDOW, ENTER = 4, 20, 200, 100, 4, 2
MOVE_COEF = TWIST_COEF = 0.25
GMAX = 4


def events(path):
    seg = None
    for line in open(path, "rb").read().split(b"\n"):
        if line.startswith(b"### start"):
            _, _, ball, name, _ = line.decode().split()
            seg = f"{ball}/{name}"
        elif line.startswith(b"### end"):
            seg = None
        else:
            for m in REC.finditer(line):
                t, s, x, y, _, _ = map(int, m.groups())
                yield t, s, x, y, seg


class Mixer:
    def __init__(self, arg):
        tau_ms, _, ratio = arg.partition("/")
        self.a = REPORT_MS / int(tau_ms) if int(tau_ms) else 0
        self.ratio = float(ratio or 1)
        self.raw = np.zeros((2, 2))
        self.hist = np.zeros((WINDOW, 2, 2))
        self.idx = 0
        self.rem = np.zeros(2)
        self.twist_rem = 0.0
        self.streak = 0
        self.active = False
        self.last_twist = 0
        self.mag = np.zeros(2)

    def tick(self, now_ms):
        cur = self.hist[self.idx]
        self.idx = (self.idx + 1) % WINDOW
        for s in (0, 1):
            cur[s] = M[s] @ self.raw[s]
        self.raw[:] = 0
        if self.a:
            n = np.abs(cur).sum(1)
            if n.any():
                self.mag += (n - self.mag) * self.a
            if self.mag.all():
                cur *= np.clip(self.mag.max() / self.mag / self.ratio, 1, GMAX)[:, None]
        h = self.hist
        twist = (h[:, 1, 1] - h[:, 0, 1]).sum()
        tr = abs(h[:, :, 0].sum()) + abs(h[:, :, 1].sum())
        if abs(twist) * 10 > tr * TWIST_R and tr < TWIST_K:
            self.streak = min(self.streak + 1, ENTER)
            self.last_twist = now_ms
        else:
            self.streak = 0
        if self.streak == ENTER:
            self.active = True
        elif self.active and now_ms - self.last_twist > EXIT_MS:
            self.active = False
        if self.active:
            self.twist_rem += (cur[1, 1] - cur[0, 1]) * TWIST_COEF
            w = int(self.twist_rem); self.twist_rem -= w
            return np.zeros(2), w
        self.rem += cur.sum(0) * MOVE_COEF
        out = self.rem.astype(int).astype(float); self.rem -= out
        return out, 0


def replay(path, tau):
    mx, due, seg_at = Mixer(tau), None, None
    out = {}

    def run(t_us):
        nonlocal due
        while due is not None and due <= t_us:
            o, w = mx.tick(due // 1000)
            if seg_at:
                out.setdefault(seg_at, []).append((due, o, w))
            due = due + REPORT_MS * 1000 if mx.hist.any() else None

    for t, s, x, y, seg in events(path):
        run(t)
        seg_at = seg
        mx.raw[s] += (x, y)
        if due is None:
            due = t + REPORT_MS * 1000
    run(float("inf"))
    return out


def window_err(rows, L, w=100000):
    acc = {}
    for t, o, _ in rows:
        acc[t // w] = acc.get(t // w, 0) + o
    v = [a for a in acc.values() if np.any(a)]
    n = np.array([np.linalg.norm(a) for a in v])
    e = np.array([abs(wrap(ang(a) - L)) for a in v])
    return (e * n).sum() / n.sum()


if __name__ == "__main__":
    taus = sys.argv[2:] or ["0"]
    res = {tau: replay(sys.argv[1], tau) for tau in taus}
    balls = sorted({k.split("/")[0] for k in res[taus[0]]}, reverse=True)
    print(f"{'seg':16}" + "".join(f"{t:>18}" for t in taus) + "   (total err / 100ms-window err / |out|)")
    for b in balls:
        tot_e, win_e = {t: [] for t in taus}, {t: [] for t in taus}
        for d, L in LABEL.items():
            row = f"{b}/{d:11}"
            for t in taus:
                rows = res[t][f"{b}/{d}"]
                v = sum(o for _, o, _ in rows)
                e = wrap(ang(v) - L); we = window_err(rows, L)
                tot_e[t].append(abs(e)); win_e[t].append(we)
                row += f" {e:5.0f}/{we:4.0f}/{np.linalg.norm(v):6.0f}"
            print(row)
        print(f"{b + ' mean':16}" + "".join(f" {np.mean(tot_e[t]):5.1f}/{np.mean(win_e[t]):4.1f}{'':7}" for t in taus))
        for d in ("twist-cw", "twist-ccw", "flick", "circle", "free"):
            row = f"{b}/{d:11}"
            for t in taus:
                rows = res[t][f"{b}/{d}"]
                p = sum(np.abs(o).sum() for _, o, _ in rows); w = sum(w if d.startswith("twist") else abs(w) for _, _, w in rows)
                row += f"  ptr {p:6.0f} whl {w:5d}"
            print(row)
