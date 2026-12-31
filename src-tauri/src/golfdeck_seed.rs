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
