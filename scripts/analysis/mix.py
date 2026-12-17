#!/usr/bin/env -S uv run --script
# /// script
# dependencies = ["numpy"]
# ///
"""Mixer 2x2 rotations (calculate_rotation_matrix) and per-direction mixed error. mix.py LOG"""
import math
import sys

import numpy as np

from parse import load


def rot(pos):
    f = np.array(pos, float) - 127; f /= np.linalg.norm(f)
    t = np.array([0, 0, -1.0])
    a = np.cross(f, t); a /= np.linalg.norm(a)
    c = f @ t; s = math.sqrt(1 - c * c)
    K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return (c * np.eye(3) + s * K + (1 - c) * np.outer(a, a))[:2, :2]


M = [rot([0x31, 0x4B, 0x2D]), rot([0xC1, 0x3C, 0x2D])]
LABEL = {"right": 0, "down-right": 45, "down": 90, "down-left": 135, "left": 180, "up-left": -135, "up": -90, "up-right": -45}
ang = lambda v: math.degrees(math.atan2(v[1], v[0]))
wrap = lambda a: (a + 180) % 360 - 180


def tot(r, s):
    e = [x for x in r if x[1] == s]
    return np.array([sum(x[2] for x in e), sum(x[3] for x in e)], float)


if __name__ == "__main__":
    segs = load(sys.argv[1])
    balls = sorted({k.split("/")[0] for k in segs}, reverse=True)
    print("M0", M[0].round(3).tolist(), "M1", M[1].round(3).tolist())
    print(f"{'dir':11}" + "".join(f" {b + ' mix':>9} {'err':>5} {'S0share':>7}" for b in balls))
    for d, L in LABEL.items():
        row = f"{d:11}"
        for b in balls:
            r = segs[f"{b}/{d}"]
            v0, v1 = M[0] @ tot(r, 0), M[1] @ tot(r, 1)
            m = v0 + v1
            row += f" {ang(m):9.0f} {wrap(ang(m) - L):5.0f} {np.linalg.norm(v0) / (np.linalg.norm(v0) + np.linalg.norm(v1)):7.2f}"
        print(row)
