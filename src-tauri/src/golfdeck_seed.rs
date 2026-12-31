//! Fresh Golf Deck profile seeding that needs no Tauri state: copying the
//! bundled pages into a device's profile folder and selecting Golf Home.
//! Used by golfdeck::seed (first run, or after Settings → Reset to defaults
//! empties the profiles) and tested standalone.

use std::fs;
use std::path::Path;

use anyhow::Context;

pub const GOLF_HOME: &str = "Golf Home";

/// Copies every bundled page into `staging` (recreated), with device ids
/// rewritten for `device_id`. Fails if there were none.
pub fn copy_bundled_into(bundled: &Path, staging: &Path, device_id: &str) -> Result<u32, anyhow::Error> {
	let _ = fs::remove_dir_all(staging);
	fs::create_dir_all(staging)?;

	let mut copied = 0u32;
	for entry in fs::read_dir(bundled).with_context(|| format!("reading {}", bundled.display()))?.flatten() {
		let name = entry.file_name();
		let name_str = name.to_string_lossy();
		if !name_str.ends_with(".json") || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
			continue;
		}
		let bytes = fs::read(entry.path())?;
		let output = match serde_json::from_slice::<serde_json::Value>(&bytes) {
			Ok(mut value) => {
				if rewrite_device_ids(&mut value, device_id) {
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
		let _ = fs::remove_dir_all(staging);
		anyhow::bail!("bundled Golf Deck profiles directory was empty");
	}
	Ok(copied)
}

/// Moves a staged copy into place as the device's profiles and selects Golf Home.
pub fn install_staged(profiles_root: &Path, staging: &Path, dest: &Path, device_id: &str) -> Result<(), anyhow::Error> {
	if dest.exists() {
		fs::remove_dir_all(dest)?;
	}
	fs::rename(staging, dest)?;
	select_golf_home(profiles_root, device_id, dest)
}

pub fn select_golf_home(profiles_root: &Path, device_id: &str, dest: &Path) -> Result<(), anyhow::Error> {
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

static SEED_STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Profile set a device last had applied (0 when unknown).
pub fn read_applied_set_at(path: &Path, device_id: &str) -> u32 {
	let Ok(bytes) = fs::read(path) else {
		return 0;
	};
	let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
		return 0;
	};
	value.get("devices").and_then(|devices| devices.get(device_id)).and_then(|version| version.as_u64()).unwrap_or(0) as u32
}

/// Records the applied set for one device without disturbing the entries of other decks. The
/// read-modify-write is serialised and the file is replaced atomically, so two decks on one PC
/// can never drop each other's entry or leave a half-written file.
pub fn write_applied_set_at(path: &Path, device_id: &str, set: u32, profile_set: u32) -> Result<(), anyhow::Error> {
	let _guard = SEED_STATE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
	let mut root = fs::read(path)
		.ok()
		.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
		.unwrap_or_else(|| serde_json::json!({ "devices": {} }));
	if !root.get("devices").is_some_and(|devices| devices.is_object()) {
		root["devices"] = serde_json::json!({});
	}
	root["devices"][device_id] = serde_json::json!(set);
	root["profile_set"] = serde_json::json!(profile_set);
	let tmp = path.with_extension("json.tmp");
	fs::write(&tmp, serde_json::to_string_pretty(&root)? + "\n")?;
	fs::rename(&tmp, path)?;
	Ok(())
}

/// What a deck's page folder looks like, from the point of view of "does this deck have a usable Golf set".
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PageSetHealth {
	/// No page files at all.
	Missing,
	/// Only OpenDeck's blank Default page (a deck that was registered before it was supported).
	BlankDefault,
	/// Page files exist but none is a readable page (empty or corrupt files, leftover .bak/.temp).
	Unreadable,
	/// Readable pages exist but Golf Home, the hub every Golf Deck starts on, is missing or unreadable.
	NeedsGolfHome,
	/// A usable set. This includes a customised one: only emptiness and corruption are repaired, never edits.
	Healthy,
}

fn is_readable_page(path: &Path) -> bool {
	fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok()).is_some_and(|value| value.is_object())
}

pub fn page_set_health(dir: &Path) -> PageSetHealth {
	if !directory_has_profiles(dir) {
		return PageSetHealth::Missing;
	}
	if holds_only_blank_default(dir) {
		return PageSetHealth::BlankDefault;
	}
	let readable = fs::read_dir(dir)
		.map(|entries| {
			entries
				.flatten()
				.filter(|entry| entry.file_name().to_string_lossy().ends_with(".json") && entry.file_type().is_ok_and(|kind| kind.is_file()))
				.filter(|entry| is_readable_page(&entry.path()))
				.count()
		})
		.unwrap_or(0);
	if readable == 0 {
		return PageSetHealth::Unreadable;
	}
	if !is_readable_page(&dir.join(format!("{GOLF_HOME}.json"))) {
		return PageSetHealth::NeedsGolfHome;
	}
	PageSetHealth::Healthy
}

/// Puts the bundled Golf Home back when it is missing or unreadable. An unreadable file is kept in
/// `backup_dir` first. Returns true when it wrote one.
pub fn restore_golf_home(dest: &Path, bundled_bytes: &[u8], backup_dir: &Path) -> Result<bool, anyhow::Error> {
	let target = dest.join(format!("{GOLF_HOME}.json"));
	if is_readable_page(&target) {
		return Ok(false);
	}
	if target.exists() {
		fs::create_dir_all(backup_dir)?;
		fs::copy(&target, backup_dir.join(format!("{GOLF_HOME}.json")))?;
	}
	fs::create_dir_all(dest)?;
	fs::write(&target, bundled_bytes)?;
	Ok(true)
}

pub fn directory_has_profiles(dir: &Path) -> bool {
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

/// True when the folder holds nothing but OpenDeck's auto-created, all-empty "Default" page
/// (every key, slider and infobar slot empty). Anything else, even a second page, is user data.
pub fn holds_only_blank_default(dir: &Path) -> bool {
	let Ok(entries) = fs::read_dir(dir) else {
		return false;
	};
	let mut saw_default = false;
	for entry in entries.flatten() {
		if entry.file_name().to_string_lossy() != "Default.json" || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
			return false;
		}
		let Ok(bytes) = fs::read(entry.path()) else {
			return false;
		};
		let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
			return false;
		};
		let empty = |field: &str| match value.get(field) {
			None | Some(serde_json::Value::Null) => true,
			Some(serde_json::Value::Array(items)) => items.iter().all(serde_json::Value::is_null),
			_ => false,
		};
		if !(empty("keys") && empty("sliders") && empty("infobars")) {
			return false;
		}
		saw_default = true;
	}
	saw_default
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

pub fn rewrite_device_ids(value: &mut serde_json::Value, device_id: &str) -> bool {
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
mod blank_default_tests {
	use super::*;

	fn dir(name: &str) -> std::path::PathBuf {
		let root = std::env::temp_dir().join(format!("simdeck-blank-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		fs::create_dir_all(&root).unwrap();
		root
	}

	const BLANK: &str = r#"{"infobars":[],"keys":[null,null,null],"sliders":[]}"#;

	#[test]
	fn lone_blank_default_counts_as_blank() {
		let root = dir("lone");
		fs::write(root.join("Default.json"), BLANK).unwrap();
		assert!(directory_has_profiles(&root));
		assert!(holds_only_blank_default(&root));
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn default_with_a_key_or_another_page_is_user_data() {
		let root = dir("used");
		fs::write(root.join("Default.json"), r#"{"keys":[null,{"action":{"uuid":"x"}}],"sliders":[],"infobars":[]}"#).unwrap();
		assert!(!holds_only_blank_default(&root));
		fs::write(root.join("Default.json"), BLANK).unwrap();
		fs::write(root.join("Golf Home.json"), BLANK).unwrap();
		assert!(!holds_only_blank_default(&root));
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn empty_missing_or_unreadable_is_not_blank_default() {
		let root = dir("empty");
		assert!(!holds_only_blank_default(&root));
		assert!(!holds_only_blank_default(&root.join("missing")));
		fs::write(root.join("Default.json"), "not json").unwrap();
		assert!(!holds_only_blank_default(&root));
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn blank_default_is_replaced_by_golf_home_selection() {
		let root = dir("seed");
		let profiles = root.join("profiles");
		let dest = profiles.join("99-SOOMFON");
		fs::create_dir_all(&dest).unwrap();
		fs::write(dest.join("Default.json"), BLANK).unwrap();
		fs::write(profiles.join("99-SOOMFON.json"), "{\n  \"selected_profile\": \"Default\"\n}\n").unwrap();
		let bundled = root.join("bundled");
		fs::create_dir_all(&bundled).unwrap();
		fs::write(bundled.join("Golf Home.json"), BLANK).unwrap();
		fs::write(bundled.join("GSPro.json"), BLANK).unwrap();
		assert!(holds_only_blank_default(&dest));
		let staging = profiles.join(".99-SOOMFON.golfdeck-seed");
		assert_eq!(copy_bundled_into(&bundled, &staging, "99-SOOMFON").unwrap(), 2);
		install_staged(&profiles, &staging, &dest, "99-SOOMFON").unwrap();
		assert!(!dest.join("Default.json").exists());
		assert!(dest.join("Golf Home.json").exists() && dest.join("GSPro.json").exists());
		let selected: serde_json::Value = serde_json::from_slice(&fs::read(profiles.join("99-SOOMFON.json")).unwrap()).unwrap();
		assert_eq!(selected["selected_profile"], GOLF_HOME);
		let _ = fs::remove_dir_all(&root);
	}
}

/// Regression tests for decks sharing one PC (2.15.4): an Ajazz-built Sim Deck and a Soomfon, in either
/// order or at the same time, each keep their own pages, selection and applied-set entry.
#[cfg(test)]
mod two_decks_tests {
	use super::*;

	fn root(name: &str) -> std::path::PathBuf {
		let root = std::env::temp_dir().join(format!("simdeck-two-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		fs::create_dir_all(&root).unwrap();
		root
	}

	const BLANK: &str = r#"{"infobars":[],"keys":[null,null,null],"sliders":[]}"#;

	#[test]
	fn concurrent_decks_never_drop_each_others_applied_set() {
		let dir = root("state");
		let path = dir.join("golfdeck-seed.json");
		let devices = ["99-4250D278592E", "99-470B03783E09", "99-355499441494-153E", "99-355499441494-153"];
		let handles: Vec<_> = devices
			.iter()
			.map(|id| {
				let path = path.clone();
				let id = id.to_string();
				std::thread::spawn(move || {
					for round in 0..60 {
						write_applied_set_at(&path, &id, if round < 59 { 11 } else { 12 }, 12).unwrap();
					}
				})
			})
			.collect();
		for handle in handles {
			handle.join().unwrap();
		}
		for id in devices {
			assert_eq!(read_applied_set_at(&path, id), 12, "{id} lost its applied set");
		}
		assert!(!path.with_extension("json.tmp").exists());
		assert_eq!(read_applied_set_at(&path, "99-UNKNOWN"), 0);
		let _ = fs::remove_dir_all(&dir);
	}

	#[test]
	fn a_corrupt_state_file_is_rebuilt_and_other_entries_survive_later_writes() {
		let dir = root("corrupt");
		let path = dir.join("golfdeck-seed.json");
		fs::write(&path, "{ not json").unwrap();
		assert_eq!(read_applied_set_at(&path, "99-A"), 0);
		write_applied_set_at(&path, "99-A", 12, 12).unwrap();
		write_applied_set_at(&path, "99-B", 12, 12).unwrap();
		assert_eq!(read_applied_set_at(&path, "99-A"), 12);
		assert_eq!(read_applied_set_at(&path, "99-B"), 12);
		let _ = fs::remove_dir_all(&dir);
	}

	#[test]
	fn seeding_a_blank_soomfon_never_touches_an_already_set_up_ajazz_deck() {
		// The Ajazz deck: a full page set, Golf Home or another page selected.
		let profiles = root("profiles");
		let ajazz = profiles.join("99-4250D278592E");
		fs::create_dir_all(&ajazz).unwrap();
		for page in ["Golf Home", "GSPro", "Sim Tuner Range"] {
			fs::write(ajazz.join(format!("{page}.json")), format!(r#"{{"page":"{page}"}}"#)).unwrap();
		}
		fs::write(profiles.join("99-4250D278592E.json"), "{\n  \"selected_profile\": \"Sim Tuner Range\"\n}\n").unwrap();
		// The Soomfon: only OpenDeck's blank Default page.
		let soomfon = profiles.join("99-470B03783E09");
		fs::create_dir_all(&soomfon).unwrap();
		fs::write(soomfon.join("Default.json"), BLANK).unwrap();

		assert!(directory_has_profiles(&ajazz) && !holds_only_blank_default(&ajazz), "the Ajazz deck must never be treated as fresh");
		assert!(holds_only_blank_default(&soomfon));

		let bundled = root("bundled");
		fs::write(bundled.join("Golf Home.json"), BLANK).unwrap();
		let staging = profiles.join(".99-470B03783E09.golfdeck-seed");
		copy_bundled_into(&bundled, &staging, "99-470B03783E09").unwrap();
		install_staged(&profiles, &staging, &soomfon, "99-470B03783E09").unwrap();

		assert_eq!(fs::read_to_string(ajazz.join("Sim Tuner Range.json")).unwrap(), r#"{"page":"Sim Tuner Range"}"#);
		assert_eq!(fs::read_dir(&ajazz).unwrap().count(), 3);
		assert!(fs::read_to_string(profiles.join("99-4250D278592E.json")).unwrap().contains("Sim Tuner Range"));
		assert!(fs::read_to_string(profiles.join("99-470B03783E09.json")).unwrap().contains("Golf Home"));
		let _ = fs::remove_dir_all(&profiles);
		let _ = fs::remove_dir_all(&bundled);
	}
}

#[cfg(test)]
mod page_set_health_tests {
	use super::*;

	fn dir(name: &str) -> std::path::PathBuf {
		let root = std::env::temp_dir().join(format!("simdeck-health-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		fs::create_dir_all(&root).unwrap();
		root
	}

	const BLANK: &str = r#"{"infobars":[],"keys":[null,null,null],"sliders":[]}"#;

	#[test]
	fn missing_blank_unreadable_and_no_home_are_told_apart() {
		let root = dir("states");
		assert_eq!(page_set_health(&root.join("none")), PageSetHealth::Missing);
		assert_eq!(page_set_health(&root), PageSetHealth::Missing);
		fs::write(root.join("Default.json"), BLANK).unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::BlankDefault);
		fs::write(root.join("Default.json"), "").unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::Unreadable);
		fs::write(root.join("GSPro.json"), "{ truncated").unwrap();
		fs::write(root.join("Golf Home.json.temp"), BLANK).unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::Unreadable);
		fs::write(root.join("GSPro.json"), BLANK).unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::NeedsGolfHome);
		fs::write(root.join("Golf Home.json"), "garbage").unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::NeedsGolfHome);
		fs::write(root.join("Golf Home.json"), BLANK).unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::Healthy);
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn a_customised_set_is_healthy_and_never_repaired() {
		let root = dir("custom");
		// The user moved keys around, deleted most pages and kept a Default with content.
		fs::write(root.join("Golf Home.json"), r#"{"keys":[{"action":{"uuid":"x"}}],"sliders":[],"infobars":[]}"#).unwrap();
		fs::write(root.join("Default.json"), r#"{"keys":[{"action":{"uuid":"y"}}],"sliders":[],"infobars":[]}"#).unwrap();
		assert_eq!(page_set_health(&root), PageSetHealth::Healthy);
		let backup = root.join("backup");
		assert!(!restore_golf_home(&root, BLANK.as_bytes(), &backup).unwrap());
		assert!(fs::read_to_string(root.join("Golf Home.json")).unwrap().contains("\"x\""));
		assert!(!backup.exists());
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn a_broken_golf_home_is_backed_up_and_replaced_without_touching_other_pages() {
		let root = dir("repair");
		fs::write(root.join("GSPro.json"), r#"{"page":"mine"}"#).unwrap();
		fs::write(root.join("Golf Home.json"), "").unwrap();
		let backup = root.join("backup");
		assert!(restore_golf_home(&root, BLANK.as_bytes(), &backup).unwrap());
		assert_eq!(fs::read_to_string(root.join("Golf Home.json")).unwrap(), BLANK);
		assert_eq!(fs::read_to_string(backup.join("Golf Home.json")).unwrap(), "");
		assert_eq!(fs::read_to_string(root.join("GSPro.json")).unwrap(), r#"{"page":"mine"}"#);
		assert_eq!(page_set_health(&root), PageSetHealth::Healthy);
		// A missing one is simply added, with nothing to back up.
		fs::remove_file(root.join("Golf Home.json")).unwrap();
		let backup2 = root.join("backup2");
		assert!(restore_golf_home(&root, BLANK.as_bytes(), &backup2).unwrap());
		assert!(!backup2.exists());
		let _ = fs::remove_dir_all(&root);
	}
}
