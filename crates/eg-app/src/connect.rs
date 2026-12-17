use dioxus::prelude::*;
use eg_transport::DeviceInfo;
use tokio::sync::mpsc;

#[component]
pub fn ConnectPage(device: Signal<Option<DeviceInfo>>, status: Signal<String>) -> Element {
    let mut device = device;
    let mut status = status;
    let mut devices = use_signal(Vec::<DeviceInfo>::new);
    let mut scanning = use_signal(|| false);

    let scan = move |_| async move {
        scanning.set(true);
        status.set(String::new());
        devices.write().clear();
        let (tx, mut found) = mpsc::unbounded_channel();
        let list = async move {
            while let Some(device) = found.recv().await {
                devices.write().push(device);
            }
        };
        let (result, ()) = tokio::join!(eg_transport::scan(tx), list);
        match result {
            Ok(()) if devices.read().is_empty() => status.set("No trackball found.".into()),
            Ok(()) => {}
            Err(e) => status.set(format!("Scan failed: {e}")),
        }
        scanning.set(false);
    };

    rsx! {
        div { class: "connect",
            h1 { "Endgame" }
            p { class: "hint",
                "Pair the trackball with this computer over Bluetooth and make sure it is connected, then scan."
            }
            button { disabled: scanning(), onclick: scan, "Scan" }
            ul { class: "devices",
                for (i, dev) in devices.read().iter().cloned().enumerate() {
                    li { key: "{i}",
                        span { "{dev.name}" }
                        button {
                            onclick: move |_| {
                                status.set(String::new());
                                device.set(Some(dev.clone()));
                            },
                            "Connect"
                        }
                    }
                }
            }
            if !status.read().is_empty() {
                p { class: "status", "{status}" }
            } else if scanning() {
                p { class: "status", "Scanning…" }
            }
        }
    }
}
