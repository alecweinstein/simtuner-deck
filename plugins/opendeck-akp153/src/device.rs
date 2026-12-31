use data_url::DataUrl;
use image::load_from_memory_with_format;
use mirajazz::{device::Device, error::MirajazzError, state::DeviceStateUpdate};
use openaction::{OUTBOUND_EVENT_MANAGER, SetImageEvent};
use std::{sync::Arc, time::Duration};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::{
    DEVICES, FLUSH_NOTIFY, TOKENS,
    inputs::opendeck_to_device,
    mappings::{
        COL_COUNT, CandidateDevice, ENCODER_COUNT, KEY_COUNT, Kind, ROW_COUNT,
        get_image_format_for_key,
    },
};

/// Initializes a device and listens for events
pub async fn device_task(candidate: CandidateDevice, token: CancellationToken) {
    log::info!("Running device task for {:?}", candidate);

    // Wrap in a closure so we can use `?` operator
    let device = async || -> Result<Device, MirajazzError> {
        let device = connect(&candidate).await?;

        device.set_brightness(50).await?;
        device.clear_all_button_images().await?;
        device.flush().await?;

        Ok(device)
    }()
    .await;

    let device: Device = match device {
        Ok(device) => device,
        Err(err) => {
            handle_error(&candidate.id, err).await;

            log::error!(
                "Had error during device init, finishing device task: {:?}",
                candidate
            );

            return;
        }
    };

    log::info!("Registering device {}", candidate.id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound
            .register_device(
                candidate.id.clone(),
                candidate.kind.human_name(),
                ROW_COUNT as u8,
                COL_COUNT as u8,
                ENCODER_COUNT as u8,
                0,
            )
            .await
            .unwrap();
    }

    DEVICES.write().await.insert(candidate.id.clone(), device);

    let flush_notify = Arc::new(Notify::new());
    FLUSH_NOTIFY
        .write()
        .await
        .insert(candidate.id.clone(), flush_notify.clone());

    tokio::select! {
        _ = device_events_task(&candidate) => {},
        _ = device_flush_task(&candidate.id, flush_notify, token.clone()) => {},
        _ = token.cancelled() => {}
    };

    FLUSH_NOTIFY.write().await.remove(&candidate.id);

    log::info!("Shutting down device {:?}", candidate);

    if let Some(device) = DEVICES.read().await.get(&candidate.id) {
        device.shutdown().await.ok();
    }

    log::info!("Device task finished for {:?}", candidate);
}

/// Handles errors, returning true if should continue, returning false if an error is fatal
pub async fn handle_error(id: &String, err: MirajazzError) -> bool {
    log::error!("Device {} error: {}", id, err);

    // Some errors are not critical and can be ignored without sending disconnected event
    if matches!(err, MirajazzError::ImageError(_) | MirajazzError::BadData) {
        return true;
    }

    log::info!("Deregistering device {}", id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound.deregister_device(id.clone()).await.unwrap();
    }

    log::info!("Cancelling tasks for device {}", id);
    if let Some(token) = TOKENS.read().await.get(id) {
        token.cancel();
    }

    log::info!("Removing device {} from the list", id);
    DEVICES.write().await.remove(id);

    log::info!("Finished clean-up for {}", id);

    false
}

pub async fn connect(candidate: &CandidateDevice) -> Result<Device, MirajazzError> {
    let result = Device::connect(
        &candidate.dev,
        candidate.kind.protocol_version(),
        KEY_COUNT,
        ENCODER_COUNT,
    )
    .await;

    match result {
        Ok(device) => Ok(device),
        Err(e) => {
            log::error!("Error while connecting to device: {e}");

            Err(e)
        }
    }
}

/// Quiet window after the last set_button_image before flushing.
const FLUSH_QUIET: Duration = Duration::from_millis(50);
/// Upper bound from the first pending image to the flush. Without it, images
/// arriving faster than FLUSH_QUIET (e.g. a replay clip) would keep resetting
/// the quiet window and the keys would never update.
const FLUSH_MAX_WAIT: Duration = Duration::from_millis(80);

/// Waits until no new image has arrived for `quiet`, or `max_wait` has passed
/// since the call (the first pending image), whichever comes first. Returns
/// false if the device task was cancelled.
async fn wait_flush_window(notify: &Notify, token: &CancellationToken, quiet: Duration, max_wait: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + max_wait;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return true;
        }
        let wait = quiet.min(deadline - now);
        tokio::select! {
            _ = notify.notified() => {}
            _ = token.cancelled() => return false,
            _ = tokio::time::sleep(wait) => return true,
        }
    }
}

/// Flushes queued images after a short quiet window following the last
/// set_button_image call, and at most FLUSH_MAX_WAIT after the first one.
/// Sleeps entirely when the device is idle — no polling.
async fn device_flush_task(id: &String, notify: Arc<Notify>, token: CancellationToken) {
    loop {
        tokio::select! {
            _ = notify.notified() => {}
            _ = token.cancelled() => break,
        }

        if !wait_flush_window(&notify, &token, FLUSH_QUIET, FLUSH_MAX_WAIT).await {
            return;
        }

        let flush_result = {
            let guard = DEVICES.read().await;
            if let Some(device) = guard.get(id) {
                log::debug!("Flushing pending updates");
                device.flush().await
            } else {
                Ok(())
            }
        };
        if let Err(err) = flush_result {
            handle_error(id, err).await;
            break;
        }
    }
}

/// Handles events from device to OpenDeck
async fn device_events_task(candidate: &CandidateDevice) -> Result<(), MirajazzError> {
    log::info!("Connecting to {} for incoming events", candidate.id);

    let devices_lock = DEVICES.read().await;
    let reader = match devices_lock.get(&candidate.id) {
        Some(device) => device.get_reader(crate::inputs::process_input),
        None => return Ok(()),
    };
    drop(devices_lock);

    log::info!("Connected to {} for incoming events", candidate.id);

    log::info!("Reader is ready for {}", candidate.id);

    loop {
        log::info!("Reading updates...");

        let updates = match reader.read(None).await {
            Ok(updates) => updates,
            Err(e) => {
                if !handle_error(&candidate.id, e).await {
                    break;
                }

                continue;
            }
        };

        for update in updates {
            log::info!("New update: {:#?}", update);

            let id = candidate.id.clone();

            if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
                match update {
                    DeviceStateUpdate::ButtonDown(key) => outbound.key_down(id, key).await.unwrap(),
                    DeviceStateUpdate::ButtonUp(key) => outbound.key_up(id, key).await.unwrap(),
                    DeviceStateUpdate::EncoderDown(encoder) => {
                        outbound.encoder_down(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderUp(encoder) => {
                        outbound.encoder_up(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderTwist(encoder, val) => {
                        outbound
                            .encoder_change(id, encoder, val as i16)
                            .await
                            .unwrap();
                    }
                }
            }
        }
    }

    Ok(())
}

/// Handles different combinations of "set image" event, including clearing the specific buttons and whole device
pub async fn handle_set_image(
    device: &Device,
    id: &str,
    evt: SetImageEvent,
) -> Result<(), MirajazzError> {
    match (evt.position, evt.image) {
        (Some(position), Some(image)) => {
            log::debug!("Setting image for button {}", position);

            // OpenDeck sends image as a data url, so parse it using a library
            let url = DataUrl::process(image.as_str()).unwrap(); // Isn't expected to fail, so unwrap it is
            let (body, _fragment) = url.decode_to_vec().unwrap(); // Same here

            // Allow only image/jpeg mime for now
            if url.mime_type().subtype != "jpeg" {
                log::error!("Incorrect mime type: {}", url.mime_type());

                return Ok(()); // Not a fatal error, enough to just log it
            }

            let image = load_from_memory_with_format(body.as_slice(), image::ImageFormat::Jpeg)?;

            let kind = Kind::from_vid_pid(device.vid, device.pid).unwrap(); // Safe to unwrap here, because device is already filtered

            device
                .set_button_image(
                    opendeck_to_device(position),
                    get_image_format_for_key(&kind, position),
                    image,
                )
                .await?;

            if let Some(notify) = FLUSH_NOTIFY.read().await.get(id) {
                notify.notify_one();
            }
        }
        (Some(position), None) => {
            device
                .clear_button_image(opendeck_to_device(position))
                .await?;

            if let Some(notify) = FLUSH_NOTIFY.read().await.get(id) {
                notify.notify_one();
            }
        }
        (None, None) => {
            device.clear_all_button_images().await?;
            device.flush().await?;
        }
        _ => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[tokio::test]
    async fn flush_window_ends_after_quiet_period() {
        let notify = Notify::new();
        let token = CancellationToken::new();
        let t = Instant::now();
        assert!(wait_flush_window(&notify, &token, Duration::from_millis(30), Duration::from_millis(200)).await);
        let el = t.elapsed();
        assert!(el >= Duration::from_millis(30) && el < Duration::from_millis(150), "{el:?}");
    }

    #[tokio::test]
    async fn continuous_images_still_flush_by_max_wait() {
        // Images every 10 ms (faster than the quiet window) used to postpone
        // the flush forever; now it fires at max_wait.
        let notify = Arc::new(Notify::new());
        let token = CancellationToken::new();
        let n2 = notify.clone();
        let feeder = tokio::spawn(async move {
            loop {
                n2.notify_one();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });
        let t = Instant::now();
        assert!(wait_flush_window(&notify, &token, Duration::from_millis(50), Duration::from_millis(80)).await);
        let el = t.elapsed();
        feeder.abort();
        assert!(el >= Duration::from_millis(75) && el < Duration::from_millis(200), "{el:?}");
    }

    #[tokio::test]
    async fn cancelled_returns_false() {
        let notify = Notify::new();
        let token = CancellationToken::new();
        token.cancel();
        assert!(!wait_flush_window(&notify, &token, Duration::from_millis(50), Duration::from_millis(80)).await);
    }
}
