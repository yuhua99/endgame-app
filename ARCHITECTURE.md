# Endgame App — Architecture

Desktop sensor monitor for the efog.tech Endgame trackball running the new firmware
(`endgame-firmware`). It shows each sensor's motion live over BLE and records raw logs for
`scripts/analysis`. Features are added only as the firmware gains them.

Stack: Rust only. UI uses Dioxus desktop (native Rust process rendering to a webview via wry).

## Device protocol

The firmware's `src/stream.c` exposes one GATT service:

| | UUID |
|---|---|
| Service | `15e68481-64c1-405f-970c-c8f3338cfc97` |
| Characteristic (notify, encrypted subscribe) | `15e68482-64c1-405f-970c-c8f3338cfc97` |

While subscribed, each notification is, little-endian:

```
u16 number of the first sample
repeated: u32 time µs | i16 dx | i16 dy | u8 sensor (0 = left, 1 = right)
```

One sample is one sensor read as the driver reports it (after its swap/invert and
warm-up discard). Gaps in the numbering are samples lost in the firmware queue or the BLE stack.
ZMK does not advertise the service, so the app only finds trackballs already connected to the computer.

## Crates

```
eg-app (bin, Dioxus desktop) ──► eg-transport (bluest)
```

- `eg-transport`: the only crate that touches Bluetooth. `scan` lists connected devices with the
  stream service; `subscribe` returns a receiver of notifications that ends on disconnect.
- `eg-app`: `connect.rs` (scan and pick), `sensor.rs` (live tables, direction arrows, recording),
  `stats.rs` (decoding, per-sensor motion through the firmware's 2×2 matrices, log format).
  The matrices in `stats.rs` must match the firmware DTS.

## Raw log

Saved recordings use the format of `scripts/analysis/parse.py`: `### start <ball> <segment>`,
`M t_us sensor dx dy squal shutter` lines, `### end`. The firmware does not send squal and shutter;
they are written as 0.
