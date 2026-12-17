#!/usr/bin/env -S uv run --script
# /// script
# dependencies = []
# ///
"""Splits an app-recorded raw log into segments: {"<ball>/<step>": [(t_us, sensor, dx, dy, squal, shutter), ...]}."""
import re
import sys

REC = re.compile(rb"M (\d+) ([01]) (-?\d+) (-?\d+) (\d+) (\d+)")


def load(path):
    segs, cur = {}, None
    for line in open(path, "rb").read().split(b"\n"):
        if line.startswith(b"### start"):
            _, _, ball, name, _ = line.decode().split()
            cur = segs.setdefault(f"{ball}/{name}", [])
            continue
        if line.startswith(b"### end"):
            cur = None
            continue
        if cur is None:
            continue
        for m in REC.finditer(line):
            cur.append(tuple(map(int, m.groups())))
    return segs


if __name__ == "__main__":
    for k, r in load(sys.argv[1]).items():
        print(k, len(r))
