//! Settings → Reset to defaults (Sim Deck 2.14.22).
//!
//! Two scopes:
//! - Pages: every device's pages and page selections (`profiles/`) and the
//!   Golf Deck seed state (`golfdeck-seed.json`). On restart each Golf Deck is
//!   seeded from the bundled pages exactly as on a fresh install (Golf Home
//!   selected). App settings, per-app profiles and plugin settings are kept.
//! - Factory: Pages plus `settings.json`, `applications.json`, plugin global
//!   settings (`settings/`) and the bundled plugin folders in `plugins/`
//!   (copied again from the installer on restart).
//!
//! Both keep user-installed plugins, `golfdeck-backups/` (where the automatic
//! reset backup goes) and the logs (a separate directory). This module only
//! decides and deletes; the Tauri command in events/frontend/settings.rs
//! makes the backup, stops the plugins and restarts.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResetScope {
	Pages,
	Factory,
}

/// Folder under the config directory that holds the reset backups (never reset).
pub const BACKUP_DIR: &str = "golfdeck-backups";

/// Store files are written via `<name>.json.temp` and kept as `<name>.json.bak`.
fn store_files(config_dir: &Path, name: &str) -> [PathBuf; 3] {
	[
		config_dir.join(format!("{name}.json")),
		config_dir.join(format!("{name}.json.bak")),
		config_dir.join(format!("{name}.json.temp")),
	]
}

/// The paths a reset deletes, existing or not. `builtin_plugins` are the
/// folder names of the plugins bundled with the app.
pub fn reset_targets(config_dir: &Path, scope: ResetScope, builtin_plugins: &[OsString]) -> Vec<PathBuf> {
	let mut out = vec![config_dir.join("profiles"), config_dir.join("golfdeck-seed.json")];
	if scope == ResetScope::Factory {
		out.extend(store_files(config_dir, "settings"));
		out.extend(store_files(config_dir, "applications"));
		out.push(config_dir.join("settings"));
		for name in builtin_plugins {
			if Path::new(name).components().count() == 1 && !name.is_empty() {
				out.push(config_dir.join("plugins").join(name));
			}
		}
	}
	out
}

/// Deletes the reset targets. Returns what was removed and what could not be
/// (a plugin file still locked, for example); every target is attempted.
pub fn apply_reset(config_dir: &Path, scope: ResetScope, builtin_plugins: &[OsString]) -> (Vec<PathBuf>, Vec<(PathBuf, std::io::Error)>) {
	let mut removed = Vec::new();
	let mut failed = Vec::new();
	for path in reset_targets(config_dir, scope, builtin_plugins) {
		let Ok(meta) = fs::symlink_metadata(&path) else {
			continue;
		};
		let mut result = Ok(());
		for attempt in 0..5 {
			result = if meta.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
			if result.is_ok() || !path.exists() {
				result = Ok(());
				break;
			}
			if attempt < 4 {
				std::thread::sleep(std::time::Duration::from_millis(200));
			}
		}
		match result {
			Ok(()) => removed.push(path),
			Err(error) => failed.push((path, error)),
		}
	}
	(removed, failed)
}

/// Paths the reset backup zip leaves out: the backups themselves and the
/// bundled plugin folders (as Back up config does).
pub fn backup_skip_paths(config_dir: &Path, builtin_plugins: &[OsString]) -> Vec<PathBuf> {
	let mut out = vec![config_dir.join(BACKUP_DIR)];
	out.extend(builtin_plugins.iter().map(|name| config_dir.join("plugins").join(name)));
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::golfdeck_seed::{GOLF_HOME, copy_bundled_into, directory_has_profiles, install_staged, rewrite_device_ids};

	const DEVICE: &str = "99-4250D278592E";

	fn write(path: &Path, body: &str) {
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, body).unwrap();
	}

	/// A config directory after a user has changed things.
	fn used_config(root: &Path) -> PathBuf {
		let config = root.join("config");
		let _ = fs::remove_dir_all(root);
		let pages = config.join("profiles").join(DEVICE);
		write(&pages.join("Golf Home.json"), r#"{"keys":["user edit"]}"#);
		write(&pages.join("My Page.json"), r#"{"keys":["user page"]}"#);
		write(&pages.join("GSPro.json.bak"), "{}");
		write(&config.join("profiles").join(format!("{DEVICE}.json")), r#"{"selected_profile":"My Page"}"#);
		write(&config.join("golfdeck-seed.json"), r#"{"devices":{"99-4250D278592E":12},"profile_set":12}"#);
		write(&config.join("settings.json"), r#"{"brightness":10}"#);
		write(&config.join("settings.json.bak"), r#"{"brightness":11}"#);
		write(&config.join("applications.json"), r#"{"GSPro.exe":{}}"#);
		write(&config.join("settings").join("com.simtuner.golfdeck.strip.sdPlugin.json"), r#"{"x":1}"#);
		write(&config.join("plugins").join("com.simtuner.golfdeck.strip.sdPlugin").join("manifest.json"), "{}");
		write(&config.join("plugins").join("com.amansprojects.starterpack.sdPlugin").join("manifest.json"), "{}");
		write(&config.join("plugins").join("com.example.user.sdPlugin").join("manifest.json"), "{}");
		write(&config.join(BACKUP_DIR).join(DEVICE).join("set12").join("TGC 2019.json"), "{}");
		write(&config.join(BACKUP_DIR).join("reset-20261124-140000.zip"), "zip");
		config
	}

	fn builtins() -> Vec<OsString> {
		vec![
			"com.simtuner.golfdeck.strip.sdPlugin".into(),
			"com.amansprojects.starterpack.sdPlugin".into(),
			"st.lynx.plugins.opendeck-akp153.sdPlugin".into(),
		]
	}

	#[test]
	fn pages_reset_clears_only_pages_and_seed_state() {
		let root = std::env::temp_dir().join(format!("simdeck-reset-pages-{}", std::process::id()));
		let config = used_config(&root);
		let (_, failed) = apply_reset(&config, ResetScope::Pages, &builtins());
		assert!(failed.is_empty(), "{failed:?}");
		assert!(!config.join("profiles").exists());
		assert!(!config.join("golfdeck-seed.json").exists());
		for kept in [
			"settings.json",
			"settings.json.bak",
			"applications.json",
			"settings/com.simtuner.golfdeck.strip.sdPlugin.json",
			"plugins/com.simtuner.golfdeck.strip.sdPlugin/manifest.json",
			"plugins/com.example.user.sdPlugin/manifest.json",
			"golfdeck-backups/reset-20261124-140000.zip",
			"golfdeck-backups/99-4250D278592E/set12/TGC 2019.json",
		] {
			assert!(config.join(kept).is_file(), "{kept} should be kept");
		}
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn factory_reset_also_clears_settings_and_bundled_plugins() {
		let root = std::env::temp_dir().join(format!("simdeck-reset-factory-{}", std::process::id()));
		let config = used_config(&root);
		let (_, failed) = apply_reset(&config, ResetScope::Factory, &builtins());
		assert!(failed.is_empty(), "{failed:?}");
		for gone in [
			"profiles",
			"golfdeck-seed.json",
			"settings.json",
			"settings.json.bak",
			"applications.json",
			"settings",
			"plugins/com.simtuner.golfdeck.strip.sdPlugin",
			"plugins/com.amansprojects.starterpack.sdPlugin",
		] {
			assert!(!config.join(gone).exists(), "{gone} should be removed");
		}
		for kept in [
			"plugins/com.example.user.sdPlugin/manifest.json",
			"golfdeck-backups/reset-20261124-140000.zip",
			"golfdeck-backups/99-4250D278592E/set12/TGC 2019.json",
		] {
			assert!(config.join(kept).is_file(), "{kept} should be kept");
		}
		let _ = fs::remove_dir_all(&root);
	}

	#[test]
	fn reset_targets_never_leave_the_config_dir() {
		let config = Path::new("/cfg");
		let evil: Vec<OsString> = vec!["../x".into(), "".into(), "a/b".into()];
		for path in reset_targets(config, ResetScope::Factory, &evil) {
			assert!(path.starts_with(config));
			assert_ne!(path, config.join("plugins"));
		}
		let skip = backup_skip_paths(config, &builtins());
		assert!(skip.contains(&config.join(BACKUP_DIR)));
		assert!(skip.contains(&config.join("plugins").join("com.simtuner.golfdeck.strip.sdPlugin")));
	}

	/// After either reset the device folder is empty, so the next seed takes the
	/// first-run path and the pages match the bundle exactly (device ids
	/// rewritten), with Golf Home selected and the user's extra page gone.
	#[test]
	fn reset_folder_reseeds_to_match_bundled_pages() {
		// The bundled pages (resources golfdeck-profiles/); SIMDECK_PROFILES
		// overrides for the standalone test crate.
		let bundled = std::env::var_os("SIMDECK_PROFILES")
			.map(PathBuf::from)
			.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../simtuner/profiles"));
		for scope in [ResetScope::Pages, ResetScope::Factory] {
			let root = std::env::temp_dir().join(format!("simdeck-reset-seed-{scope:?}-{}", std::process::id()));
			let config = used_config(&root);
			apply_reset(&config, scope, &builtins());

			let profiles_root = config.join("profiles");
			let dest = profiles_root.join(DEVICE);
			assert!(!directory_has_profiles(&dest), "reset must leave no pages so seed() re-seeds");
			let staging = profiles_root.join(format!(".{DEVICE}.golfdeck-seed"));
			let copied = copy_bundled_into(&bundled, &staging, DEVICE).unwrap();
			install_staged(&profiles_root, &staging, &dest, DEVICE).unwrap();

			let mut names: Vec<String> = fs::read_dir(&bundled)
				.unwrap()
				.flatten()
				.map(|e| e.file_name().to_string_lossy().into_owned())
				.filter(|n| n.ends_with(".json"))
				.collect();
			names.sort();
			let mut seeded: Vec<String> = fs::read_dir(&dest).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
			seeded.sort();
			assert_eq!(seeded, names);
			assert_eq!(copied as usize, names.len());
			assert!(names.iter().any(|n| n == "Square Golf.json") && !names.iter().any(|n| n.starts_with("TGC")));
			for name in &names {
				let mut want: serde_json::Value = serde_json::from_slice(&fs::read(bundled.join(name)).unwrap()).unwrap();
				rewrite_device_ids(&mut want, DEVICE);
				let got: serde_json::Value = serde_json::from_slice(&fs::read(dest.join(name)).unwrap()).unwrap();
				assert_eq!(got, want, "{name} differs from the bundled page");
			}
			let selection: serde_json::Value = serde_json::from_slice(&fs::read(profiles_root.join(format!("{DEVICE}.json"))).unwrap()).unwrap();
			assert_eq!(selection["selected_profile"], GOLF_HOME);
			let _ = fs::remove_dir_all(&root);
		}
	}
}
