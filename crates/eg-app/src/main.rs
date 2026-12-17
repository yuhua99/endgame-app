//! Endgame sensor monitor (Dioxus desktop).
//!
//! Screens: connect (pick a connected BLE device) -> sensor (live per-sensor motion and recording).

mod connect;
mod sensor;
mod stats;

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use eg_transport::DeviceInfo;

const CSS: &str = include_str!("../assets/style.css");

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let window = WindowBuilder::new().with_title("Endgame").with_inner_size(LogicalSize::new(1100.0, 720.0));
    let config = Config::new().with_window(window);
    // macOS needs the default Edit menu for Cmd+C; elsewhere the webview handles Ctrl+C itself.
    #[cfg(not(target_os = "macos"))]
    let config = config.with_menu(None);
    dioxus::LaunchBuilder::desktop().with_cfg(config).launch(App);
}

#[component]
fn App() -> Element {
    // Some = connected. Pages set it to connect or disconnect.
    let device = use_signal(|| None::<DeviceInfo>);
    let status = use_signal(String::new);
    rsx! {
        style { "{CSS}" }
        if device.read().is_some() {
            sensor::SensorPage { device, status }
        } else {
            connect::ConnectPage { device, status }
        }
    }
}
