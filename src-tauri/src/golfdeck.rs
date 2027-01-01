//! Seed Golf Deck profiles the first time an Ajazz AKP153 / AKP153E or a Soomfon 15-key deck is seen,
//! and bring an existing deck's pages up to a newer bundled pack without losing the user's edits
//! (the page work itself is in golfdeck_upgrade.rs).

use crate::golfdeck_seed::{GOLF_HOME, PageSetHealth, copy_bundled_into, install_staged, page_set_health, restore_golf_home, select_golf_home};
use crate::golfdeck_seed;
use crate::golfdeck_upgrade::{GOLF_HOME_FILE, PROFILE_SET, ShippedIndex, Upgrade, correct_set19_interim, prepare_profile_bytes, sync_missing_profiles, upgrade_pages};
use crate::shared::{DeviceInfo, config_dir};

use std::fs;

use anyhow::Context;
use tauri::Manager;

/// Any deck driven by the bundled device plugin (device namespace `99-`) that reports the Golf Deck
/// layout, 3 rows x 6 columns with no encoders or touch strips, is a Sim Deck. That covers the Sim Deck
/// hardware (AKP153, AKP153E 0300:1010 and AKP153E rev. 2 0300:3010, all reported as "Sim Deck"), the
/// Soomfon Stream Controller (1500:3003) and the other clones the plugin supports, whatever name the
/// plugin gives them. The profile folder is the device id (`99-...`), which a rename never changes.
/// The AKP153R models are the one exception: they are different hardware and keep their own pages.
pub fn is_golf_deck(device: &DeviceInfo) -> bool {
	device.id.starts_with("99-") && device.rows == 3 && device.columns == 6 && device.encoders == 0 && device.touchpoints == 0 && !device.name.starts_with("Ajazz AKP153R")
}

/// Two decks registering at the same moment (both plugged in when Sim Deck starts) must not seed,
/// merge or rewrite golfdeck-seed.json at the same time.
static SEED_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn seed_if_needed(device: &DeviceInfo) {
	if !is_golf_deck(device) {
		return;
	}
	let _one_at_a_time = SEED_LOCK.lock().await;
	if let Err(error) = seed(device).await {
		log::warn!("Golf Deck profile seed skipped for {}: {error:#}", device.id);
	}
}

async fn seed(device: &DeviceInfo) -> Result<(), anyhow::Error> {
	if device.id.contains('/') || device.id.contains('\\') || device.id.contains("..") {
		anyhow::bail!("refusing to seed profiles for unsafe device id");
	}

	let profiles_root = config_dir().join("profiles");
	let dest = profiles_root.join(&device.id);
	let bundled = bundled_profile_dir()?;
	let backups = config_dir().join("golfdeck-backups").join(&device.id);
	let images = config_dir().join("images").join(&device.id);
	let applied = read_applied_set(&device.id);
	// A deck the app registered before it was supported (e.g. a Soomfon on 2.15.1) only has OpenDeck's
	// empty "Default" page. Treat that as a fresh device so Golf Home is seeded and selected.
	let health = page_set_health(&dest);
	let fresh = matches!(health, PageSetHealth::Missing | PageSetHealth::BlankDefault | PageSetHealth::Unreadable);
	if health == PageSetHealth::Unreadable {
		// Nothing in the folder can be read as a page: keep the old files aside and set the deck up again.
		let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
		let backup = backups.join(format!("unreadable-{stamp}"));
		if let Some(parent) = backup.parent() {
			fs::create_dir_all(parent)?;
		}
		fs::rename(&dest, &backup)?;
		log::warn!("Pages for {} were unreadable; kept them in {} and setting the deck up again", device.id, backup.display());
	}
	if health == PageSetHealth::NeedsGolfHome {
		let bundled_home = fs::read(bundled.join(GOLF_HOME_FILE)).with_context(|| format!("reading bundled {GOLF_HOME_FILE}"))?;
		let prepared = prepare_profile_bytes(&bundled_home, &device.id, GOLF_HOME_FILE);
		if restore_golf_home(&dest, &prepared, &backups.join("repair"))? {
			select_golf_home(&profiles_root, &device.id, &dest)?;
			forget_loaded_profile(&device.id, GOLF_HOME).await;
			log::warn!("Golf Home was missing or unreadable for {}; restored the bundled page (other pages untouched)", device.id);
		}
	}
	if !fresh {
		let interim_checked = backups.join("set19-ctrl-m").join("done").exists();
		let interim = Upgrade {
			dest: &dest,
			bundled: &bundled,
			device_id: &device.id,
			backups: &backups,
			images: Some(&images),
			applied,
			shipped: ShippedIndex::bundled(),
		};
		if !interim_checked && applied == PROFILE_SET {
			match correct_set19_interim(&interim, true) {
				Ok(updated) => {
					for name in updated {
						forget_loaded_profile(&device.id, &name).await;
					}
				}
				Err(error) => log::warn!("Muni Golf Mulligan correction skipped for {}: {error:#}", device.id),
			}
		}
		if applied >= PROFILE_SET {
			// The usual update: the deck already has this pack, so no page is read or written.
			log::info!("Golf Deck profile set {PROFILE_SET} already applied for {}; pages left as they are", device.id);
			return Ok(());
		}
		let upgrade = Upgrade {
			dest: &dest,
			bundled: &bundled,
			device_id: &device.id,
			backups: &backups,
			images: Some(&images),
			applied,
			shipped: ShippedIndex::bundled(),
		};
		let report = upgrade_pages(&upgrade)?;
		forget_loaded_profile(&device.id, GOLF_HOME).await;
		for name in report.updated.iter().chain(report.retired.iter()) {
			forget_loaded_profile(&device.id, name).await;
		}
		if !report.retired.is_empty() {
			select_golf_home(&profiles_root, &device.id, &dest)?;
		}
		if let Err(error) = correct_set19_interim(&interim, false) {
			log::warn!("Could not record the Muni Golf Mulligan correction for {}: {error:#}", device.id);
		}
		write_applied_set(&device.id, PROFILE_SET)?;
		log::info!(
			"Golf Deck profile set {applied} -> {PROFILE_SET} for {}: added [{}], not re-added [{}], Golf Home {}, updated [{}], retired [{}], kept edited [{}]",
			device.id,
			report.added.join(", "),
			report.not_readded.join(", "),
			report.golf_home,
			report.updated.join(", "),
			report.retired.join(", "),
			report.kept.join(", ")
		);
		return Ok(());
	}

	let staging = profiles_root.join(format!(".{}.golfdeck-seed", device.id));
	let copied = copy_bundled_into(&bundled, &staging, &device.id)?;

	// Re-check so a profile saved while we were copying is not replaced.
	if matches!(page_set_health(&dest), PageSetHealth::Healthy | PageSetHealth::NeedsGolfHome) {
		let _ = fs::remove_dir_all(&staging);
		let upgrade = Upgrade {
			dest: &dest,
			bundled: &bundled,
			device_id: &device.id,
			backups: &backups,
			images: Some(&images),
			// The pages were just written by someone else: only fill in what is missing.
			applied: 0,
			shipped: ShippedIndex::bundled(),
		};
		let report = sync_missing_profiles(&upgrade)?;
		forget_loaded_profile(&device.id, GOLF_HOME).await;
		if let Err(error) = fs::create_dir_all(backups.join("set19-ctrl-m")).and_then(|_| fs::write(backups.join("set19-ctrl-m/done"), b"")) {
			log::warn!("Could not record the Muni Golf Mulligan correction for {}: {error}", device.id);
		}
		write_applied_set(&device.id, PROFILE_SET)?;
		log::info!(
			"Golf Deck profiles appeared for {} during seed; added [{}], Golf Home {}",
			device.id,
			report.added.join(", "),
			report.golf_home
		);
		return Ok(());
	}
	install_staged(&profiles_root, &staging, &dest, &device.id)?;
	forget_loaded_profile(&device.id, GOLF_HOME).await;
	if let Err(error) = fs::create_dir_all(backups.join("set19-ctrl-m")).and_then(|_| fs::write(backups.join("set19-ctrl-m/done"), b"")) {
		log::warn!("Could not record the Muni Golf Mulligan correction for {}: {error}", device.id);
	}
	write_applied_set(&device.id, PROFILE_SET)?;
	log::info!("Seeded {copied} Golf Deck profiles for {} and selected {GOLF_HOME}", device.id);
	Ok(())
}

/// Drop a cached profile so the next load reads the file we just wrote.
async fn forget_loaded_profile(device_id: &str, profile: &str) {
	crate::store::profiles::PROFILE_STORES.write().await.remove_profile(device_id, profile);
}

fn seed_state_path() -> std::path::PathBuf {
	config_dir().join("golfdeck-seed.json")
}

fn read_applied_set(device_id: &str) -> u32 {
	golfdeck_seed::read_applied_set_at(&seed_state_path(), device_id)
}

fn write_applied_set(device_id: &str, set: u32) -> Result<(), anyhow::Error> {
	golfdeck_seed::write_applied_set_at(&seed_state_path(), device_id, set, PROFILE_SET)
}

fn bundled_profile_dir() -> Result<std::path::PathBuf, anyhow::Error> {
	let app = crate::APP_HANDLE.get().context("application handle is not set")?;
	let path = app
		.path()
		.resolve("golfdeck-profiles", tauri::path::BaseDirectory::Resource)
		.context("Golf Deck profiles are not bundled")?;
	if !path.is_dir() {
		anyhow::bail!("bundled Golf Deck profiles missing at {}", path.display());
	}
	Ok(path)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::golfdeck_seed::rewrite_device_ids;

	#[test]
	fn rewrites_full_context_and_device_setting() {
		let mut value = serde_json::json!({
			"context": "99-355499441494-153E.Golf Home.Keypad.0.0",
			"settings": { "device": "99-OLD", "profile": "GSPro" },
			"children": [{ "context": "99-355499441494-153E.GSPro 2.Encoder.1.0" }]
		});
		assert!(rewrite_device_ids(&mut value, "99-NEW"));
		assert_eq!(value["context"], "99-NEW.Golf Home.Keypad.0.0");
		assert_eq!(value["settings"]["device"], "99-NEW");
		assert_eq!(value["settings"]["profile"], "GSPro");
		assert_eq!(value["children"][0]["context"], "99-NEW.GSPro 2.Encoder.1.0");
	}

	#[test]
	fn leaves_portable_profiles_alone() {
		let original = serde_json::json!({
			"context": "Keypad.0.0",
			"settings": { "device": null, "profile": "GSPro" },
			"image": "data:image/png;base64,aaaa"
		});
		let mut value = original.clone();
		assert!(!rewrite_device_ids(&mut value, "99-NEW"));
		assert_eq!(value, original);
	}

	fn deck(id: &str, name: &str, rows: u8, columns: u8) -> DeviceInfo {
		DeviceInfo {
			id: id.to_owned(),
			plugin: String::new(),
			name: name.to_owned(),
			rows,
			columns,
			encoders: 0,
			touchpoints: 0,
			infobars: 0,
			r#type: 0,
		}
	}

	/// Every USB deck the device plugin supports, with the id and name the plugin registers it under
	/// (the plugin always reports 3 rows x 6 columns): all are Sim Decks except the AKP153R models.
	#[test]
	fn every_vid_pid_the_plugin_supports_is_a_golf_deck_except_the_r_models() {
		use crate::device_test::{KNOWN, device_id_for};
		assert!(KNOWN.len() >= 17);
		let mut ids = std::collections::HashSet::new();
		for known in KNOWN {
			let id = device_id_for(known, "SERIAL123");
			let info = deck(&id, known.plugin_name, 3, 6);
			let is_r = known.pid == 0x1020 || known.pid == 0x3011;
			assert_eq!(is_golf_deck(&info), !is_r, "{:04X}:{:04X} {}", known.vid, known.pid, known.plugin_name);
			// A v1 deck shares the fixed serial, so its id is only unique per model suffix; v3 decks use the serial.
			assert!(id.starts_with("99-"));
			if known.v1_suffix.is_none() {
				assert!(id.ends_with("SERIAL123"));
			}
			ids.insert((id, known.vid, known.pid));
		}
		// Both Ajazz variants, the original, and the Soomfon by VID/PID.
		for (vid, pid) in [(0x0300u16, 0x3010u16), (0x0300, 0x1010), (0x5548, 0x6674), (0x1500, 0x3003)] {
			let known = KNOWN.iter().find(|k| k.vid == vid && k.pid == pid).unwrap();
			assert!(is_golf_deck(&deck(&device_id_for(known, "S"), known.plugin_name, 3, 6)), "{vid:04X}:{pid:04X}");
		}
	}

	/// The decision is by capability, not by the name string: the old Ajazz names, a renamed deck and a
	/// brand-new clone all qualify when they report the Golf Deck layout in the plugin's namespace.
	#[test]
	fn golf_deck_is_decided_by_layout_and_namespace_not_name() {
		for name in ["Sim Deck", "Ajazz AKP153", "Ajazz AKP153E", "Ajazz AKP153E (rev. 2)", "Soomfon Stream Controller", "Some New Clone", ""] {
			assert!(is_golf_deck(&deck("99-355499441494-153E", name, 3, 6)), "{name}");
		}
		assert!(!is_golf_deck(&deck("99-X1", "Ajazz AKP153R", 3, 6)));
		assert!(!is_golf_deck(&deck("99-X1", "Ajazz AKP153R (rev. 2)", 3, 6)));
		assert!(!is_golf_deck(&deck("sd-123", "Sim Deck", 3, 6)), "other plugins' decks are never seeded");
		assert!(!is_golf_deck(&deck("99-X1", "Sim Deck", 2, 3)), "a different layout is not a Golf Deck");
		assert!(!is_golf_deck(&deck("99-X1", "Sim Deck", 4, 8)));
		let mut with_dial = deck("99-X1", "Sim Deck", 3, 6);
		with_dial.encoders = 2;
		assert!(!is_golf_deck(&with_dial));
	}
}
