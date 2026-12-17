//! Sensor stream decoding, per-sensor motion estimates, and the raw log format of `scripts/analysis`.

use std::fmt::Write;

pub const SENSORS: [&str; 2] = ["Left", "Right"];

/// The firmware's `sensor1-matrix` and `sensor2-matrix`: driver counts to ball-top motion
/// (right, down), row-major, scale 1024, halved so the two sensors sum to their mean.
const MATRIX: [[f64; 4]; 2] = [[429.0, 354.0, -299.0, 607.0], [389.0, -523.0, 352.0, 472.0]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub time_us: u64,
    pub sensor: usize,
    pub dx: i32,
    pub dy: i32,
}

/// Turns notifications into samples. A notification is a little-endian u16 number of its first
/// sample, then samples of u32 µs, i16 dx, i16 dy, u8 sensor. Gaps in the numbering are lost samples.
#[derive(Default)]
pub struct Decoder {
    next: Option<u16>,
    last_us: Option<u32>,
    time_us: u64,
    pub lost: u64,
}

impl Decoder {
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<Sample>) {
        let Some((first, body)) = packet.split_first_chunk::<2>() else {
            return;
        };
        let first = u16::from_le_bytes(*first);
        if let Some(next) = self.next {
            self.lost += u64::from(first.wrapping_sub(next));
        }
        let (records, _) = body.as_chunks::<9>();
        self.next = Some(first.wrapping_add(records.len() as u16));
        for r in records {
            let us = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            if let Some(last) = self.last_us {
                self.time_us += u64::from(us.wrapping_sub(last));
            }
            self.last_us = Some(us);
            out.push(Sample {
                time_us: self.time_us,
                sensor: usize::from(r[8] != 0),
                dx: i16::from_le_bytes([r[4], r[5]]).into(),
                dy: i16::from_le_bytes([r[6], r[7]]).into(),
            });
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Sums {
    pub reads: u32,
    pub dx: i64,
    pub dy: i64,
}

impl Sums {
    pub fn add(&mut self, s: &Sample) {
        self.reads += 1;
        self.dx += i64::from(s.dx);
        self.dy += i64::from(s.dy);
    }
}

/// Ball-top motion (right, down) in counts as estimated by one sensor alone.
pub fn motion(sensor: usize, s: &Sums) -> (f64, f64) {
    let m = MATRIX[sensor];
    let (dx, dy) = (s.dx as f64, s.dy as f64);
    ((m[0] * dx + m[1] * dy) / 512.0, (m[2] * dx + m[3] * dy) / 512.0)
}

const AGREEMENT_WINDOW_US: u64 = 100_000;

/// Per 100 ms window: each sensor's motion length, summed into a path that free rolling does not
/// cancel, and |Left − Right| direction, averaged weighted by the smaller motion.
#[derive(Clone, Copy, Default)]
pub struct Agreement {
    start_us: Option<u64>,
    window: [Sums; 2],
    path: [f64; 2],
    weight: f64,
    weighted: f64,
}

impl Agreement {
    pub fn add(&mut self, s: &Sample) {
        if self.start_us.is_some_and(|t| s.time_us >= t + AGREEMENT_WINDOW_US) {
            let m = [motion(0, &self.window[0]), motion(1, &self.window[1])];
            let size = m.map(|(x, y)| x.hypot(y));
            self.path[0] += size[0];
            self.path[1] += size[1];
            let w = size[0].min(size[1]);
            if w > 0.0 {
                self.weight += w;
                self.weighted += w * angle_diff(angle(m[0]), angle(m[1])).abs();
            }
            self.start_us = None;
            self.window = Default::default();
        }
        self.start_us.get_or_insert(s.time_us);
        self.window[s.sensor].add(s);
    }

    pub fn degrees(&self) -> Option<f64> {
        (self.weight > 0.0).then(|| self.weighted / self.weight)
    }

    pub fn path_ratio(&self) -> Option<f64> {
        (self.path[1] > 0.0).then(|| self.path[0] / self.path[1])
    }
}

/// Degrees, 0 = right, 90 = up.
pub fn angle((right, down): (f64, f64)) -> f64 {
    (-down).atan2(right).to_degrees()
}

/// `a - b` in degrees, within [-180, 180).
pub fn angle_diff(a: f64, b: f64) -> f64 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

pub struct Segment {
    pub ball: String,
    pub step: String,
    pub samples: Vec<Sample>,
}

/// The format of `scripts/analysis/parse.py`. The firmware does not send squal and shutter; they are 0.
pub fn log_text(segments: &[Segment]) -> String {
    let token = |s: &str| {
        let t = s.split_whitespace().collect::<Vec<_>>().join("-");
        if t.is_empty() {
            "-".to_string()
        } else {
            t
        }
    };
    let mut text = String::new();
    for seg in segments {
        let (ball, step) = (token(&seg.ball), token(&seg.step));
        let _ = writeln!(text, "### start {ball} {step} 0");
        for s in &seg.samples {
            let _ = writeln!(text, "M {} {} {} {} 0 0", s.time_us, s.sensor, s.dx, s.dy);
        }
        let _ = writeln!(text, "### end {ball} {step} 0");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(us: u32, dx: i16, dy: i16, sensor: u8) -> Vec<u8> {
        [&us.to_le_bytes()[..], &dx.to_le_bytes(), &dy.to_le_bytes(), &[sensor]].concat()
    }

    #[test]
    fn decodes_samples_time_wrap_and_losses() {
        let mut d = Decoder::default();
        let mut out = Vec::new();
        d.decode(&[&65535u16.to_le_bytes()[..], &record(u32::MAX - 9, -3, 4, 1)].concat(), &mut out);
        d.decode(&[&3u16.to_le_bytes()[..], &record(10, 5, -6, 0), &record(30, 0, 1, 1)].concat(), &mut out);
        assert_eq!(d.lost, 3);
        assert_eq!(
            out,
            [
                Sample { time_us: 0, sensor: 1, dx: -3, dy: 4 },
                Sample { time_us: 20, sensor: 0, dx: 5, dy: -6 },
                Sample { time_us: 40, sensor: 1, dx: 0, dy: 1 },
            ]
        );
    }

    fn sample(time_us: u64, sensor: usize, right: f64, down: f64) -> Sample {
        let m = MATRIX[sensor];
        let det = m[0] * m[3] - m[1] * m[2];
        let dx = (m[3] * right - m[1] * down) / det * 512.0;
        let dy = (m[0] * down - m[2] * right) / det * 512.0;
        Sample { time_us, sensor, dx: dx.round() as i32, dy: dy.round() as i32 }
    }

    #[test]
    fn agreement_averages_window_direction_differences() {
        let mut a = Agreement::default();
        for s in [
            sample(0, 0, 1000.0, 0.0),
            sample(10, 1, 1000.0, 0.0),
            sample(100_000, 0, -1000.0, 0.0),
            sample(100_010, 1, 0.0, -500.0),
            sample(200_000, 0, 1.0, 0.0),
        ] {
            a.add(&s);
        }
        assert!((a.degrees().unwrap() - 30.0).abs() < 0.5);
        assert!((a.path_ratio().unwrap() - 2000.0 / 1500.0).abs() < 0.01);
    }

    #[test]
    fn angles() {
        assert_eq!(angle((1.0, 0.0)), 0.0);
        assert_eq!(angle((0.0, -1.0)), 90.0);
        assert_eq!(angle_diff(170.0, -170.0), -20.0);
    }

    #[test]
    fn writes_parse_py_format() {
        let seg = Segment {
            ball: "black".into(),
            step: "up left".into(),
            samples: vec![Sample { time_us: 7, sensor: 1, dx: -2, dy: 3 }],
        };
        assert_eq!(log_text(&[seg]), "### start black up-left 0\nM 7 1 -2 3 0 0\n### end black up-left 0\n");
    }
}
