#!/usr/bin/env -S uv run --script
# /// script
# dependencies = ["pyserial"]
# ///
"""Records PMW3610 motion reads over USB for offline replay.

Needs the raw-log firmware. [BALLS="black"] uv run scripts/record_raw.py [port]
"""
import glob
import os
import sys
import threading
import time

import serial

STEPS = [
    ("still", 3, "手放在球上，不要動"),
    ("right", 4, "穩定慢速讓游標往右，保持直線"),
    ("left", 4, "穩定慢速讓游標往左，保持直線"),
    ("up", 4, "穩定慢速讓游標往上，保持直線"),
    ("down", 4, "穩定慢速讓游標往下，保持直線"),
    ("up-right", 4, "穩定慢速讓游標往右上，保持直線"),
    ("up-left", 4, "穩定慢速讓游標往左上，保持直線"),
    ("down-right", 4, "穩定慢速讓游標往右下，保持直線"),
    ("down-left", 4, "穩定慢速讓游標往左下，保持直線"),
    ("flick", 5, "快速左右來回甩"),
    ("circle", 6, "游標順時針畫圓"),
    ("twist-cw", 4, "原地順時針扭球（像轉旋鈕）"),
    ("twist-ccw", 4, "原地逆時針扭球"),
    ("free", 15, "平常怎麼用就怎麼用"),
]

def open_shell(port):
    s = serial.Serial(port, timeout=0.5)
    s.reset_input_buffer()
    s.write(b"\r\n")
    if b"endgame$" in s.read(512):
        return s
    s.close()


ser = next(filter(None, map(open_shell, sys.argv[1:] or sorted(glob.glob("/dev/cu.usbmodem*")))), None)
if ser is None:
    sys.exit("找不到回應 endgame$ 的 /dev/cu.usbmodem*：確認 USB 已接上且燒的是 rawlog 韌體")
print("shell:", ser.port)
ser.timeout = 0.1
out = open(time.strftime("raw-%Y%m%d-%H%M%S.log"), "wb")
lock = threading.Lock()


def reader():
    while True:
        data = ser.read(4096)
        with lock:
            if out.closed:
                return
            out.write(data)


def mark(text):
    with lock:
        out.write(f"\n### {text} {time.time():.3f}\n".encode())


def send(cmd):
    ser.write(cmd.encode() + b"\r\n")
    time.sleep(0.3)


threading.Thread(target=reader, daemon=True).start()
send("")
mark("config")
send("rtcfg list")
send("curve dump")

for ball in os.environ.get("BALLS", "red black").split():
    input(f"\n=== 換上 {ball} 球，按 Enter ===")
    for name, secs, hint in STEPS:
        input(f"[{ball}] {name}: {hint}（{secs} 秒）。按 Enter")
        for n in (3, 2, 1):
            print(f"  {n}", end="", flush=True)
            time.sleep(0.6)
        mark(f"start {ball} {name}")
        send("sensor log --on")
        print("  開始！", flush=True)
        time.sleep(secs)
        send("sensor log --off")
        mark(f"end {ball} {name}")
        print("  停")

time.sleep(0.5)
with lock:
    out.close()
print("已存:", out.name)
