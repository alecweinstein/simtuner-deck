//! Seed Golf Deck profiles the first time an Ajazz AKP153 / AKP153E is seen.

use crate::shared::{DeviceInfo, config_dir};

use std::fs;
use std::path::Path;

use anyhow::Context;
use tauri::Manager;

const GOLF_HOME: &str = "Golf Home";
const GOLF_HOME_FILE: &str = "Golf Home.json";
/// Bump when the bundled profile pack changes so devices re-run the sync.
/// 1 was Sim Deck 2.14.3 (7 pages). 2 was 2.14.4 (byte hash, which never matched a resaved file).
/// 3 compares Golf Home semantically and fills the new sim keys.
/// 4 (2.14.6) adds Sim Tuner Replay, the new Sim Tuner keys, the PurePlay
/// Heat Map / Green Grid swap, and adaptive strip tiles on every page.
/// 5 (2.14.7) makes Golf Home's strip Sim Tuner logo / CPU temp / GPU temp, always.
/// 6 (2.14.8) adds the Golf Home info keys (time, date, weather, launch
/// monitor, today's shots) in bottom-row slots 12–16 that are empty.
/// 7 (2.14.11) replaces the Sim Tuner and Sim Tuner Replay pages with the
/// menu-led Sim Tuner pages (old copies backed up under set7/) and adds the
/// Sim Tuner Play / Simulator / Device sub-pages.
/// 8 (2.14.12) turns Sim Tuner's Play key into Practice Range (Alt+2 + the
/// Sim Tuner Range page), retires the 2.14.11 Sim Tuner Play page (backed up
/// under set8/, replaced by Sim Tuner Range and Sim Tuner Neon Links) and
/// recolours the Infinite Tees Eye Height keys when they are unmodified.
/// 9 (2.14.14) replaces the Range and Neon Links pages (Session key, Range
/// / Neon Links switch keys at 12/13; old copies backed up under set9/).
/// 10 (2.14.15) replaces the Range page to add the Camera Replay key on 4
/// (old copy backed up under set10/); every other page is untouched.
/// 11 (2.14.18) replaces the Range and Neon Links pages: Fullscreen moves to
/// key 9 and the live Face Impact key takes key 10 on both, plus the Camera
/// Replay key on Neon Links (old copies backed up under set11/).
/// 12 (2.14.19) adds the Square Golf page and retires TGC 2019: Golf Home's
/// TGC 2019 key becomes the Square Golf key (unless Square Golf is already
/// on Golf Home) and the TGC 2019 / TGC 2019 2 pages are removed (backed up
/// under set12/).
const PROFILE_SET: u32 = 12;
/// Pages set 12 removes (after a backup).
const SET12_RETIRED: &[&str] = &["TGC 2019", "TGC 2019 2"];
/// The sim set 12 retires from Golf Home, and the sim that takes its key.
const SET12_OLD_SIM: &str = "TGC 2019";
const SET12_NEW_SIM: &str = "Square Golf";
/// Pages set 11 replaces outright (after a backup): Range and Neon Links with
/// the Face Impact key.
const SET11_REPLACED: &[&str] = &["Sim Tuner Range", "Sim Tuner Neon Links"];
/// Pages set 10 replaces outright (after a backup): Range with the camera
/// replay key.
const SET10_REPLACED: &[&str] = &["Sim Tuner Range"];
/// Pages set 9 replaces outright (after a backup): the 2.14.14 Range / Neon
/// Links layout with Range and Neon Links switch keys at 12/13.
const SET9_REPLACED: &[&str] = &["Sim Tuner Range", "Sim Tuner Neon Links"];
/// 2.14.11 pages that set 8 removes (after a backup).
const SET8_RETIRED: &[&str] = &["Sim Tuner Play"];
/// Infinite Tees Eye Height keys (Alt+1..4).
const SET8_IT_EYE_SLOTS: [usize; 4] = [12, 13, 14, 15];
/// The orange Eye Height key images every pack up to 2.14.11 shipped.
const IT_EYE_OLD_IMAGES: &str = include_str!("../assets/it-eye-height-orange.json");
/// Pages set 7 replaces outright (after a backup); other pages are untouched.
const SET7_REPLACED: &[&str] = &["Sim Tuner", "Sim Tuner Replay"];
/// Golf Home slots set 6 fills, only when empty.
const SET6_GOLF_HOME_SLOTS: [usize; 5] = [12, 13, 14, 15, 16];
/// Pages whose strip slots set 5 replaces with the bundled tiles.
const SET5_STRIP_PROFILES: &[&str] = &[GOLF_HOME];
const STRIP_UUID_PREFIX: &str = "com.simtuner.golfdeck.strip.";
const STRIP_POSITIONS: [usize; 3] = [5, 11, 17];
/// Main-grid keys that set 4 fills in or swaps. A slot is only replaced when it
/// is empty or still holds the binding 2.14.5 shipped (listed below), so keys
/// the user reassigned are kept.
const SET4_KEYS: &[(&str, &[usize])] = &[
	("Sim Tuner", &[2, 3, 4, 10, 12, 13, 14, 15]),
	("PurePlay", &[14]),
	("PurePlay 2", &[0]),
];
/// (profile, position, Simulate Input "down") that 2.14.5 shipped and set 4 replaces.
const SET4_OLD_BINDINGS: &[(&str, usize, &str)] = &[("PurePlay", 14, "[k(uni('g'),c)]"), ("PurePlay 2", 0, "[k(uni('y'),c)]")];
/// Unmodified Golf Home shipped in Sim Deck 2.14.3, before OpenDeck re-saves it.
const GOLF_HOME_V1: &str = include_str!("../assets/golf-home-2.14.3.json");
const SWITCH_PROFILE_UUID: &str = "com.amansprojects.starterpack.switchprofile";
/// Profile names that were already on Golf Home in 2.14.3. Newer switch keys are the ones we merge in.
const V1_HOME_PROFILES: &[&str] = &["GSPro", "PurePlay", "Muni Golf", "Sim Tuner"];

/// Ajazz AKP153, AKP153E (0300:1010), and AKP153E rev. 2 (0300:3010).
/// The bundled plugin reports these as "Sim Deck". The older Ajazz names still match.
/// The profile folder is the device id (`99-…`), which the rename does not change.
pub fn is_golf_deck(device: &DeviceInfo) -> bool {
	device.id.starts_with("99-") && matches!(device.name.as_str(), "Sim Deck" | "Ajazz AKP153" | "Ajazz AKP153E" | "Ajazz AKP153E (rev. 2)")
}

pub async fn seed_if_needed(device: &DeviceInfo) {
	if !is_golf_deck(device) {
		return;
	}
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
	let applied = read_applied_set(&device.id);
	if directory_has_profiles(&dest) {
		if applied >= PROFILE_SET {
			log::info!("Golf Deck profile set {PROFILE_SET} already applied for {}", device.id);
			return Ok(());
		}
		let report = sync_missing_profiles(&dest, &bundled, &device.id)?;
		forget_loaded_profile(&device.id, GOLF_HOME).await;
		let mut updated = if applied < 4 { apply_set4_updates(&dest, &bundled, &device.id)? } else { Vec::new() };
		if applied < 5 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set5", merge_set5)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			updated.sort();
		}
		if applied < 6 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set6", merge_set6)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			updated.sort();
		}
		if applied < 7 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set7", merge_set7)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			updated.sort();
		}
		if applied < 8 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set8", merge_set8)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			for name in retire_pages(&dest, &device.id, "set8", SET8_RETIRED)? {
				forget_loaded_profile(&device.id, &name).await;
			}
			select_golf_home(&profiles_root, &device.id, &dest)?;
			updated.sort();
		}
		if applied < 9 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set9", merge_set9)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			updated.sort();
		}
		if applied < 10 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set10", merge_set10)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			updated.sort();
		}
		if applied < 11 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set11", merge_set11)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			updated.sort();
		}
		if applied < 12 {
			for name in apply_profile_updates(&dest, &bundled, &device.id, "set12", merge_set12)? {
				if !updated.contains(&name) {
					updated.push(name);
				}
			}
			for name in retire_pages(&dest, &device.id, "set12", SET12_RETIRED)? {
				forget_loaded_profile(&device.id, &name).await;
			}
			select_golf_home(&profiles_root, &device.id, &dest)?;
			updated.sort();
		}
		for name in &updated {
			forget_loaded_profile(&device.id, name).await;
		}
		write_applied_set(&device.id, PROFILE_SET)?;
		log::info!(
			"Golf Deck profile set {PROFILE_SET} for {}: added [{}], Golf Home {}, updated [{}]",
			device.id,
			report.added.join(", "),
			report.golf_home,
			updated.join(", ")
		);
		return Ok(());
	}

	let staging = profiles_root.join(format!(".{}.golfdeck-seed", device.id));
	let _ = fs::remove_dir_all(&staging);
	fs::create_dir_all(&staging)?;

	let mut copied = 0u32;
	for entry in fs::read_dir(&bundled).with_context(|| format!("reading {}", bundled.display()))?.flatten() {
		let name = entry.file_name();
		let name_str = name.to_string_lossy();
		if !name_str.ends_with(".json") || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
			continue;
		}
		let bytes = fs::read(entry.path())?;
		let output = match serde_json::from_slice::<serde_json::Value>(&bytes) {
			Ok(mut value) => {
				if rewrite_device_ids(&mut value, &device.id) {
					serde_json::to_vec_pretty(&value)?
				} else {
					bytes
				}
			}
			Err(error) => {
				log::warn!("Bundled profile {name_str} is not JSON ({error}); copying bytes unchanged");
				bytes
			}
		};
		fs::write(staging.join(&name), output)?;
		copied += 1;
	}

	if copied == 0 {
		let _ = fs::remove_dir_all(&staging);
		anyhow::bail!("bundled Golf Deck profiles directory was empty");
	}

	// Re-check so a profile saved while we were copying is not replaced.
	if directory_has_profiles(&dest) {
		let _ = fs::remove_dir_all(&staging);
		let report = sync_missing_profiles(&dest, &bundled, &device.id)?;
		forget_loaded_profile(&device.id, GOLF_HOME).await;
		write_applied_set(&device.id, PROFILE_SET)?;
		log::info!(
			"Golf Deck profiles appeared for {} during seed; added [{}], Golf Home {}",
			device.id,
			report.added.join(", "),
			report.golf_home
		);
		return Ok(());
	}
	if dest.exists() {
		fs::remove_dir_all(&dest)?;
	}
	fs::rename(&staging, &dest)?;
	select_golf_home(&profiles_root, &device.id, &dest)?;
	forget_loaded_profile(&device.id, GOLF_HOME).await;
	write_applied_set(&device.id, PROFILE_SET)?;
	log::info!("Seeded {copied} Golf Deck profiles for {} and selected {GOLF_HOME}", device.id);
	Ok(())
}

struct SyncReport {
	added: Vec<String>,
	golf_home: &'static str,
}

fn sync_missing_profiles(dest: &Path, bundled: &Path, device_id: &str) -> Result<SyncReport, anyhow::Error> {
	fs::create_dir_all(dest)?;
	let mut added = Vec::new();
	let mut golf_home = "unchanged";
	for entry in fs::read_dir(bundled).with_context(|| format!("reading {}", bundled.display()))?.flatten() {
		let name = entry.file_name();
		let name_str = name.to_string_lossy();
		if !name_str.ends_with(".json") || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
			continue;
		}
		let prepared = prepare_profile_bytes(&fs::read(entry.path())?, device_id, &name_str);
		let target = dest.join(&name);
		if name_str == GOLF_HOME_FILE {
			golf_home = reconcile_golf_home(&target, &prepared, device_id, &mut added, &name_str)?;
			continue;
		}
		if target.exists() {
			continue;
		}
		fs::write(&target, prepared)?;
		added.push(name_str.into_owned());
	}
	added.sort();
	Ok(SyncReport { added, golf_home })
}

fn reconcile_golf_home(target: &Path, bundled_bytes: &[u8], device_id: &str, added: &mut Vec<String>, name: &str) -> Result<&'static str, anyhow::Error> {
	if !target.exists() {
		fs::write(target, bundled_bytes)?;
		added.push(name.to_owned());
		return Ok("added");
	}

	let existing = fs::read(target)?;
	let Ok(on_disk) = serde_json::from_slice::<serde_json::Value>(&existing) else {
		log::warn!("Golf Home for {device_id} is not JSON; leaving it in place");
		return Ok("kept");
	};
	let Ok(bundled) = serde_json::from_slice::<serde_json::Value>(bundled_bytes) else {
		log::warn!("Bundled Golf Home is not JSON; leaving the on-disk copy in place");
		return Ok("kept");
	};
	let v1 = serde_json::from_str::<serde_json::Value>(GOLF_HOME_V1).context("embedded 2.14.3 Golf Home is not JSON")?;

	if golf_home_matches(&on_disk, &bundled) {
		return Ok("unchanged");
	}
	if golf_home_matches(&on_disk, &v1) {
		fs::write(target, bundled_bytes)?;
		log::info!("Replaced Golf Home for {device_id} with the bundled layout; it still matched Sim Deck 2.14.3");
		return Ok("replaced");
	}

	let mut merged = on_disk;
	let positions = merge_new_sim_keys(&mut merged, &bundled);
	if positions.is_empty() {
		log::info!("Kept user-edited Golf Home for {device_id}; no empty slots for the new sim keys");
		return Ok("kept");
	}
	rewrite_device_ids(&mut merged, device_id);
	fs::write(target, serde_json::to_vec_pretty(&merged)?)?;
	log::info!("Kept user-edited Golf Home for {device_id} and merged new sim keys at positions {positions:?}");
	Ok("merged")
}

fn slot_uuid(slot: &serde_json::Value) -> &str {
	slot.get("action").and_then(|action| action.get("uuid")).and_then(|uuid| uuid.as_str()).unwrap_or("")
}

fn is_strip_slot(slot: &serde_json::Value) -> bool {
	slot_uuid(slot).starts_with(STRIP_UUID_PREFIX)
}

/// Set 4: update existing pages in place, slot by slot, keeping user edits.
/// - Strip positions 5/11/17 take the bundled strip tile when the user slot is
///   empty or already a Golf Deck strip tile (this also drops a baked
///   image_override that hid the plugin's live image).
/// - SET4_KEYS slots take the bundled key when empty or still the 2.14.5 binding.
/// A copy of each changed file is kept under golfdeck-backups/<device>/set4/.
/// Returns the profile names that changed.
fn apply_set4_updates(dest: &Path, bundled: &Path, device_id: &str) -> Result<Vec<String>, anyhow::Error> {
	apply_profile_updates(dest, bundled, device_id, "set4", merge_set4)
}

/// Runs `merge` on every installed page that has a bundled counterpart; a page
/// that changes is backed up to golfdeck-backups/<device>/<label>/ first.
fn apply_profile_updates(
	dest: &Path,
	bundled: &Path,
	device_id: &str,
	label: &str,
	merge: fn(&mut serde_json::Value, &serde_json::Value, &str) -> Vec<usize>,
) -> Result<Vec<String>, anyhow::Error> {
	let mut changed = Vec::new();
	for entry in fs::read_dir(bundled).with_context(|| format!("reading {}", bundled.display()))?.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let Some(profile) = name.strip_suffix(".json") else { continue };
		let target = dest.join(&name);
		if !target.exists() {
			continue;
		}
		let Ok(bundled_value) = serde_json::from_slice::<serde_json::Value>(&prepare_profile_bytes(&fs::read(entry.path())?, device_id, &name)) else {
			continue;
		};
		let original = fs::read(&target)?;
		let Ok(mut user) = serde_json::from_slice::<serde_json::Value>(&original) else {
			log::warn!("{name} for {device_id} is not JSON; leaving it in place");
			continue;
		};
		let positions = merge(&mut user, &bundled_value, profile);
		if positions.is_empty() {
			continue;
		}
		let backup_dir = config_dir().join("golfdeck-backups").join(device_id).join(label);
		fs::create_dir_all(&backup_dir)?;
		fs::write(backup_dir.join(&name), &original)?;
		rewrite_device_ids(&mut user, device_id);
		fs::write(&target, serde_json::to_vec_pretty(&user)?)?;
		log::info!("Updated {profile} for {device_id} at positions {positions:?}");
		changed.push(profile.to_owned());
	}
	changed.sort();
	Ok(changed)
}

fn merge_set4(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	if !user.get("keys").is_some_and(|keys| keys.is_array()) {
		user["keys"] = serde_json::json!([]);
	}
	let user_keys = user.get_mut("keys").and_then(|keys| keys.as_array_mut()).unwrap();
	while user_keys.len() < bundled_keys.len() {
		user_keys.push(serde_json::Value::Null);
	}
	let key_slots = SET4_KEYS.iter().find(|(name, _)| *name == profile).map(|(_, slots)| *slots).unwrap_or(&[]);
	let mut positions = Vec::new();
	for (index, bundled_slot) in bundled_keys.iter().enumerate() {
		if is_empty_slot(bundled_slot) {
			continue;
		}
		let current = &user_keys[index];
		let replace = if STRIP_POSITIONS.contains(&index) {
			is_strip_slot(bundled_slot) && (is_empty_slot(current) || is_strip_slot(current)) && current != bundled_slot
		} else if key_slots.contains(&index) {
			let old = SET4_OLD_BINDINGS
				.iter()
				.any(|(name, pos, down)| *name == profile && *pos == index && slot_signature(current).is_some_and(|sig| sig.down == *down));
			(is_empty_slot(current) || old) && current != bundled_slot
		} else {
			alt_fixed(current, bundled_slot)
		};
		if replace {
			user_keys[index] = bundled_slot.clone();
			positions.push(index);
		}
	}
	positions
}

/// Set 5: Golf Home's strip (5/11/17) becomes the Sim Tuner logo, live CPU
/// temp and live GPU temp, shown even while Sim Tuner runs. A slot is replaced
/// when it is empty or holds any Golf Deck strip tile (the 2.14.6 adaptive
/// tiles, a 2.14.7 pre-release brand tile, …); a non-strip action the user put
/// there is kept.
fn merge_set5(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	if !SET5_STRIP_PROFILES.contains(&profile) {
		return Vec::new();
	}
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	for index in STRIP_POSITIONS {
		let Some(bundled_slot) = bundled_keys.get(index) else { continue };
		if !is_strip_slot(bundled_slot) {
			continue;
		}
		while user_keys.len() <= index {
			user_keys.push(serde_json::Value::Null);
		}
		let current = &user_keys[index];
		if (is_empty_slot(current) || is_strip_slot(current)) && current != bundled_slot {
			user_keys[index] = bundled_slot.clone();
			positions.push(index);
		}
	}
	positions
}

/// Set 6: Golf Home slots 12–16 take the bundled info keys, but only where the
/// slot is empty, so anything the user placed there is kept.
fn merge_set6(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	if profile != GOLF_HOME {
		return Vec::new();
	}
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	for index in SET6_GOLF_HOME_SLOTS {
		let Some(bundled_slot) = bundled_keys.get(index) else { continue };
		if is_empty_slot(bundled_slot) {
			continue;
		}
		while user_keys.len() <= index {
			user_keys.push(serde_json::Value::Null);
		}
		if is_empty_slot(&user_keys[index]) {
			user_keys[index] = bundled_slot.clone();
			positions.push(index);
		}
	}
	positions
}

/// Set 7: the Sim Tuner pages are rebuilt around Sim Tuner's own menu, so the
/// old Sim Tuner / Sim Tuner Replay layouts are replaced whole (the caller
/// backs the old file up first). Returns the bundled key positions, or
/// nothing when the page already matches the bundle.
fn merge_set7(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	replace_page(user, bundled, profile, SET7_REPLACED)
}

/// Set 9: the Range and Neon Links pages take the 2.14.14 layout outright.
fn merge_set9(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	replace_page(user, bundled, profile, SET9_REPLACED)
}

/// Set 10: the Range page takes the 2.14.15 layout (Camera Replay on key 4).
fn merge_set10(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	replace_page(user, bundled, profile, SET10_REPLACED)
}

/// Set 11: Range and Neon Links take the 2.14.18 layout (Fullscreen on 9,
/// Face Impact on 10, Camera Replay on Neon Links).
fn merge_set11(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	replace_page(user, bundled, profile, SET11_REPLACED)
}

/// Set 12: on Golf Home, the Switch Profile key for TGC 2019 becomes the
/// bundled Square Golf key, unless Square Golf is already on the page (for
/// example merged into an empty slot by the Golf Home sync). Every other key,
/// and every other page, is left alone.
fn merge_set12(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	if profile != GOLF_HOME {
		return Vec::new();
	}
	let switches_to = |slot: &serde_json::Value, sim: &str| slot_signature(slot).is_some_and(|sig| sig.uuid == SWITCH_PROFILE_UUID && sig.profile == sim);
	let Some(new) = bundled
		.get("keys")
		.and_then(|keys| keys.as_array())
		.and_then(|keys| keys.iter().find(|slot| switches_to(slot, SET12_NEW_SIM)))
	else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	if user_keys.iter().any(|slot| switches_to(slot, SET12_NEW_SIM)) {
		return Vec::new();
	}
	let Some(index) = user_keys.iter().position(|slot| switches_to(slot, SET12_OLD_SIM)) else {
		return Vec::new();
	};
	user_keys[index] = new.clone();
	vec![index]
}

/// Replaces a listed page with the bundled one unless it already matches;
/// returns the bundled page's non-empty positions (or [0]) when it changed.
fn replace_page(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str, pages: &[&str]) -> Vec<usize> {
	if !pages.contains(&profile) || golf_home_matches(user, bundled) {
		return Vec::new();
	}
	*user = bundled.clone();
	let mut positions: Vec<usize> = bundled
		.get("keys")
		.and_then(|keys| keys.as_array())
		.map(|keys| keys.iter().enumerate().filter(|(_, slot)| !is_empty_slot(slot)).map(|(i, _)| i).collect())
		.unwrap_or_default();
	if positions.is_empty() {
		positions.push(0);
	}
	positions
}

/// Set 8 slot updates:
/// - Sim Tuner key 1: the 2.14.11 Play key (Alt+3 → Sim Tuner Play) or an
///   empty slot becomes Play → Practice Range (Alt+2 → Sim Tuner Range).
/// - Infinite Tees 12–15: an Eye Height key still exactly as the pack shipped
///   it (same binding and the old orange image) takes the new pink key.
fn merge_set8(user: &mut serde_json::Value, bundled: &serde_json::Value, profile: &str) -> Vec<usize> {
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	match profile {
		"Sim Tuner" => {
			let Some(new) = bundled_keys.get(1) else { return positions };
			while user_keys.len() <= 1 {
				user_keys.push(serde_json::Value::Null);
			}
			let old = &user_keys[1];
			let settings = old.get("settings").cloned().unwrap_or(serde_json::Value::Null);
			let was_play = slot_uuid(old) == "com.simtuner.golfdeck.strip.st.key"
				&& setting_text(&settings, "keys") == "alt+3"
				&& setting_text(&settings, "profile") == "Sim Tuner Play";
			if (was_play || is_empty_slot(old)) && slot_signature(old) != slot_signature(new) {
				user_keys[1] = new.clone();
				positions.push(1);
			}
		}
		"Infinite Tees" => {
			let old_images: Vec<String> = serde_json::from_str(IT_EYE_OLD_IMAGES).unwrap_or_default();
			for index in SET8_IT_EYE_SLOTS {
				let (Some(new), Some(old)) = (bundled_keys.get(index), user_keys.get(index)) else { continue };
				if is_it_eye_pack_key(old, new, &old_images) {
					user_keys[index] = new.clone();
					positions.push(index);
				}
			}
		}
		_ => {}
	}
	positions
}

/// True when slot is the pack's Eye Height key: same action and binding as
/// the bundled key (or the 2.14.5 lowercase-alt binding) and an image the
/// pack shipped (no image of the user's own).
fn is_it_eye_pack_key(slot: &serde_json::Value, bundled: &serde_json::Value, old_images: &[String]) -> bool {
	let (Some(cur), Some(new)) = (slot_signature(slot), slot_signature(bundled)) else {
		return false;
	};
	let same_binding = cur == new || alt_fixed(slot, bundled);
	if !same_binding {
		return false;
	}
	let Some(states) = slot.get("states").and_then(|states| states.as_array()) else {
		return false;
	};
	!states.is_empty()
		&& states.iter().all(|state| {
			["image", "image_override"].iter().all(|field| match state.get(*field).and_then(|v| v.as_str()) {
				None => true,
				Some(uri) => old_images.iter().any(|old| old == uri),
			})
		})
}

/// Removes retired pack pages, keeping a copy under golfdeck-backups/<device>/<label>/.
fn retire_pages(dest: &Path, device_id: &str, label: &str, pages: &[&str]) -> Result<Vec<String>, anyhow::Error> {
	let mut removed = Vec::new();
	for page in pages {
		let target = dest.join(format!("{page}.json"));
		if !target.is_file() {
			continue;
		}
		let backup_dir = config_dir().join("golfdeck-backups").join(device_id).join(label);
		fs::create_dir_all(&backup_dir)?;
		fs::copy(&target, backup_dir.join(format!("{page}.json")))?;
		fs::remove_file(&target)?;
		log::info!("Retired {page} for {device_id} (backup in {})", backup_dir.display());
		removed.push((*page).to_owned());
	}
	Ok(removed)
}

/// 2.14.3–2.14.5 shipped Alt combos as `k(alt,…)`, which enigo rejects (the
/// variant is `Alt`). Replace a slot that is exactly that broken binding.
fn alt_fixed(current: &serde_json::Value, bundled: &serde_json::Value) -> bool {
	let (Some(cur), Some(new)) = (slot_signature(current), slot_signature(bundled)) else {
		return false;
	};
	cur.uuid == new.uuid && cur.down.contains("k(alt,") && cur.down.replace("k(alt,", "k(Alt,") == new.down && cur.up.replace("k(alt,", "k(Alt,") == new.up
}

/// Drop a cached profile so the next load reads the file we just wrote.
async fn forget_loaded_profile(device_id: &str, profile: &str) {
	crate::store::profiles::PROFILE_STORES.write().await.remove_profile(device_id, profile);
}

#[derive(Debug, PartialEq, Eq)]
struct SlotSig {
	uuid: String,
	profile: String,
	down: String,
	up: String,
	/// st.key shortcut (strip plugin 1.5.0).
	keys: String,
	children: usize,
}

fn golf_home_matches(left: &serde_json::Value, right: &serde_json::Value) -> bool {
	slot_signatures(left, "keys") == slot_signatures(right, "keys")
		&& slot_signatures(left, "sliders") == slot_signatures(right, "sliders")
		&& slot_signatures(left, "infobars") == slot_signatures(right, "infobars")
}

fn slot_signatures(profile: &serde_json::Value, field: &str) -> Vec<Option<SlotSig>> {
	let Some(slots) = profile.get(field).and_then(|value| value.as_array()) else {
		return Vec::new();
	};
	let mut signatures: Vec<Option<SlotSig>> = slots.iter().map(slot_signature).collect();
	while signatures.last().is_some_and(|slot| slot.is_none()) {
		signatures.pop();
	}
	signatures
}

fn slot_signature(slot: &serde_json::Value) -> Option<SlotSig> {
	let uuid = slot.get("action").and_then(|action| action.get("uuid")).and_then(|uuid| uuid.as_str()).unwrap_or("").trim();
	if uuid.is_empty() {
		return None;
	}
	let settings = slot.get("settings").cloned().unwrap_or(serde_json::Value::Null);
	Some(SlotSig {
		uuid: uuid.to_owned(),
		profile: setting_text(&settings, "profile"),
		down: setting_text(&settings, "down"),
		up: setting_text(&settings, "up"),
		keys: setting_text(&settings, "keys"),
		children: slot.get("children").and_then(|children| children.as_array()).map(|children| children.len()).unwrap_or(0),
	})
}

fn setting_text(settings: &serde_json::Value, key: &str) -> String {
	match settings.get(key) {
		Some(serde_json::Value::String(text)) => text.trim().to_owned(),
		Some(serde_json::Value::Null) | None => String::new(),
		Some(other) => other.to_string(),
	}
}

fn is_empty_slot(slot: &serde_json::Value) -> bool {
	slot_signature(slot).is_none()
}

fn is_new_sim_switch(slot: &serde_json::Value) -> bool {
	let Some(sig) = slot_signature(slot) else {
		return false;
	};
	sig.uuid == SWITCH_PROFILE_UUID && !sig.profile.is_empty() && !V1_HOME_PROFILES.contains(&sig.profile.as_str())
}

/// Copy bundled Switch Profile keys for sims that were not on the 2.14.3 Golf Home into slots the user left empty.
fn merge_new_sim_keys(user: &mut serde_json::Value, bundled: &serde_json::Value) -> Vec<usize> {
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	if !user.get("keys").is_some_and(|keys| keys.is_array()) {
		user["keys"] = serde_json::json!([]);
	}
	let user_keys = user.get_mut("keys").and_then(|keys| keys.as_array_mut()).unwrap();
	while user_keys.len() < bundled_keys.len() {
		user_keys.push(serde_json::Value::Null);
	}
	let mut positions = Vec::new();
	for (index, bundled_slot) in bundled_keys.iter().enumerate() {
		if !is_empty_slot(&user_keys[index]) || !is_new_sim_switch(bundled_slot) {
			continue;
		}
		user_keys[index] = bundled_slot.clone();
		positions.push(index);
	}
	positions
}

fn prepare_profile_bytes(bytes: &[u8], device_id: &str, name: &str) -> Vec<u8> {
	match serde_json::from_slice::<serde_json::Value>(bytes) {
		Ok(mut value) => {
			if rewrite_device_ids(&mut value, device_id) {
				serde_json::to_vec_pretty(&value).unwrap_or_else(|_| bytes.to_vec())
			} else {
				bytes.to_vec()
			}
		}
		Err(error) => {
			log::warn!("Bundled profile {name} is not JSON ({error}); copying bytes unchanged");
			bytes.to_vec()
		}
	}
}

fn seed_state_path() -> std::path::PathBuf {
	config_dir().join("golfdeck-seed.json")
}

fn read_applied_set(device_id: &str) -> u32 {
	let Ok(bytes) = fs::read(seed_state_path()) else {
		return 0;
	};
	let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
		return 0;
	};
	value.get("devices").and_then(|devices| devices.get(device_id)).and_then(|version| version.as_u64()).unwrap_or(0) as u32
}

fn write_applied_set(device_id: &str, set: u32) -> Result<(), anyhow::Error> {
	let path = seed_state_path();
	let mut root = fs::read(&path)
		.ok()
		.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
		.unwrap_or_else(|| serde_json::json!({ "devices": {} }));
	if !root.get("devices").is_some_and(|devices| devices.is_object()) {
		root["devices"] = serde_json::json!({});
	}
	root["devices"][device_id] = serde_json::json!(set);
	root["profile_set"] = serde_json::json!(PROFILE_SET);
	fs::write(&path, serde_json::to_string_pretty(&root)? + "\n")?;
	Ok(())
}

fn select_golf_home(profiles_root: &Path, device_id: &str, dest: &Path) -> Result<(), anyhow::Error> {
	let selection = profiles_root.join(format!("{device_id}.json"));
	if !selection.exists() {
		let body = serde_json::to_string_pretty(&serde_json::json!({ "selected_profile": GOLF_HOME }))?;
		fs::write(&selection, body + "\n")?;
		return Ok(());
	}

	let Ok(bytes) = fs::read(&selection) else {
		return Ok(());
	};
	let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
		return Ok(());
	};
	let current = value.get("selected_profile").and_then(|v| v.as_str()).unwrap_or("");
	if dest.join(format!("{current}.json")).exists() {
		return Ok(());
	}
	value["selected_profile"] = serde_json::Value::String(GOLF_HOME.to_owned());
	fs::write(&selection, serde_json::to_string_pretty(&value)? + "\n")?;
	Ok(())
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

fn directory_has_profiles(dir: &Path) -> bool {
	let Ok(entries) = fs::read_dir(dir) else {
		return false;
	};
	for entry in entries.flatten() {
		let name = entry.file_name().to_string_lossy().to_lowercase();
		if name.ends_with(".json") || name.ends_with(".json.bak") || name.ends_with(".json.temp") {
			return true;
		}
		if entry.path().is_dir() && directory_has_profiles(&entry.path()) {
			return true;
		}
	}
	false
}

fn looks_like_device_id(value: &str) -> bool {
	let Some((ns, rest)) = value.split_once('-') else {
		return false;
	};
	ns.len() == 2 && ns.chars().all(|c| c.is_ascii_hexdigit()) && !rest.is_empty() && !value.contains("--") && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Portable profile files use `Keypad.0.0`. A context copied from a live device is
/// `device.profile.controller.position.index`. Rewrite only that device segment.
fn rewrite_context(context: &str, device_id: &str) -> Option<String> {
	let parts: Vec<&str> = context.split('.').collect();
	if parts.len() != 5 || !matches!(parts[2], "Keypad" | "Encoder" | "Infobar") {
		return None;
	}
	if parts[0] == device_id || !looks_like_device_id(parts[0]) {
		return None;
	}
	Some(format!("{device_id}.{}.{}.{}.{}", parts[1], parts[2], parts[3], parts[4]))
}

fn rewrite_device_ids(value: &mut serde_json::Value, device_id: &str) -> bool {
	let mut changed = false;
	match value {
		serde_json::Value::Object(map) => {
			if let Some(context) = map.get("context").and_then(|v| v.as_str()).map(str::to_owned)
				&& let Some(rewritten) = rewrite_context(&context, device_id)
			{
				map.insert("context".to_owned(), serde_json::Value::String(rewritten));
				changed = true;
			}
			if let Some(device) = map.get("device").and_then(|v| v.as_str()).map(str::to_owned)
				&& looks_like_device_id(&device)
				&& device != device_id
			{
				map.insert("device".to_owned(), serde_json::Value::String(device_id.to_owned()));
				changed = true;
			}
			for child in map.values_mut() {
				changed |= rewrite_device_ids(child, device_id);
			}
		}
		serde_json::Value::Array(items) => {
			for child in items {
				changed |= rewrite_device_ids(child, device_id);
			}
		}
		_ => {}
	}
	changed
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn set4_fills_strip_and_new_keys_but_keeps_user_edits() {
		let strip = |uuid: &str, img: &str| serde_json::json!({"action": {"uuid": uuid}, "settings": {}, "states": [{"image": img}]});
		let input = |down: &str| serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"}, "settings": {"down": down, "up": ""}});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[5] = strip("com.simtuner.golfdeck.strip.auto.club", "new");
		bundled_keys[11] = strip("com.simtuner.golfdeck.strip.auto.distance", "new");
		bundled_keys[14] = input("[k(uni('y'),c)]");
		let bundled = serde_json::json!({ "keys": bundled_keys });

		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[5] = strip("com.simtuner.golfdeck.strip.club", "baked-override");
		user_keys[11] = input("[k(uni('x'),c)]"); // user put a real key on the strip: keep it
		user_keys[14] = input("[k(uni('g'),c)]"); // 2.14.5 Green Grid: swapped
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set4(&mut user, &bundled, "PurePlay"), vec![5, 14]);
		assert_eq!(user["keys"][5]["action"]["uuid"], "com.simtuner.golfdeck.strip.auto.club");
		assert_eq!(user["keys"][11]["settings"]["down"], "[k(uni('x'),c)]");
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('y'),c)]");

		// A user-reassigned key 14 is kept.
		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[14] = input("[k(uni('q'),c)]");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set4(&mut user, &bundled, "PurePlay"), vec![5, 11]);
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('q'),c)]");
		// Broken lowercase alt bindings are repaired anywhere.
		let mut bundled_alt = bundled.clone();
		bundled_alt["keys"][2] = input("[k(Alt,p),k(uni('h'),c),k(Alt,r)]");
		let mut user = serde_json::json!({ "keys": [null, null, input("[k(alt,p),k(uni('h'),c),k(alt,r)]")] });
		assert_eq!(merge_set4(&mut user, &bundled_alt, "FSX Play 2"), vec![2, 5, 11]);
		assert_eq!(user["keys"][2]["settings"]["down"], "[k(Alt,p),k(uni('h'),c),k(Alt,r)]");
		// Unlisted profiles only get strip tiles.
		let mut user = serde_json::json!({ "keys": [] });
		assert_eq!(merge_set4(&mut user, &bundled, "Muni Golf"), vec![5, 11]);
	}

	#[test]
	fn set5_puts_logo_and_temps_on_golf_home_only() {
		let strip = |uuid: &str| serde_json::json!({"action": {"uuid": uuid}, "settings": {}, "states": [{"image": "x"}]});
		let input = |down: &str| serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"}, "settings": {"down": down, "up": ""}});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[5] = strip("com.simtuner.golfdeck.strip.logo");
		bundled_keys[11] = strip("com.simtuner.golfdeck.strip.cputemp");
		bundled_keys[17] = strip("com.simtuner.golfdeck.strip.gputemp");
		bundled_keys[0] = input("[k(uni('z'),c)]");
		let bundled = serde_json::json!({ "keys": bundled_keys });

		// 2.14.6 Golf Home: adaptive tiles on 5/11, user key on 17, edited key 0.
		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[0] = input("[k(uni('q'),c)]");
		user_keys[5] = strip("com.simtuner.golfdeck.strip.auto.club");
		user_keys[11] = strip("com.simtuner.golfdeck.strip.brand.mid"); // 2.14.7 pre-release
		user_keys[17] = input("[k(uni('x'),c)]");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set5(&mut user, &bundled, GOLF_HOME), vec![5, 11]);
		assert_eq!(user["keys"][5]["action"]["uuid"], "com.simtuner.golfdeck.strip.logo");
		assert_eq!(user["keys"][11]["action"]["uuid"], "com.simtuner.golfdeck.strip.cputemp");
		assert_eq!(user["keys"][17]["settings"]["down"], "[k(uni('x'),c)]");
		assert_eq!(user["keys"][0]["settings"]["down"], "[k(uni('q'),c)]");
		// Second run is a no-op; short key arrays are padded.
		assert!(merge_set5(&mut user, &bundled, GOLF_HOME).is_empty());
		let mut user = serde_json::json!({ "keys": [] });
		assert_eq!(merge_set5(&mut user, &bundled, GOLF_HOME), vec![5, 11, 17]);
		// Other pages keep their adaptive tiles.
		let mut user = serde_json::json!({ "keys": [] });
		assert!(merge_set5(&mut user, &bundled, "Muni Golf").is_empty());
	}

	#[test]
	fn set6_fills_only_empty_golf_home_info_slots() {
		let info = |uuid: &str| serde_json::json!({"action": {"uuid": uuid}, "settings": {}, "states": [{"image": "x"}]});
		let input = |down: &str| serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"}, "settings": {"down": down, "up": ""}});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		for (i, k) in ["time", "date", "weather", "device", "today"].iter().enumerate() {
			bundled_keys[12 + i] = info(&format!("com.simtuner.golfdeck.strip.info.{k}"));
		}
		bundled_keys[0] = input("[k(uni('z'),c)]");
		let bundled = serde_json::json!({ "keys": bundled_keys });

		// Alec put a key on 14; 0 is empty but outside 12–16.
		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[14] = input("[k(uni('x'),c)]");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set6(&mut user, &bundled, GOLF_HOME), vec![12, 13, 15, 16]);
		assert_eq!(user["keys"][12]["action"]["uuid"], "com.simtuner.golfdeck.strip.info.time");
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('x'),c)]");
		assert!(user["keys"][0].is_null());
		assert!(merge_set6(&mut user, &bundled, GOLF_HOME).is_empty());
		// A short key array (OpenDeck trims trailing nulls) is padded.
		let mut user = serde_json::json!({ "keys": [null, null] });
		assert_eq!(merge_set6(&mut user, &bundled, GOLF_HOME), vec![12, 13, 14, 15, 16]);
		// Other pages are untouched.
		let mut user = serde_json::json!({ "keys": [] });
		assert!(merge_set6(&mut user, &bundled, "Muni Golf").is_empty());
	}

	#[test]
	fn set7_replaces_only_the_old_sim_tuner_pages() {
		let st_key = |keys: &str, profile: &str| serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}});
		let input = |down: &str| serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"}, "settings": {"down": down, "up": ""}});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[2] = st_key("alt+5", "Sim Tuner Replay");
		bundled_keys[6] = st_key("alt+8", "");
		let bundled = serde_json::json!({ "keys": bundled_keys, "sliders": [], "infobars": [] });
		let old = serde_json::json!({ "keys": [input("[k(uni('m'),c)]"), null, input("[k(uni('n'),c)]")], "sliders": [], "infobars": [] });

		for page in ["Sim Tuner", "Sim Tuner Replay"] {
			let mut user = old.clone();
			assert_eq!(merge_set7(&mut user, &bundled, page), vec![2, 6], "{page}");
			assert_eq!(user, bundled);
			// Already new: no change, no backup.
			assert!(merge_set7(&mut user, &bundled, page).is_empty());
		}
		for page in ["Golf Home", "GSPro", "Sim Tuner Play", "Muni Golf"] {
			let mut user = old.clone();
			assert!(merge_set7(&mut user, &bundled, page).is_empty(), "{page}");
			assert_eq!(user, old);
		}
	}

	#[test]
	fn set10_replaces_only_range() {
		let st_key = |keys: &str, profile: &str| serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[3] = st_key("h", "");
		bundled_keys[4] = serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.replay"}, "settings": {}});
		bundled_keys[12] = st_key("alt+2", "Sim Tuner Range");
		let bundled = serde_json::json!({ "keys": bundled_keys, "sliders": [], "infobars": [] });
		let mut old_keys = vec![serde_json::Value::Null; 18];
		old_keys[3] = st_key("h", "");
		old_keys[12] = st_key("alt+2", "Sim Tuner Range");
		let old = serde_json::json!({ "keys": old_keys, "sliders": [], "infobars": [] });
		let mut user = old.clone();
		assert_eq!(merge_set10(&mut user, &bundled, "Sim Tuner Range"), vec![3, 4, 12]);
		assert_eq!(user, bundled);
		assert!(merge_set10(&mut user, &bundled, "Sim Tuner Range").is_empty());
		for page in ["Sim Tuner Neon Links", "Sim Tuner", "Sim Tuner Replay", "Golf Home", "Infinite Tees", "GSPro"] {
			let mut user = old.clone();
			assert!(merge_set10(&mut user, &bundled, page).is_empty(), "{page}");
			assert_eq!(user, old);
		}
	}

	#[test]
	fn set11_replaces_range_and_neon_links() {
		let st_key = |keys: &str, profile: &str| serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}});
		let impact = serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.impact"}, "settings": {}});
		let replay = serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.replay"}, "settings": {}});
		// 2.14.17 (set 10) Range: Fullscreen on 10, replay on 4.
		let mut old_keys = vec![serde_json::Value::Null; 18];
		old_keys[4] = replay.clone();
		old_keys[10] = st_key("alt+enter", "");
		let old = serde_json::json!({ "keys": old_keys, "sliders": [], "infobars": [] });
		let mut new_keys = vec![serde_json::Value::Null; 18];
		new_keys[4] = replay.clone();
		new_keys[9] = st_key("alt+enter", "");
		new_keys[10] = impact.clone();
		let bundled = serde_json::json!({ "keys": new_keys, "sliders": [], "infobars": [] });
		for page in ["Sim Tuner Range", "Sim Tuner Neon Links"] {
			let mut user = old.clone();
			assert_eq!(merge_set11(&mut user, &bundled, page), vec![4, 9, 10], "{page}");
			assert_eq!(user, bundled);
			assert_eq!(user["keys"][10]["action"]["uuid"], "com.simtuner.golfdeck.strip.impact");
			assert_eq!(user["keys"][9]["settings"]["keys"], "alt+enter");
			// Already new: no change, no backup.
			assert!(merge_set11(&mut user, &bundled, page).is_empty(), "{page}");
		}
		for page in ["Sim Tuner", "Sim Tuner Replay", "Sim Tuner Device", "Golf Home", "Infinite Tees", "GSPro"] {
			let mut user = old.clone();
			assert!(merge_set11(&mut user, &bundled, page).is_empty(), "{page}");
			assert_eq!(user, old);
		}
	}

	#[test]
	fn set12_swaps_tgc_for_square_golf_on_golf_home_only() {
		let switch = |profile: &str| serde_json::json!({"action": {"uuid": SWITCH_PROFILE_UUID}, "settings": {"profile": profile}, "states": [{"image": format!("data:{profile}")}]});
		let mut old_keys = vec![serde_json::Value::Null; 18];
		old_keys[0] = switch("GSPro");
		old_keys[6] = switch("TGC 2019");
		old_keys[9] = switch("Custom Page");
		let old = serde_json::json!({ "keys": old_keys, "sliders": [], "infobars": [] });
		let mut new_keys = vec![serde_json::Value::Null; 18];
		new_keys[0] = switch("GSPro");
		new_keys[6] = switch("Square Golf");
		let bundled = serde_json::json!({ "keys": new_keys, "sliders": [], "infobars": [] });

		let mut user = old.clone();
		assert_eq!(merge_set12(&mut user, &bundled, "Golf Home"), vec![6]);
		assert_eq!(user["keys"][6], bundled["keys"][6]);
		assert_eq!(user["keys"][9]["settings"]["profile"], "Custom Page", "user keys kept");
		// Second run: Square Golf already there, nothing to do.
		assert!(merge_set12(&mut user, &bundled, "Golf Home").is_empty());

		// The user moved TGC 2019 to key 3: Square Golf takes key 3.
		let mut moved = old.clone();
		moved["keys"][3] = moved["keys"][6].take();
		assert_eq!(merge_set12(&mut moved, &bundled, "Golf Home"), vec![3]);
		assert_eq!(moved["keys"][3]["settings"]["profile"], "Square Golf");

		// Square Golf already merged elsewhere (e.g. into an empty slot): TGC key left alone.
		let mut merged = old.clone();
		merged["keys"][12] = switch("Square Golf");
		assert!(merge_set12(&mut merged, &bundled, "Golf Home").is_empty());

		// No TGC key (user removed it): nothing to do. Other pages: untouched.
		let mut removed = old.clone();
		removed["keys"][6] = serde_json::Value::Null;
		assert!(merge_set12(&mut removed, &bundled, "Golf Home").is_empty());
		for page in ["GSPro", "Sim Tuner", "TGC 2019"] {
			let mut user = old.clone();
			assert!(merge_set12(&mut user, &bundled, page).is_empty(), "{page}");
			assert_eq!(user, old);
		}
		assert_eq!(PROFILE_SET, 12);
	}

	#[test]
	fn set12_retires_tgc_pages_with_a_backup() {
		let root = std::env::temp_dir().join(format!("simdeck-set12-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		let dest = root.join("device");
		fs::create_dir_all(&dest).unwrap();
		fs::write(dest.join("TGC 2019.json"), br#"{"page":"tgc"}"#).unwrap();
		fs::write(dest.join("TGC 2019 2.json"), br#"{"page":"tgc2"}"#).unwrap();
		fs::write(dest.join("GSPro.json"), br#"{"page":"gspro"}"#).unwrap();
		let device = format!("99-SET12-{}", std::process::id());
		let removed = retire_pages(&dest, &device, "set12", SET12_RETIRED).unwrap();
		assert_eq!(removed, vec!["TGC 2019".to_owned(), "TGC 2019 2".to_owned()]);
		assert!(!dest.join("TGC 2019.json").exists() && !dest.join("TGC 2019 2.json").exists());
		assert_eq!(fs::read(dest.join("GSPro.json")).unwrap(), br#"{"page":"gspro"}"#);
		let backup = config_dir().join("golfdeck-backups").join(&device).join("set12");
		assert_eq!(fs::read(backup.join("TGC 2019.json")).unwrap(), br#"{"page":"tgc"}"#);
		assert_eq!(fs::read(backup.join("TGC 2019 2.json")).unwrap(), br#"{"page":"tgc2"}"#);
		let _ = fs::remove_dir_all(&root);
		let _ = fs::remove_dir_all(config_dir().join("golfdeck-backups").join(&device));
	}

	#[test]
	fn set9_replaces_only_range_and_neon_links() {
		let st_key = |keys: &str, profile: &str| serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[3] = st_key("h", "");
		bundled_keys[12] = st_key("alt+2", "Sim Tuner Range");
		bundled_keys[13] = st_key("alt+3", "Sim Tuner Neon Links");
		let bundled = serde_json::json!({ "keys": bundled_keys, "sliders": [], "infobars": [] });
		let old = serde_json::json!({ "keys": [st_key("alt+3", "Sim Tuner Neon Links"), null, null, st_key("c", ""), st_key("h", "")], "sliders": [], "infobars": [] });
		for page in ["Sim Tuner Range", "Sim Tuner Neon Links"] {
			let mut user = old.clone();
			assert_eq!(merge_set9(&mut user, &bundled, page), vec![3, 12, 13], "{page}");
			assert_eq!(user, bundled);
			assert!(merge_set9(&mut user, &bundled, page).is_empty());
		}
		for page in ["Sim Tuner", "Sim Tuner Replay", "Golf Home", "Infinite Tees", "GSPro"] {
			let mut user = old.clone();
			assert!(merge_set9(&mut user, &bundled, page).is_empty(), "{page}");
			assert_eq!(user, old);
		}
	}

	#[test]
	fn set8_updates_sim_tuner_play_key_and_pack_eye_keys_only() {
		let st_key = |keys: &str, profile: &str| serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}, "states": [{"image": "x"}]});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[1] = st_key("alt+2", "Sim Tuner Range");
		let bundled = serde_json::json!({ "keys": bundled_keys });
		let mut user = serde_json::json!({ "keys": [null, st_key("alt+3", "Sim Tuner Play")] });
		assert_eq!(merge_set8(&mut user, &bundled, "Sim Tuner"), vec![1]);
		assert_eq!(user["keys"][1]["settings"]["profile"], "Sim Tuner Range");
		assert!(merge_set8(&mut user, &bundled, "Sim Tuner").is_empty());
		// A key the user put there is kept.
		let mut user = serde_json::json!({ "keys": [null, st_key("alt+4", "")] });
		assert!(merge_set8(&mut user, &bundled, "Sim Tuner").is_empty());

		let old_images: Vec<String> = serde_json::from_str(IT_EYE_OLD_IMAGES).unwrap();
		assert_eq!(old_images.len(), 4);
		let eye = |n: usize, image: &str, lower: bool| {
			let alt = if lower { "alt" } else { "Alt" };
			serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"},
				"settings": {"down": format!("[k({alt},p),k(uni('{n}'),c),k({alt},r)]"), "up": ""},
				"states": [{"image": image, "image_override": image}]})
		};
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		for i in 0..4 {
			bundled_keys[12 + i] = eye(i + 1, "data:new-pink", false);
		}
		let bundled = serde_json::json!({ "keys": bundled_keys });
		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[12] = eye(1, &old_images[0], false); // pack key → updated
		user_keys[13] = eye(2, &old_images[1], true); // 2.14.5 binding → updated
		user_keys[14] = eye(3, "data:my-own-icon", false); // custom icon → kept
		let mut rebound = eye(4, &old_images[3], false);
		rebound["settings"]["down"] = serde_json::json!("[k(uni('e'),c)]"); // rebound → kept
		user_keys[15] = rebound;
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set8(&mut user, &bundled, "Infinite Tees"), vec![12, 13]);
		assert_eq!(user["keys"][12]["states"][0]["image"], "data:new-pink");
		assert_eq!(user["keys"][14]["states"][0]["image"], "data:my-own-icon");
		assert_eq!(user["keys"][15]["settings"]["down"], "[k(uni('e'),c)]");
		assert!(merge_set8(&mut user, &bundled, "Infinite Tees").is_empty());
		let mut other = user.clone();
		assert!(merge_set8(&mut other, &bundled, "GSPro").is_empty());
	}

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

	#[test]
	fn recognizes_golf_deck_names_only() {
		let deck = |name: &str| DeviceInfo {
			id: "99-355499441494-153E".to_owned(),
			plugin: String::new(),
			name: name.to_owned(),
			rows: 3,
			columns: 6,
			encoders: 0,
			touchpoints: 0,
			infobars: 0,
			r#type: 0,
		};
		assert!(is_golf_deck(&deck("Sim Deck")));
		assert!(is_golf_deck(&deck("Ajazz AKP153")));
		assert!(is_golf_deck(&deck("Ajazz AKP153E")));
		assert!(is_golf_deck(&deck("Ajazz AKP153E (rev. 2)")));
		assert!(!is_golf_deck(&deck("Ajazz AKP153R")));
		assert!(!is_golf_deck(&deck("Ajazz AKP153R (rev. 2)")));
		let mut other = deck("Ajazz AKP153E");
		other.id = "sd-123".to_owned();
		assert!(!is_golf_deck(&other));
	}

	fn resaved_v1_golf_home() -> serde_json::Value {
		let mut home: serde_json::Value = serde_json::from_str(GOLF_HOME_V1).unwrap();
		rewrite_device_ids(&mut home, "99-355499441494-153E");
		let state = &mut home["keys"][0]["states"][0];
		state["opendeck_extra"] = serde_json::json!(true);
		state["background_colour"] = serde_json::json!("#000000");
		home["keys"][0]["settings"]["device"] = serde_json::json!("99-355499441494-153E");
		home
	}

	#[test]
	fn resaved_v1_golf_home_is_replaced() {
		let root = std::env::temp_dir().join(format!("simdeck-seed-replace-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		let bundled = root.join("bundled");
		let dest = root.join("device");
		fs::create_dir_all(&bundled).unwrap();
		fs::create_dir_all(&dest).unwrap();
		let v2 = br#"{"keys":[{"action":{"uuid":"com.amansprojects.starterpack.switchprofile"},"settings":{"profile":"Awesome Golf"}}]}"#;
		fs::write(bundled.join("Golf Home.json"), v2).unwrap();
		fs::write(bundled.join("Awesome Golf.json"), br#"{"page":"awesome"}"#).unwrap();
		fs::write(dest.join("Golf Home.json"), serde_json::to_vec_pretty(&resaved_v1_golf_home()).unwrap()).unwrap();
		fs::write(dest.join("GSPro.json"), br#"{"page":"kept"}"#).unwrap();

		let report = sync_missing_profiles(&dest, &bundled, "99-355499441494-153E").unwrap();
		assert_eq!(report.golf_home, "replaced");
		assert_eq!(fs::read(dest.join("Golf Home.json")).unwrap(), v2);
		assert_eq!(fs::read(dest.join("Awesome Golf.json")).unwrap(), br#"{"page":"awesome"}"#);
		assert_eq!(fs::read(dest.join("GSPro.json")).unwrap(), br#"{"page":"kept"}"#);
		assert!(report.added.iter().any(|name| name == "Awesome Golf.json"));
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn edited_golf_home_is_kept_and_gains_new_sim_keys() {
		let root = std::env::temp_dir().join(format!("simdeck-seed-merge-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		let bundled = root.join("bundled");
		let dest = root.join("device");
		fs::create_dir_all(&bundled).unwrap();
		fs::create_dir_all(&dest).unwrap();
		let mut edited = resaved_v1_golf_home();
		edited["keys"][0]["settings"]["profile"] = serde_json::json!("Custom Page");
		fs::write(dest.join("Golf Home.json"), serde_json::to_vec_pretty(&edited).unwrap()).unwrap();

		let v2: serde_json::Value = serde_json::from_str(include_str!("../../simtuner/profiles/Golf Home.json")).unwrap();
		fs::write(bundled.join("Golf Home.json"), serde_json::to_vec(&v2).unwrap()).unwrap();
		fs::write(bundled.join("Infinite Tees.json"), br#"{"page":"tees"}"#).unwrap();

		let report = sync_missing_profiles(&dest, &bundled, "99-355499441494-153E").unwrap();
		assert_eq!(report.golf_home, "merged");
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(dest.join("Golf Home.json")).unwrap()).unwrap();
		assert_eq!(saved["keys"][0]["settings"]["profile"], "Custom Page");
		assert_eq!(saved["keys"][4]["settings"]["profile"], "Awesome Golf");
		assert_eq!(saved["keys"][6]["settings"]["profile"], "Square Golf");
		assert_eq!(saved["keys"][10]["settings"]["profile"], "Infinite Tees");
		assert!(saved["keys"][5].is_null());
		assert!(dest.join("Infinite Tees.json").is_file());
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn upgrade_adds_missing_profiles_and_keeps_modified_golf_home() {
		let root = std::env::temp_dir().join(format!("simdeck-seed-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		let bundled = root.join("bundled");
		let dest = root.join("device");
		fs::create_dir_all(&bundled).unwrap();
		fs::create_dir_all(&dest).unwrap();
		fs::write(bundled.join("Golf Home.json"), br#"{"keys":["new-home"]}"#).unwrap();
		fs::write(bundled.join("Awesome Golf.json"), br#"{"keys":["awesome"]}"#).unwrap();
		fs::write(bundled.join("GSPro.json"), br#"{"keys":["gspro-new"]}"#).unwrap();
		fs::write(dest.join("Golf Home.json"), br#"{"keys":[{"action":{"uuid":"custom.action"},"settings":{"profile":"Nope"}}]}"#).unwrap();
		fs::write(dest.join("GSPro.json"), br#"{"keys":["user-gspro"]}"#).unwrap();

		let report = sync_missing_profiles(&dest, &bundled, "99-TEST").unwrap();
		assert_eq!(report.added, vec!["Awesome Golf.json".to_owned()]);
		assert_eq!(report.golf_home, "kept");
		assert_eq!(
			fs::read(dest.join("Golf Home.json")).unwrap(),
			br#"{"keys":[{"action":{"uuid":"custom.action"},"settings":{"profile":"Nope"}}]}"#
		);
		assert_eq!(fs::read(dest.join("GSPro.json")).unwrap(), br#"{"keys":["user-gspro"]}"#);
		assert_eq!(fs::read(dest.join("Awesome Golf.json")).unwrap(), br#"{"keys":["awesome"]}"#);
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn upgrade_leaves_golf_home_when_it_already_matches_the_bundle() {
		let root = std::env::temp_dir().join(format!("simdeck-seed-same-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		let bundled = root.join("bundled");
		let dest = root.join("device");
		fs::create_dir_all(&bundled).unwrap();
		fs::create_dir_all(&dest).unwrap();
		let home = br#"{"page":"golf-home-v2"}"#;
		fs::write(bundled.join("Golf Home.json"), home).unwrap();
		fs::write(dest.join("Golf Home.json"), home).unwrap();
		fs::write(bundled.join("Infinite Tees.json"), br#"{"page":"tees"}"#).unwrap();

		let report = sync_missing_profiles(&dest, &bundled, "99-TEST").unwrap();
		assert_eq!(report.golf_home, "unchanged");
		assert_eq!(report.added, vec!["Infinite Tees.json".to_owned()]);
		assert_eq!(fs::read(dest.join("Golf Home.json")).unwrap(), home);
		let _ = fs::remove_dir_all(&root);
	}
}
