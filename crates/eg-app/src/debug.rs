use dioxus::prelude::*;
use eg_device::rtcfg::Param;
use eg_device::sensor::{self, SurfaceStats};
use eg_device::{debug, Session};

use crate::advanced::param_with_reset;
use crate::editable::use_editable;
use crate::widgets::{Actions, Number};

/// For tracking down unsteady tracking: each sensor's surface quality while rolling, and the
/// mixer and sensor parameters that can stall or coarsen the pointer.
#[component]
pub fn DebugTab(session: Signal<Option<Session>>, visible: ReadSignal<bool>) -> Element {
    let ed = use_editable::<Vec<Param>>();
    let shell = move || session.peek().as_ref().map(|s| s.shell().clone());
    let reload = move || async move {
        if let Some(shell) = shell() {
            ed.run(async move { debug::read(&shell).await }).await;
        }
    };
    let apply = move || async move {
        if let (Some(shell), Some(saved), Some(new)) = (shell(), ed.saved.cloned(), ed.form.cloned()) {
            ed.run(async move { debug::apply(&shell, &saved, &new).await }).await;
        }
    };
    let reset = move |key: String| async move {
        if let Some(shell) = shell() {
            ed.run(async move { debug::reset(&shell, &key).await }).await;
        }
    };
    // Other tabs can change these values on the device, so read them again whenever this tab
    // opens, unless there are edits to keep.
    use_effect(move || {
        if visible() && ed.idle() {
            spawn(reload());
        }
    });

    let busy = (ed.busy)();
    let dirty = ed.dirty();
    let saved = ed.saved.cloned().unwrap_or_default();
    let differs = move |key: &str| saved.iter().any(|s| s.key == key && s.value != s.default);

    rsx! {
        div { class: "cards",
            RollingSurfaceCard { session }
            section { class: "card",
                h2 { "Mixer and sensor" }
                {match ed.form.cloned() {
                    Some(params) if params.is_empty() => rsx! { p { class: "placeholder", "This firmware has none of these parameters." } },
                    Some(params) => rsx! {
                        for param in params {
                            div { class: "param", key: "{param.key}",
                                {
                                    param_with_reset(
                                        param.clone(),
                                        busy,
                                        dirty,
                                        differs(&param.key),
                                        ed,
                                        move |key| {
                                            spawn(reset(key));
                                        },
                                    )
                                }
                            }
                            if let Some(why) = debug::why(&param.key) {
                                p { class: "hint", "{why}" }
                            }
                        }
                    },
                    None if ed.error.cloned().is_some() => rsx! {},
                    None => rsx! { p { class: "placeholder", "Reading parameters…" } },
                }}
            }
        }
        Actions {
            error: ed.error.cloned(),
            busy,
            dirty,
            on_revert: move |_| ed.revert(),
            on_reload: move |_| {
                spawn(reload());
            },
            on_apply: move |_| {
                spawn(apply());
            },
        }
    }
}

/// Measures surface quality while the user rolls the ball, and keeps every result for comparison.
#[component]
fn RollingSurfaceCard(session: Signal<Option<Session>>) -> Element {
    let mut ms = use_signal(|| 3000u32);
    let mut label = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let mut runs = use_signal(Vec::<(String, Vec<SurfaceStats>)>::new);

    rsx! {
        section { class: "card",
            h2 { "Surface quality while rolling" }
            p { class: "hint",
                "Press Measure and keep rolling the ball until the result shows. Samples counts each sensor's motion reads: the fewer the reads, the coarser the steps the pointer moves in."
            }
            label { class: "row",
                span { class: "label", "Label" }
                input {
                    r#type: "text",
                    placeholder: "e.g. red ball",
                    value: "{label}",
                    oninput: move |e| label.set(e.value()),
                }
            }
            Number {
                label: "Duration",
                disabled: busy(),
                value: ms() as i32,
                min: *sensor::SURFACE_STATS_MS.start() as i32,
                max: *sensor::SURFACE_STATS_MS.end() as i32,
                hint: "ms",
                on_change: move |v: i32| ms.set(v as u32),
            }
            button {
                disabled: busy(),
                onclick: move |_| async move {
                    let Some(shell) = session.peek().as_ref().map(|s| s.shell().clone()) else {
                        return;
                    };
                    busy.set(true);
                    match sensor::surface_stats(&shell, ms()).await {
                        Ok(stats) => {
                            let name = match label().trim() {
                                "" => format!("Run {}", runs.peek().len() + 1),
                                name => name.to_string(),
                            };
                            runs.write().push((name, stats));
                            error.set(None);
                        }
                        Err(e) => error.set(Some(e.to_string())),
                    }
                    busy.set(false);
                },
                if busy() { "Measuring…" } else { "Measure" }
            }
            if let Some(e) = error() {
                p { class: "error", "{e}" }
            }
            for (i, (name, stats)) in runs().into_iter().enumerate() {
                h3 { key: "{i}", "{name}" }
                for s in stats {
                    div { class: "row", key: "{i}-{s.sensor}",
                        span { class: "label", "Sensor #{s.sensor}" }
                        span { "min {s.min} · avg {s.avg} · max {s.max}{motion(s.motion)}" }
                        span { class: "value", "{s.samples} samples" }
                    }
                }
            }
        }
    }
}

/// " · dx 1530 · dy -42", or nothing when the firmware does not report motion.
fn motion(m: Option<(i32, i32)>) -> String {
    m.map(|(dx, dy)| format!(" · dx {dx} · dy {dy}")).unwrap_or_default()
}
