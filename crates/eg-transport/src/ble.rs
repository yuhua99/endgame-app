use std::future::Future;
use std::time::Duration;

use bluest::{Adapter, ConnectionEvent, Device};
use futures::StreamExt;
use tokio::sync::{mpsc, oneshot};
use uuid::{uuid, Uuid};

use crate::{Error, Result};

const STREAM_SVC: Uuid = uuid!("15e68481-64c1-405f-970c-c8f3338cfc97");
const STREAM_CHRC: Uuid = uuid!("15e68482-64c1-405f-970c-c8f3338cfc97");
const QUERY_TIME: Duration = Duration::from_secs(3);
const STEP_TIME: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct DeviceInfo {
    pub name: String,
    adapter: Adapter,
    device: Device,
}

/// Runs BLE work on a tokio worker thread. The UI thread is a COM single-threaded apartment
/// (WebView2), where awaiting WinRT Bluetooth calls can hang.
async fn off_ui_thread<T: Send + 'static>(work: impl Future<Output = Result<T>> + Send + 'static) -> Result<T> {
    match tokio::spawn(work).await {
        Ok(result) => result,
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

/// Sends connected devices exposing the stream service to `found` as they are checked.
/// ZMK does not advertise the service, so only devices already connected to this computer are found.
pub async fn scan(found: mpsc::UnboundedSender<DeviceInfo>) -> Result<()> {
    off_ui_thread(scan_devices(found)).await
}

/// Bounds a setup step and logs it, so a hang shows up as an error naming the step.
async fn step<T>(what: &'static str, work: impl Future<Output = T>) -> Result<T> {
    log::info!("scan: {what}…");
    tokio::time::timeout(STEP_TIME, work).await.map_err(|_| Error::Timeout(what))
}

async fn scan_devices(found: mpsc::UnboundedSender<DeviceInfo>) -> Result<()> {
    let adapter = step("getting the Bluetooth adapter", Adapter::default()).await?.ok_or(Error::NoAdapter)?;
    step("waiting for Bluetooth to be on", adapter.wait_available()).await??;

    // Windows matches connected devices against its cached service list, which may lack the
    // stream service. So ask each connected device directly (uncached), as Web Bluetooth does.
    // CoreBluetooth lists system connections only by service.
    #[cfg(target_os = "macos")]
    let connected = adapter.connected_devices_with_services(&[STREAM_SVC]);
    #[cfg(not(target_os = "macos"))]
    let connected = adapter.connected_devices();
    let connected = step("listing connected devices", connected).await?.unwrap_or_else(|e| {
        log::warn!("scan: listing connected devices failed: {e}");
        Vec::new()
    });
    log::info!("scan: {} connected BLE devices", connected.len());
    for device in connected {
        let has_stream = tokio::time::timeout(QUERY_TIME, has_service(&adapter, &device, STREAM_SVC)).await;
        let name = device.name_async().await.unwrap_or_else(|_| "Unknown".into());
        match has_stream {
            Ok(Ok(true)) => {
                log::info!("scan: {name} has the stream service");
                let _ = found.send(DeviceInfo { name, adapter: adapter.clone(), device });
            }
            Ok(Ok(false)) => log::info!("scan: {name} has no stream service"),
            Ok(Err(e)) => log::info!("scan: {name}: {e}"),
            Err(_) => log::info!("scan: {name}: service query timed out"),
        }
    }
    Ok(())
}

/// macOS queries services only on a connection the app makes itself; elsewhere this is a no-op.
async fn connect(adapter: &Adapter, device: &Device) -> Result<()> {
    if !device.is_connected().await {
        adapter.connect_device(device).await?;
    }
    Ok(())
}

/// Uncached GATT query. Uses `uuid_async` because bluer's `discover_services_with_uuid`
/// reads UUIDs with a blocking call that panics on errors.
async fn has_service(adapter: &Adapter, device: &Device, uuid: Uuid) -> Result<bool> {
    connect(adapter, device).await?;
    for service in device.discover_services().await? {
        if service.uuid_async().await? == uuid {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Subscribes to the sensor stream. The receiver ends when the device disconnects,
/// notifications fail, or the caller drops it.
pub async fn subscribe(info: &DeviceInfo) -> Result<mpsc::UnboundedReceiver<Vec<u8>>> {
    let info = info.clone();
    off_ui_thread(async move { stream(info).await }).await
}

async fn stream(info: DeviceInfo) -> Result<mpsc::UnboundedReceiver<Vec<u8>>> {
    tokio::time::timeout(QUERY_TIME, connect(&info.adapter, &info.device))
        .await
        .map_err(|_| Error::Timeout("connecting"))??;
    let service = info.device.discover_services_with_uuid(STREAM_SVC).await?.into_iter().next();
    let service = service.ok_or(Error::NotFound("stream service"))?;
    let chrc = service.discover_characteristics_with_uuid(STREAM_CHRC).await?.into_iter().next();
    let chrc = chrc.ok_or(Error::NotFound("stream characteristic"))?;

    let (tx, rx) = mpsc::unbounded_channel();
    let (ready_tx, ready_rx) = oneshot::channel();
    tokio::spawn(async move {
        let subscribed = async {
            let events = info.adapter.device_connection_events(&info.device).await?;
            let notes = chrc.notify().await?;
            Ok::<_, bluest::Error>((events, notes))
        };
        let (mut events, mut notes) = match subscribed.await {
            Ok(s) => {
                let _ = ready_tx.send(Ok(()));
                s
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
                return;
            }
        };
        loop {
            tokio::select! {
                _ = tx.closed() => break,
                note = notes.next() => match note {
                    Some(Ok(data)) => if tx.send(data).is_err() { break },
                    Some(Err(e)) => { log::warn!("ble notify: {e}"); break }
                    None => break,
                },
                event = events.next() => if matches!(event, None | Some(ConnectionEvent::Disconnected)) {
                    log::debug!("ble disconnected");
                    break;
                },
            }
        }
    });
    ready_rx.await.expect("stream task sends ready before exiting")?;
    Ok(rx)
}
