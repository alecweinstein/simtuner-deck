use super::PayloadEvent;

use crate::plugins::DEVICE_NAMESPACES;
use crate::shared::DEVICES;
use crate::store::profiles::get_device_profiles;

use serde::Deserialize;

pub async fn register_device(uuid: &str, mut event: PayloadEvent<crate::shared::DeviceInfo>) -> Result<(), anyhow::Error> {
	if uuid.is_empty() || Some(uuid) == DEVICE_NAMESPACES.read().await.get(&event.payload.id[..2]).map(|x| x.as_str()) {
		// A newly registered connection cannot still be holding an earlier press.
		crate::events::outbound::keypad::release_device(&event.payload.id).await;
		// Seed before profile stores load so a replaced Golf Home is what gets cached.
		crate::golfdeck::seed_if_needed(&event.payload).await;
		if let Ok(profiles) = get_device_profiles(&event.payload.id) {
			let mut profile_stores = crate::store::profiles::PROFILE_STORES.write().await;
			for profile in profiles {
				// This is called to initialise the store for each profile when the device is registered.
				if let Err(e) = profile_stores.get_profile_store_mut(&event.payload, &profile).await {
					log::error!("{}", e);
				}
			}
		}

		log::info!(
			"Device registered: {} \"{}\" ({} rows x {} columns), {} deck(s) now connected",
			event.payload.id,
			event.payload.name,
			event.payload.rows,
			event.payload.columns,
			DEVICES.len() + usize::from(!DEVICES.contains_key(&event.payload.id))
		);
		event.payload.plugin = uuid.to_owned();
		let _ = crate::events::outbound::devices::device_did_connect(&event.payload.id, (&event.payload).into()).await;
		DEVICES.insert(event.payload.id.clone(), event.payload.clone());
		let _ = crate::events::outbound::devices::set_device_brightness(&event.payload.id, crate::store::get_settings().value.brightness).await;
		let _ = crate::device_sleep::apply_initial_device_sleep(&event.payload.id).await;
		crate::idle_photos::preslice_for_device(&event.payload);
		crate::events::frontend::update_devices().await;

		let mut locks = crate::store::profiles::acquire_locks_mut().await;
		let selected_profile = locks.device_stores.get_selected_profile(&event.payload.id)?;
		let profile = locks.profile_stores.get_profile_store(&DEVICES.get(&event.payload.id).unwrap(), &selected_profile)?;
		for instance in profile
			.value
			.keys
			.iter()
			.flatten()
			.chain(profile.value.sliders.iter().flatten())
			.chain(profile.value.infobars.iter().flatten())
		{
			let _ = crate::events::outbound::will_appear::will_appear(instance).await;
		}
		drop(locks);

		// A fresh start re-initialises the deck a second time once everything has settled; do the
		// same here so an unplugged and replugged deck fully recovers without restarting Sim Deck.
		crate::replug::reinit_after_register(event.payload.id.clone());

		Ok(())
	} else {
		Err(anyhow::anyhow!("plugin {uuid} is not registered for device namespace {}", &event.payload.id[..2]))
	}
}

pub async fn deregister_device(uuid: &str, event: PayloadEvent<String>) -> Result<(), anyhow::Error> {
	if uuid.is_empty() || Some(uuid) == DEVICE_NAMESPACES.read().await.get(&event.payload[..2]).map(|x| x.as_str()) {
		let mut locks = crate::store::profiles::acquire_locks_mut().await;
		crate::events::outbound::keypad::release_device(&event.payload).await;
		if !DEVICES.contains_key(&event.payload) {
			return Ok(());
		}


		let selected_profile = locks.device_stores.get_selected_profile(&event.payload)?;
		let profile = locks.profile_stores.get_profile_store(&DEVICES.get(&event.payload).unwrap(), &selected_profile)?;
		for instance in profile
			.value
			.keys
			.iter()
			.flatten()
			.chain(profile.value.sliders.iter().flatten())
			.chain(profile.value.infobars.iter().flatten())
		{
			let _ = crate::events::outbound::will_appear::will_disappear(instance, false).await;
		}

		// Flush any pending profile writes before removing the device.
		if let Err(error) = crate::store::profiles::save_profile_now(&event.payload, &mut locks).await {
			log::error!("Failed to flush profile for device {}: {error}", event.payload);
		}

		if let Ok(profiles) = get_device_profiles(&event.payload) {
			for profile in profiles {
				locks.profile_stores.remove_profile(&event.payload, &profile);
			}
		}

		drop(locks);

		let _ = crate::events::outbound::devices::device_did_disconnect(&event.payload).await;
		DEVICES.remove(&event.payload);
		log::info!("Device deregistered: {}, {} deck(s) still connected", event.payload, DEVICES.len());
		crate::device_sleep::deregister_device(&event.payload);
		crate::events::frontend::update_devices().await;

		Ok(())
	} else {
		Err(anyhow::anyhow!("plugin {uuid} is not registered for device namespace {}", &event.payload[..2]))
	}
}

#[derive(Deserialize)]
pub struct PressPayload {
	pub device: String,
	pub position: u8,
}

pub async fn key_down(event: PayloadEvent<PressPayload>) -> Result<(), anyhow::Error> {
	// The press that wakes an idle deck only wakes it (its key-up is swallowed too).
	if crate::device_sleep::key_event(&event.payload.device, event.payload.position, true).await {
		crate::events::outbound::keypad::cancel_key(&event.payload.device, event.payload.position).await;
		return Ok(());
	}
	if crate::device_test::on_key(&event.payload.device, event.payload.position, true) {
		crate::events::outbound::keypad::cancel_key(&event.payload.device, event.payload.position).await;
		return Ok(());
	}
	crate::events::outbound::keypad::key_down(&event.payload.device, event.payload.position).await
}

pub async fn key_up(event: PayloadEvent<PressPayload>) -> Result<(), anyhow::Error> {
	let pending = crate::events::outbound::keypad::has_pending_input(&event.payload.device, event.payload.position);
	let sleep_swallowed = crate::device_sleep::key_event(&event.payload.device, event.payload.position, false).await;
	if sleep_swallowed && !pending {
		return Ok(());
	}
	let test_swallowed = crate::device_test::on_key(&event.payload.device, event.payload.position, false);
	if test_swallowed && !pending {
		return Ok(());
	}
	// A simulated input that is still held must always receive its release.
	crate::events::outbound::keypad::key_up(&event.payload.device, event.payload.position).await
}

#[derive(Deserialize)]
pub struct TicksPayload {
	pub device: String,
	pub position: u8,
	pub ticks: i16,
}

pub async fn encoder_change(event: PayloadEvent<TicksPayload>) -> Result<(), anyhow::Error> {
	if crate::device_sleep::note_activity(&event.payload.device).await.unwrap_or(false) {
		return Ok(());
	}
	crate::events::outbound::encoder::dial_rotate(&event.payload.device, event.payload.position, event.payload.ticks).await
}

pub async fn encoder_down(event: PayloadEvent<PressPayload>) -> Result<(), anyhow::Error> {
	if crate::device_sleep::note_activity(&event.payload.device).await.unwrap_or(false) {
		return Ok(());
	}
	crate::events::outbound::encoder::dial_press(&event.payload.device, "dialDown", event.payload.position).await
}

pub async fn encoder_up(event: PayloadEvent<PressPayload>) -> Result<(), anyhow::Error> {
	if crate::device_sleep::note_activity(&event.payload.device).await.unwrap_or(false) {
		return Ok(());
	}
	crate::events::outbound::encoder::dial_press(&event.payload.device, "dialUp", event.payload.position).await
}

#[derive(Deserialize)]
pub struct TouchscreenPressPayload {
	pub device: String,
	pub position: u8,
	pub x: u16,
	pub y: u16,
	#[serde(default)]
	pub hold: bool,
}

pub async fn touchscreen_press(event: PayloadEvent<TouchscreenPressPayload>) -> Result<(), anyhow::Error> {
	if crate::device_sleep::note_activity(&event.payload.device).await.unwrap_or(false) {
		return Ok(());
	}
	crate::events::outbound::encoder::touch_tap(&event.payload.device, event.payload.position, event.payload.x, event.payload.y, event.payload.hold).await
}

pub async fn rerender_images(_event: PayloadEvent<String>) -> Result<(), anyhow::Error> {
	crate::events::frontend::profiles::rerender_images(crate::APP_HANDLE.get().unwrap()).await?;
	Ok(())
}
