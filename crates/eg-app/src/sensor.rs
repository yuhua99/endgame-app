use std::collections::VecDeque;
use std::time::{Duration, Instant};

use dioxus::prelude::*;
use eg_transport::DeviceInfo;
use tokio::sync::mpsc::error::TryRecvError;

use crate::stats::{self, Agreement, Decoder, Sample, Segment, Sums, SENSORS};

const REFRESH: Duration = Duration::from_millis(100);
const WINDOW: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Monitor {
    window: VecDeque<(Instant, Sample)>,
    total: [Sums; 2],
    agreement: Agreement,
    lost: u64,
    recording: Option<Vec<Sample>>,
    segments: Vec<Segment>,
}

impl Monitor {
    fn add(&mut self, now: Instant, samples: Vec<Sample>, lost: u64) {
        self.lost = lost;
        for s in samples {
            self.total[s.sensor].add(&s);
            self.agreement.add(&s);
            if let Some(r) = &mut self.recording {
                r.push(s);
            }
            self.window.push_back((now, s));
        }
        while self.window.front().is_some_and(|(t, _)| now - *t > WINDOW) {
            self.window.pop_front();
        }
    }

    fn live(&self) -> [Sums; 2] {
        let mut sums = [Sums::default(); 2];
        for (_, s) in &self.window {
            sums[s.sensor].add(s);
        }
        sums
    }
}

#[component]
pub fn SensorPage(device: Signal<Option<DeviceInfo>>, status: Signal<String>) -> Element {
    let mut device = device;
    let mut status = status;
    let mut monitor = use_signal(Monitor::default);
    let mut ball = use_signal(|| "black".to_string());
    let mut step = use_signal(|| "free".to_string());
    let mut error = use_signal(|| None::<String>);
    use_hook(move || {
        spawn(async move {
            let Some(info) = device.peek().clone() else {
                return;
            };
            let mut rx = match eg_transport::subscribe(&info).await {
                Ok(rx) => rx,
                Err(e) => {
                    status.set(format!("Connection failed: {e}"));
                    device.set(None);
                    return;
                }
            };
            let mut decoder = Decoder::default();
            loop {
                tokio::time::sleep(REFRESH).await;
                let mut samples = Vec::new();
                loop {
                    match rx.try_recv() {
                        Ok(packet) => decoder.decode(&packet, &mut samples),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            status.set("Connection lost.".into());
                            device.set(None);
                            return;
                        }
                    }
                }
                monitor.write().add(Instant::now(), samples, decoder.lost);
            }
        });
    });

    let record = move |_| {
        let mut m = monitor.write();
        match m.recording.take() {
            Some(samples) => m.segments.push(Segment { ball: ball(), step: step(), samples }),
            None => m.recording = Some(Vec::new()),
        }
    };
    let save = move |_| async move {
        let text = stats::log_text(&monitor.peek().segments);
        let Some(file) = rfd::AsyncFileDialog::new().set_file_name("raw.log").save_file().await else {
            return;
        };
        error.set(file.write(text.as_bytes()).await.err().map(|e| format!("Save failed: {e}")));
    };

    let name = device.peek().as_ref().map(|d| d.name.clone()).unwrap_or_default();
    let m = monitor.read();
    let live = m.live();
    let recorded = m.recording.as_ref().map(Vec::len);

    rsx! {
        div { class: "page",
            header { class: "topbar",
                span { class: "device", "{name}" }
                span { class: "muted", "Lost samples: {m.lost}" }
                button { class: "ghost", onclick: move |_| device.set(None), "Disconnect" }
            }
            div { class: "cards",
                div { class: "card",
                    h2 { "Live ({WINDOW.as_millis()} ms)" }
                    Table { sums: live, seconds: Some(WINDOW.as_secs_f64()) }
                    Arrows { sums: live }
                }
                div { class: "card",
                    h2 { "Since reset" }
                    Table { sums: m.total, seconds: None }
                    p { class: "muted",
                        "Per 100 ms: Left / Right path "
                        {m.agreement.path_ratio().map_or("–".into(), |r| format!("{r:.2}"))}
                        ", mean |Left − Right| direction "
                        {m.agreement.degrees().map_or("–".into(), |d| format!("{d:.1}°"))}
                    }
                    Arrows { sums: m.total }
                    button {
                        class: "ghost",
                        onclick: move |_| {
                            let mut m = monitor.write();
                            m.total = Default::default();
                            m.agreement = Default::default();
                        },
                        "Reset"
                    }
                }
                div { class: "card",
                    h2 { "Record" }
                    p { class: "hint", "Each recording is one segment of the raw log read by scripts/analysis." }
                    div { class: "form",
                        label { "Ball" input { r#type: "text", value: "{ball}", oninput: move |e| ball.set(e.value()) } }
                        label { "Segment" input { r#type: "text", value: "{step}", oninput: move |e| step.set(e.value()) } }
                    }
                    div { class: "buttons",
                        button { onclick: record,
                            if let Some(n) = recorded { "Stop ({n})" } else { "Record" }
                        }
                        button { class: "ghost", disabled: m.segments.is_empty(), onclick: save, "Save…" }
                        button { class: "ghost", disabled: m.segments.is_empty(), onclick: move |_| monitor.write().segments.clear(), "Clear" }
                    }
                    ul { class: "segments",
                        for (i, seg) in m.segments.iter().enumerate() {
                            li { key: "{i}", "{seg.ball}/{seg.step}: {seg.samples.len()} samples" }
                        }
                    }
                    if let Some(e) = error() {
                        p { class: "error", "{e}" }
                    }
                }
            }
        }
    }
}

#[component]
fn Table(sums: [Sums; 2], seconds: Option<f64>) -> Element {
    let motion = [stats::motion(0, &sums[0]), stats::motion(1, &sums[1])];
    let size = motion.map(|(x, y)| x.hypot(y));
    let direction = |i: usize| (size[i] > 0.0).then(|| stats::angle(motion[i]));
    let diff = match (direction(0), direction(1)) {
        (Some(l), Some(r)) => format!("{:.0}°", stats::angle_diff(l, r)),
        _ => "–".into(),
    };
    let ratio = if size[1] > 0.0 { format!("{:.2}", size[0] / size[1]) } else { "–".into() };
    rsx! {
        table {
            tr {
                th {}
                th { "Reads" }
                if seconds.is_some() { th { "Reads/s" } }
                th { "Raw dx" }
                th { "Raw dy" }
                th { "Direction" }
                th { "Motion" }
            }
            for i in 0..2 {
                tr { key: "{i}",
                    th { class: SENSORS[i].to_lowercase(), "{SENSORS[i]}" }
                    td { "{sums[i].reads}" }
                    if let Some(s) = seconds { td { "{sums[i].reads as f64 / s:.0}" } }
                    td { "{sums[i].dx}" }
                    td { "{sums[i].dy}" }
                    td { {direction(i).map_or("–".into(), |a| format!("{a:.0}°"))} }
                    td { "{size[i]:.0}" }
                }
            }
        }
        p { class: "muted", "Net Left − Right: direction {diff}, motion ratio {ratio}" }
    }
}

#[component]
fn Arrows(sums: [Sums; 2]) -> Element {
    let (l, r) = (stats::motion(0, &sums[0]), stats::motion(1, &sums[1]));
    let mean = ((l.0 + r.0) / 2.0, (l.1 + r.1) / 2.0);
    let scale = [l, r].iter().map(|v| v.0.hypot(v.1)).fold(1.0, f64::max) / 90.0;
    rsx! {
        svg { class: "arrows", view_box: "-100 -100 200 200",
            circle { r: "90" }
            for (class, v) in [("left", l), ("right", r), ("mean", mean)] {
                line { key: "{class}", class, x1: "0", y1: "0", x2: "{v.0 / scale}", y2: "{v.1 / scale}" }
            }
        }
    }
}
