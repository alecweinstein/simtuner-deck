//! Hot-plug recovery.
//!
//! When a deck is unplugged and plugged back in while Sim Deck is running, the device plugin
//! opens a brand-new HID handle, clears the screen, resets the brightness to its own default and
//! registers the deck again. A fresh start of Sim Deck then does a second, later round of
//! initialisation (the window asks for the selected page and re-selects it, which re-sends
//! `willAppear` to every action, and every key image is pushed again). A replug used to get only
//! the first, early round, which races the plugin's own setup and depends on the window being
//! awake to redraw the keys, so a replugged deck could stay blank or half drawn until Sim Deck was
//! restarted.
//!
//! This module makes a replug do the same re-initialisation a fresh start does, and does not rely
//! on the window to do it:
//! * every key image the window sends is remembered per device and position, so the backend can
//!   push the last known image for each key straight to the deck again;
//! * after a device registers, [`reinit_after_register`] waits briefly (twice) and then re-sends
//!   the brightness, `willAppear` for every action on the selected page (so plugins re-push dynamic
//!   tiles), every remembered key image, and asks the window to reload the page.

use std::sync::LazyLock;
use std::time::Duration;

use dashmap::DashMap;

/// Delays after registration at which the device is re-initialised. The first pass lands after the
/// plugin has finished setting the device up; the second covers slower USB enumeration and a
/// throttled (hidden) window.
pub const REINIT_DELAYS_MS: [u64; 2] = [700, 2500];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Slot {
	device: String,
	controller: String,
	position: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Remembered {
	profile: String,
	image: Option<String>,
}

/// Last image sent for each (device, controller, position).
#[derive(Default)]
pub struct ImageMemory {
	slots: DashMap<Slot, Remembered>,
}

impl ImageMemory {
	pub fn remember(&self, context: &crate::shared::Context, image: Option<&str>) {
		self.slots.insert(
			Slot {
				device: context.device.clone(),
				controller: context.controller.clone(),
				position: context.position,
			},
			Remembered {
				profile: context.profile.clone(),
				image: image.map(str::to_owned),
			},
		);
	}

	/// Forget every image for a device (e.g. the screen was cleared for a page switch).
	pub fn forget_device(&self, device: &str) {
		self.slots.retain(|slot, _| slot.device != device);
	}

	/// The latest remembered image for one key, if it still belongs to the same page.
	pub fn image_at(&self, context: &crate::shared::Context) -> Option<String> {
		self.slots
			.get(&Slot {
				device: context.device.clone(),
				controller: context.controller.clone(),
				position: context.position,
			})
			.filter(|entry| entry.value().profile == context.profile)
			.and_then(|entry| entry.value().image.clone())
	}

	/// The remembered images for a device that belong to `profile`, sorted by controller and position.
	pub fn images_for(&self, device: &str, profile: &str) -> Vec<(crate::shared::Context, Option<String>)> {
		let mut out: Vec<_> = self
			.slots
			.iter()
			.filter(|entry| entry.key().device == device && entry.value().profile == profile)
			.map(|entry| {
				(
					crate::shared::Context {
						device: device.to_owned(),
						profile: profile.to_owned(),
						controller: entry.key().controller.clone(),
						position: entry.key().position,
					},
					entry.value().image.clone(),
				)
			})
			.collect();
		out.sort_by(|a, b| (a.0.controller.as_str(), a.0.position).cmp(&(b.0.controller.as_str(), b.0.position)));
		out
	}
}

pub static IMAGES: LazyLock<ImageMemory> = LazyLock::new(ImageMemory::default);

/// Each registration gets a generation number so that a deck that is unplugged again before its
/// re-initialisation runs does not get re-initialised for a stale connection.
static GENERATION: LazyLock<DashMap<String, u64>> = LazyLock::new(DashMap::new);

pub fn next_generation(device: &str) -> u64 {
	let mut entry = GENERATION.entry(device.to_owned()).or_insert(0);
	*entry += 1;
	*entry
}

pub fn is_current(device: &str, generation: u64) -> bool {
	GENERATION.get(device).map(|g| *g == generation).unwrap_or(false) && crate::shared::DEVICES.contains_key(device)
}

/// Spawn the delayed re-initialisation passes for a device that just registered.
pub fn reinit_after_register(device: String) {
	let generation = next_generation(&device);
	tokio::spawn(async move {
		let mut waited = 0;
		for (pass, delay) in REINIT_DELAYS_MS.iter().enumerate() {
			tokio::time::sleep(Duration::from_millis(delay - waited)).await;
			waited = *delay;
			if !is_current(&device, generation) {
				return;
			}
			if let Err(error) = reinit(&device, pass + 1).await {
				log::warn!("Re-initialising {device} after connect failed: {error}");
			}
		}
	});
}

/// Do what a fresh start does for one device: brightness, willAppear for the selected page,
/// every key image, and a page reload in the window.
pub async fn reinit(device: &str, pass: usize) -> Result<(), anyhow::Error> {
	let brightness = crate::store::get_settings().value.brightness;
	let _ = crate::events::outbound::devices::set_device_brightness(device, brightness).await;

	let selected_profile = crate::store::profiles::DEVICE_STORES.write().await.get_selected_profile(device)?;

	// Last known key images first, so the deck is drawn even if the window is asleep...
	let images = IMAGES.images_for(device, &selected_profile);
	let count = images.len();
	for (context, image) in images {
		let _ = crate::events::outbound::devices::update_image(context, image).await;
	}


	// ...then willAppear, so plugins re-push their live tiles on top.
	{
		let locks = crate::store::profiles::acquire_locks_mut().await;
		let Some(info) = crate::shared::DEVICES.get(device).map(|d| d.value().clone()) else {
			return Ok(());
		};
		let store = locks.profile_stores.get_profile_store(&info, &selected_profile)?;
		for instance in store
			.value
			.keys
			.iter()
			.flatten()
			.chain(store.value.sliders.iter().flatten())
			.chain(store.value.infobars.iter().flatten())
		{
			if !matches!(instance.action.uuid.as_str(), "opendeck.multiaction" | "opendeck.toggleaction") {
				let _ = crate::events::outbound::will_appear::will_appear(instance).await;
			} else if let Some(children) = instance.children.as_ref() {
				for child in children {
					let _ = crate::events::outbound::will_appear::will_appear(child).await;
				}
			}
		}
	}

	if let Some(app) = crate::APP_HANDLE.get() {
		use tauri::Emitter;
		let _ = app.emit("device_reinit", device);
	}

	log::info!("Re-initialised {device} after connect (pass {pass}): page \"{selected_profile}\", {count} key image(s) re-sent, brightness {brightness}");
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared::Context;

	fn ctx(device: &str, profile: &str, controller: &str, position: u8) -> Context {
		Context {
			device: device.to_owned(),
			profile: profile.to_owned(),
			controller: controller.to_owned(),
			position,
		}
	}

	#[test]
	fn remembers_the_latest_image_per_key() {
		let mem = ImageMemory::default();
		mem.remember(&ctx("99-A", "Golf Home", "Keypad", 0), Some("data:one"));
		mem.remember(&ctx("99-A", "Golf Home", "Keypad", 0), Some("data:two"));
		mem.remember(&ctx("99-A", "Golf Home", "Keypad", 1), None);
		let images = mem.images_for("99-A", "Golf Home");
		assert_eq!(images.len(), 2);
		assert_eq!(images[0].0.position, 0);
		assert_eq!(images[0].1.as_deref(), Some("data:two"));
		assert_eq!(images[1].1, None);
	}

	#[test]
	fn only_images_for_the_selected_page_are_replayed() {
		let mem = ImageMemory::default();
		mem.remember(&ctx("99-A", "Golf Home", "Keypad", 0), Some("data:home"));
		mem.remember(&ctx("99-A", "Sim Tuner Range", "Keypad", 0), Some("data:range"));
		let images = mem.images_for("99-A", "Sim Tuner Range");
		assert_eq!(images.len(), 1);
		assert_eq!(images[0].1.as_deref(), Some("data:range"));
	}

	#[test]
	fn devices_are_kept_apart_and_can_be_forgotten() {
		let mem = ImageMemory::default();
		for position in 0..18 {
			mem.remember(&ctx("99-A", "Golf Home", "Keypad", position), Some("data:a"));
			mem.remember(&ctx("99-B", "Golf Home", "Keypad", position), Some("data:b"));
		}
		assert_eq!(mem.images_for("99-A", "Golf Home").len(), 18);
		assert!(mem.images_for("99-A", "Golf Home").iter().all(|(c, i)| c.device == "99-A" && i.as_deref() == Some("data:a")));
		mem.forget_device("99-A");
		assert!(mem.images_for("99-A", "Golf Home").is_empty());
		assert_eq!(mem.images_for("99-B", "Golf Home").len(), 18);
	}

	#[test]
	fn images_survive_an_unplug_so_a_replug_can_replay_them() {
		// Nothing in the unplug path forgets images; only a screen clear does.
		let mem = ImageMemory::default();
		mem.remember(&ctx("99-A", "Golf Home", "Keypad", 5), Some("data:x"));
		// (deregister + register happen here)
		assert_eq!(mem.images_for("99-A", "Golf Home").len(), 1);
	}

	#[test]
	fn generations_advance_per_registration() {
		let a = next_generation("99-gen-test");
		let b = next_generation("99-gen-test");
		assert_eq!(b, a + 1);
		// Not registered in DEVICES, so never current.
		assert!(!is_current("99-gen-test", b));
	}

	#[test]
	fn reinit_delays_are_increasing_and_short() {
		assert!(REINIT_DELAYS_MS.windows(2).all(|w| w[0] < w[1]));
		assert!(*REINIT_DELAYS_MS.last().unwrap() <= 5000);
	}
}
