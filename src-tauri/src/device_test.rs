//! Sim Deck Device Test (2.15.3): a pre-ship check for 15-key decks.
//!
//! The test UI is `src/components/DeviceTest.svelte`. This module is its backend:
//!
//! - lists connected decks (USB VID/PID, serial, USB revision) and the ones Sim Deck registered,
//! - takes over a deck for the screen / key / brightness checks (profile images are dropped and key
//!   presses are captured instead of being sent to actions while a session is suspended),
//! - gives the "Runs Sim Deck" check the real Golf Home page, live (key presses are observed but
//!   still delivered, so the real action runs) and reports what the strip plugin did,
//! - appends one CSV line per tested unit to `device-test-log.csv` in the app data folder,
//! - puts the deck back on its normal page when the test ends.
//!
//! Only decks of the device plugin namespace "99" (the Sim Deck 3x6 decks) are handled.

use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, command};

pub const STRIP_PLUGIN: &str = "com.simtuner.golfdeck.strip.sdPlugin";
pub const DEVICE_PLUGIN: &str = "st.lynx.plugins.opendeck-akp153.sdPlugin";
const SWITCH_PROFILE_UUID: &str = "com.amansprojects.starterpack.switchprofile";
const GOLF_HOME: &str = "Golf Home";
pub const CSV_NAME: &str = "device-test-log.csv";
/// A suspended session that stops sending heartbeats this long is dropped so a crashed test UI can never leave a deck blank.
const SESSION_TTL: Duration = Duration::from_secs(45);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
	/// Profile images are dropped and presses are captured (screen / key / brightness checks).
	Capture,
	/// The real profile runs; presses are reported to the test and still delivered.
	Observe,
}

struct Session {
	mode: Mode,
	last_seen: Instant,
	presses: Vec<u8>,
	strip_images: u32,
	strip_tiles: HashSet<String>,
	switched_to: Option<String>,
}

static SESSIONS: LazyLock<DashMap<String, Session>> = LazyLock::new(DashMap::new);

#[derive(Clone, Serialize)]
struct KeyEvent {
	device: String,
	position: u8,
	down: bool,
}

/// True when profile images / clears for `device` must be dropped because the test owns the screen.
pub fn screen_is_owned(device: &str) -> bool {
	let Some(session) = SESSIONS.get(device) else { return false };
	if session.last_seen.elapsed() > SESSION_TTL {
		drop(session);
		SESSIONS.remove(device);
		let device = device.to_owned();
		tokio::spawn(async move {
			let _ = restore_screen(&device).await;
		});
		return false;
	}
	session.mode == Mode::Capture
}

/// Called for every physical key event. Returns true when the test consumed it (the action must not run).
pub fn on_key(device: &str, position: u8, down: bool) -> bool {
	let Some(mut session) = SESSIONS.get_mut(device) else { return false };
	if down {
		session.presses.push(position);
	}
	let capture = session.mode == Mode::Capture;
	drop(session);
	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = app.emit(
			"device_test_key",
			KeyEvent {
				device: device.to_owned(),
				position,
				down,
			},
		);
	}
	capture
}

/// Called when a plugin draws an image on a key. Counts what the strip plugin paints during the "Runs Sim Deck" check.
pub fn note_plugin_image(device: &str, plugin: &str, context: &str) {
	if plugin != STRIP_PLUGIN {
		return;
	}
	if let Some(mut session) = SESSIONS.get_mut(device) {
		session.strip_images += 1;
		session.strip_tiles.insert(context.to_owned());
	}
}

/// Called when the app is told to switch pages while a test runs.
pub fn note_switch(device: &str, profile: &str) {
	if let Some(mut session) = SESSIONS.get_mut(device) {
		session.switched_to = Some(profile.to_owned());
	}
}

// ---------------------------------------------------------------------------------------------
// Device list
// ---------------------------------------------------------------------------------------------

pub struct Known {
	pub vid: u16,
	pub pid: u16,
	/// Name shown in the Device Test.
	pub model: &'static str,
	/// Name the device plugin registers the deck under (its `human_name`).
	pub plugin_name: &'static str,
	/// Protocol 3 decks are identified by their USB serial; older ones share a fixed serial plus this suffix.
	pub v1_suffix: Option<&'static str>,
}

/// Every USB deck the bundled device plugin (opendeck-akp153 0.11.3) can drive.
pub const KNOWN: &[Known] = &[
	Known { vid: 0x0300, pid: 0x3010, model: "AKP153E rev. 2 (Sim Deck)", plugin_name: "Sim Deck", v1_suffix: None },
	Known { vid: 0x0300, pid: 0x1010, model: "AKP153E (Sim Deck)", plugin_name: "Sim Deck", v1_suffix: Some("153E") },
	Known { vid: 0x5548, pid: 0x6674, model: "AKP153 original (Sim Deck)", plugin_name: "Sim Deck", v1_suffix: Some("153") },
	Known { vid: 0x1500, pid: 0x3003, model: "Soomfon Stream Controller XF-CN001", plugin_name: "Soomfon Stream Controller", v1_suffix: None },
	Known { vid: 0x1500, pid: 0x3005, model: "Streonor Stream Controller Standard S15", plugin_name: "Streonor Stream Controller Standard S15", v1_suffix: None },
	Known { vid: 0x0300, pid: 0x1020, model: "AKP153R", plugin_name: "Ajazz AKP153R", v1_suffix: Some("153R") },
	Known { vid: 0x0300, pid: 0x3011, model: "AKP153R rev. 2", plugin_name: "Ajazz AKP153R (rev. 2)", v1_suffix: None },
	Known { vid: 0x5548, pid: 0x6670, model: "Mirabox HSV293S", plugin_name: "Mirabox HSV293S", v1_suffix: Some("293S") },
	Known { vid: 0x6603, pid: 0x1014, model: "Mirabox HSV293SV3", plugin_name: "Mirabox HSV293SV3", v1_suffix: None },
	Known { vid: 0x6603, pid: 0x1005, model: "Mirabox HSV293SV3 (1005)", plugin_name: "Mirabox HSV293SV3", v1_suffix: None },
	Known { vid: 0x0b00, pid: 0x1000, model: "Mars Gaming MSD-ONE", plugin_name: "Mars Gaming MSD-ONE", v1_suffix: Some("MSDONE") },
	Known { vid: 0x0b00, pid: 0x1005, model: "Mars Gaming MSD-ONE (1005)", plugin_name: "Mars Gaming MSD-ONE", v1_suffix: None },
	Known { vid: 0x0c00, pid: 0x1000, model: "Mad Dog GK150K", plugin_name: "Mad Dog GK150K", v1_suffix: Some("GK150K") },
	Known { vid: 0x0a00, pid: 0x1001, model: "Risemode Vision 01", plugin_name: "Risemode Vision 01", v1_suffix: Some("RMV01") },
	Known { vid: 0x0500, pid: 0x1001, model: "TMICE Stream Controller", plugin_name: "TMICE Stream Controller", v1_suffix: Some("TMICESC") },
	Known { vid: 0x0600, pid: 0x1000, model: "Womier D15", plugin_name: "Womier D15", v1_suffix: Some("D15") },
	Known { vid: 0x0400, pid: 0x1000, model: "Monstargear MonstarDeck TS115", plugin_name: "Monstargear MonstarDeck TS115", v1_suffix: Some("TS115") },
];

pub fn device_id_for(known: &Known, serial: &str) -> String {
	match known.v1_suffix {
		Some(suffix) => format!("99-355499441494-{suffix}"),
		None => format!("99-{serial}"),
	}
}

#[derive(Clone, Serialize, Default)]
pub struct TestDevice {
	pub id: String,
	pub model: String,
	pub vid_pid: String,
	pub serial: String,
	pub usb_revision: String,
	pub usb_strings: String,
	pub registered: bool,
	pub rows: u8,
	pub columns: u8,
	pub selected_profile: String,
}

#[derive(Clone)]
struct UsbDeck {
	known: &'static Known,
	serial: String,
	release: u16,
	strings: String,
}

fn enumerate_usb() -> Vec<UsbDeck> {
	let Ok(api) = hidapi::HidApi::new() else { return Vec::new() };
	let mut found: Vec<UsbDeck> = Vec::new();
	// Prefer the vendor interface (usage page 0xFF00, usage 1) the device plugin opens; fall back to any interface.
	let mut entries: Vec<_> = api.device_list().collect();
	entries.sort_by_key(|info| !(info.usage_page() == 0xFF00 && info.usage() == 1));
	for info in entries {
		let Some(known) = KNOWN.iter().find(|k| k.vid == info.vendor_id() && k.pid == info.product_id()) else { continue };
		let serial = info.serial_number().unwrap_or_default().to_owned();
		if found.iter().any(|deck| deck.known.vid == known.vid && deck.known.pid == known.pid && deck.serial == serial) {
			continue;
		}
		found.push(UsbDeck {
			known,
			serial,
			release: info.release_number(),
			strings: format!("{} / {}", info.manufacturer_string().unwrap_or("?"), info.product_string().unwrap_or("?")),
		});
	}
	found
}

async fn selected_profile_of(device: &str) -> String {
	crate::store::profiles::DEVICE_STORES.write().await.get_selected_profile(device).unwrap_or_default()
}

pub async fn list_devices() -> Vec<TestDevice> {
	let usb = tokio::task::spawn_blocking(enumerate_usb).await.unwrap_or_default();
	let mut out: Vec<TestDevice> = Vec::new();
	for deck in usb {
		let id = device_id_for(deck.known, &deck.serial);
		let registered = crate::shared::DEVICES.get(&id).map(|info| (info.rows, info.columns));
		out.push(TestDevice {
			selected_profile: if registered.is_some() { selected_profile_of(&id).await } else { String::new() },
			id,
			model: crate::shared::display_device_name(&device_id_for(deck.known, &deck.serial), deck.known.model),
			vid_pid: format!("{:04X}:{:04X}", deck.known.vid, deck.known.pid),
			serial: deck.serial,
			usb_revision: format!("{:04X}", deck.release),
			usb_strings: deck.strings,
			registered: registered.is_some(),
			rows: registered.map(|r| r.0).unwrap_or(3),
			columns: registered.map(|r| r.1).unwrap_or(6),
		});
	}
	// Registered decks the USB scan did not match (for example an unlisted model): still testable.
	let registered: Vec<_> = crate::shared::DEVICES.iter().filter(|d| d.id.starts_with("99-")).map(|d| d.clone()).collect();
	for info in registered {
		if out.iter().any(|d| d.id == info.id) {
			continue;
		}
		out.push(TestDevice {
			selected_profile: selected_profile_of(&info.id).await,
			model: crate::shared::display_device_name(&info.id, &info.name),
			vid_pid: "unknown".to_owned(),
			serial: info.id.trim_start_matches("99-").to_owned(),
			usb_revision: "unknown".to_owned(),
			usb_strings: String::new(),
			registered: true,
			rows: info.rows,
			columns: info.columns,
			id: info.id,
		});
	}
	out.sort_by(|a, b| a.id.cmp(&b.id));
	out
}

#[command]
pub async fn device_test_list() -> Vec<TestDevice> {
	list_devices().await
}

// ---------------------------------------------------------------------------------------------
// Session control
// ---------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct StartInfo {
	original_profile: String,
	brightness: u8,
}

fn ensure_registered(device: &str) -> Result<(), String> {
	if crate::shared::DEVICES.contains_key(device) {
		Ok(())
	} else {
		Err(format!("{device} is not registered with Sim Deck"))
	}
}

fn touch(device: &str) {
	if let Some(mut session) = SESSIONS.get_mut(device) {
		session.last_seen = Instant::now();
	}
}

/// Takes over the deck's screen and keys for the screen / key / brightness checks.
#[command]
pub async fn device_test_start(device: String) -> Result<StartInfo, String> {
	ensure_registered(&device)?;
	let original_profile = selected_profile_of(&device).await;
	let brightness = crate::store::get_settings().value.brightness;
	SESSIONS.insert(
		device.clone(),
		Session {
			mode: Mode::Capture,
			last_seen: Instant::now(),
			presses: Vec::new(),
			strip_images: 0,
			strip_tiles: HashSet::new(),
			switched_to: None,
		},
	);
	crate::events::outbound::keypad::release_device(&device).await;
	let _ = crate::device_sleep::wake_device(&device).await;
	crate::events::outbound::devices::set_device_brightness(&device, 100).await.map_err(|e| e.to_string())?;
	crate::events::outbound::devices::clear_screen_unchecked(device).await.map_err(|e| e.to_string())?;
	Ok(StartInfo { original_profile, brightness })
}

#[command]
pub async fn device_test_ping(device: String) {
	touch(&device);
}

#[derive(Deserialize)]
pub struct TestImage {
	position: u8,
	image: Option<String>,
}

/// Draws images on keys (JPEG data URLs; `null` clears the key). Only works while the test owns the screen.
#[command]
pub async fn device_test_images(device: String, images: Vec<TestImage>) -> Result<(), String> {
	touch(&device);
	if !SESSIONS.get(&device).is_some_and(|s| s.mode == Mode::Capture) {
		return Err("the test does not own the screen".to_owned());
	}
	for item in images {
		let context = crate::shared::Context {
			device: device.clone(),
			profile: String::new(),
			controller: "Keypad".to_owned(),
			position: item.position,
		};
		crate::events::outbound::devices::update_image_unchecked(context, item.image).await.map_err(|e| e.to_string())?;
	}
	Ok(())
}

#[command]
pub async fn device_test_clear(device: String) -> Result<(), String> {
	touch(&device);
	crate::events::outbound::devices::clear_screen_unchecked(device).await.map_err(|e| e.to_string())
}

#[command]
pub async fn device_test_brightness(device: String, value: u8) -> Result<(), String> {
	touch(&device);
	crate::events::outbound::devices::set_device_brightness(&device, value.min(100)).await.map_err(|e| e.to_string())
}

#[command]
pub async fn device_test_take_presses(device: String) -> Vec<u8> {
	SESSIONS.get_mut(&device).map(|mut s| std::mem::take(&mut s.presses)).unwrap_or_default()
}

/// Repaints the deck's real page: clear, then tell every key's plugin and the renderer to draw again.
async fn restore_screen(device: &str) -> Result<(), anyhow::Error> {
	let brightness = crate::store::get_settings().value.brightness;
	let _ = crate::events::outbound::devices::set_device_brightness(device, brightness).await;
	crate::events::outbound::devices::clear_screen_unchecked(device.to_owned()).await?;
	let Some(app) = crate::APP_HANDLE.get() else { return Ok(()) };
	let Some(info) = crate::shared::DEVICES.get(device).map(|d| d.clone()) else { return Ok(()) };
	let mut locks = crate::store::profiles::acquire_locks_mut().await;
	let selected = locks.device_stores.get_selected_profile(device)?;
	// Loads the page if it is not in memory yet, then reads it.
	locks.profile_stores.get_profile_store_mut(&info, &selected).await?;
	let profile = locks.profile_stores.get_profile_store(&info, &selected)?.value.clone();
	let instances: Vec<crate::shared::ActionInstance> = profile.keys.iter().flatten().chain(profile.sliders.iter().flatten()).chain(profile.infobars.iter().flatten()).cloned().collect();
	for instance in instances {
		let targets: Vec<crate::shared::ActionInstance> = match instance.children.clone() {
			Some(children) if matches!(instance.action.uuid.as_str(), "opendeck.multiaction" | "opendeck.toggleaction") => children,
			_ => vec![instance.clone()],
		};
		for target in &targets {
			let _ = crate::events::outbound::will_appear::will_appear(target).await;
		}
		let _ = crate::events::frontend::instances::update_state(app, instance.context.clone(), &mut locks).await;
	}
	Ok(())
}

/// Ends the "screen owned by the test" phase: the real page is drawn again and key presses are observed (and delivered).
#[command]
pub async fn device_test_go_live(device: String) -> Result<(), String> {
	ensure_registered(&device)?;
	if let Some(mut session) = SESSIONS.get_mut(&device) {
		session.mode = Mode::Observe;
		session.last_seen = Instant::now();
		session.presses.clear();
		session.strip_images = 0;
		session.strip_tiles.clear();
		session.switched_to = None;
	}
	restore_screen(&device).await.map_err(|e| e.to_string())
}

/// Asks the app to show a page on a deck, the same way a Sim Deck page key does.
#[command]
pub async fn device_test_switch_profile(device: String, profile: String) -> Result<(), String> {
	touch(&device);
	crate::events::inbound::switch_profile_for_test(&device, &profile).await.map_err(|e| e.to_string())
}

/// Ends the session and repaints the deck's normal page.
#[command]
pub async fn device_test_finish(device: String) -> Result<(), String> {
	SESSIONS.remove(&device);
	if crate::shared::DEVICES.contains_key(&device) {
		restore_screen(&device).await.map_err(|e| e.to_string())?;
	}
	Ok(())
}

// ---------------------------------------------------------------------------------------------
// "Runs Sim Deck" status
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Default)]
pub struct SimStatus {
	device_registered: bool,
	device_plugin_connected: bool,
	strip_plugin_connected: bool,
	selected_profile: String,
	golf_home_exists: bool,
	golf_home_keys: usize,
	strip_keys: usize,
	strip_images: u32,
	strip_tiles: usize,
	press_position: Option<u8>,
	press_label: String,
	presses: Vec<u8>,
	switched_to: Option<String>,
	sim_tuner_reachable: bool,
}

/// What the Golf Home page on disk holds: populated keys, strip-plugin keys and the first page key to press.
#[derive(Default, Debug, PartialEq)]
pub struct HomeSummary {
	pub keys: usize,
	pub strip_keys: usize,
	pub press: Option<(u8, String)>,
}

pub fn summarize_home(profile: &serde_json::Value) -> HomeSummary {
	let mut summary = HomeSummary::default();
	let Some(keys) = profile.get("keys").and_then(|k| k.as_array()) else { return summary };
	for (position, key) in keys.iter().enumerate() {
		let Some(uuid) = key.pointer("/action/uuid").and_then(|u| u.as_str()) else { continue };
		summary.keys += 1;
		if uuid.starts_with("com.simtuner.golfdeck.strip.") {
			summary.strip_keys += 1;
		}
		if summary.press.is_none() && uuid == SWITCH_PROFILE_UUID {
			let target = key.pointer("/settings/profile").and_then(|p| p.as_str()).unwrap_or_default();
			// Skip page keys that point back at Home itself.
			if !target.is_empty() && target != GOLF_HOME {
				summary.press = Some((position as u8, target.to_owned()));
			}
		}
	}
	summary
}

async fn sim_tuner_reachable() -> bool {
	let client = match reqwest::Client::builder().timeout(Duration::from_millis(800)).build() {
		Ok(client) => client,
		Err(_) => return false,
	};
	client.get("http://127.0.0.1:8080/api/deck-status").send().await.map(|r| r.status().is_success()).unwrap_or(false)
}

#[command]
pub async fn device_test_sim_status(device: String) -> SimStatus {
	touch(&device);
	let sockets = crate::events::registered_plugins().await;
	let mut status = SimStatus {
		device_registered: crate::shared::DEVICES.contains_key(&device),
		device_plugin_connected: sockets.iter().any(|p| p == DEVICE_PLUGIN),
		strip_plugin_connected: sockets.iter().any(|p| p == STRIP_PLUGIN),
		selected_profile: selected_profile_of(&device).await,
		..Default::default()
	};
	let home = crate::shared::config_dir().join("profiles").join(&device).join(format!("{GOLF_HOME}.json"));
	if let Ok(bytes) = tokio::fs::read(&home).await
		&& let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
	{
		let summary = summarize_home(&value);
		status.golf_home_exists = true;
		status.golf_home_keys = summary.keys;
		status.strip_keys = summary.strip_keys;
		if let Some((position, label)) = summary.press {
			status.press_position = Some(position);
			status.press_label = label;
		}
	}
	if let Some(session) = SESSIONS.get(&device) {
		status.strip_images = session.strip_images;
		status.strip_tiles = session.strip_tiles.len();
		status.presses = session.presses.clone();
		status.switched_to = session.switched_to.clone();
	}
	status.sim_tuner_reachable = sim_tuner_reachable().await;
	status
}

// ---------------------------------------------------------------------------------------------
// Result log
// ---------------------------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct TestRecord {
	model: String,
	vid_pid: String,
	serial: String,
	device_id: String,
	usb_revision: String,
	screen_check: String,
	key_check: String,
	brightness_check: String,
	runs_sim_deck: String,
	overall: String,
	notes: String,
}

const CSV_HEADER: &str = "timestamp,sim_deck_version,model,vid_pid,serial,device_id,usb_revision,screen_check,key_check,brightness_check,runs_sim_deck,overall,notes";

pub fn csv_field(value: &str) -> String {
	let flat = value.replace(['\r', '\n'], " ");
	if flat.contains([',', '"']) || flat.starts_with(' ') || flat.ends_with(' ') {
		format!("\"{}\"", flat.replace('"', "\"\""))
	} else {
		flat
	}
}

pub fn csv_line(timestamp: &str, version: &str, record: &TestRecord) -> String {
	[
		timestamp,
		version,
		&record.model,
		&record.vid_pid,
		&record.serial,
		&record.device_id,
		&record.usb_revision,
		&record.screen_check,
		&record.key_check,
		&record.brightness_check,
		&record.runs_sim_deck,
		&record.overall,
		&record.notes,
	]
	.iter()
	.map(|f| csv_field(f))
	.collect::<Vec<_>>()
	.join(",")
}

pub fn append_csv(path: &std::path::Path, line: &str) -> std::io::Result<()> {
	use std::io::Write;
	let needs_header = std::fs::metadata(path).map(|m| m.len() == 0).unwrap_or(true);
	let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
	if needs_header {
		writeln!(file, "{CSV_HEADER}")?;
	}
	writeln!(file, "{line}")
}

/// Appends one line to the per-unit log and returns its path.
#[command]
pub async fn device_test_save_record(record: TestRecord) -> Result<String, String> {
	let dir = crate::shared::config_dir();
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	let path = dir.join(CSV_NAME);
	let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
	let line = csv_line(&timestamp, env!("CARGO_PKG_VERSION"), &record);
	append_csv(&path, &line).map_err(|e| format!("could not write {}: {e}", path.display()))?;
	log::info!("Device Test: {} {} ({}) overall {}", record.model, record.vid_pid, record.serial, record.overall);
	Ok(path.display().to_string())
}

// ---------------------------------------------------------------------------------------------
// Launch flag (Start menu shortcut / command line)
// ---------------------------------------------------------------------------------------------

static LAUNCH_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn request_launch_ui() {
	LAUNCH_REQUESTED.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// 2.16.7: whether this launch is the Device Test (without consuming the flag).
#[tauri::command]
pub fn device_test_launch_pending() -> bool {
	LAUNCH_REQUESTED.load(std::sync::atomic::Ordering::SeqCst)
}

/// The window asks once it is ready whether it was started with `--device-test`.
#[command]
pub fn device_test_take_launch_flag() -> bool {
	LAUNCH_REQUESTED.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// Opens the Device Test in the running window.
pub fn open_ui(app: &tauri::AppHandle) {
	let _ = app.emit("open_device_test", ());
}

#[cfg(test)]
mod tests {
	use super::*;

	fn record() -> TestRecord {
		TestRecord {
			model: "Soomfon, \"XF\"".into(),
			vid_pid: "1500:3003".into(),
			serial: "470B03783E09".into(),
			device_id: "99-470B03783E09".into(),
			usb_revision: "0002".into(),
			screen_check: "PASS".into(),
			key_check: "PASS".into(),
			brightness_check: "PASS".into(),
			runs_sim_deck: "PASS".into(),
			overall: "PASS".into(),
			notes: "line1\nline2".into(),
		}
	}

	#[test]
	fn csv_quotes_commas_quotes_and_newlines() {
		assert_eq!(csv_field("plain"), "plain");
		assert_eq!(csv_field("a,b"), "\"a,b\"");
		assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
		assert_eq!(csv_field("a\nb"), "a b");
		let line = csv_line("2026-11-28 14:00:00", "2.15.3", &record());
		assert_eq!(line.split(',').count(), 13 + 1, "the quoted model adds one comma: {line}");
		assert!(line.starts_with("2026-11-28 14:00:00,2.15.3,\"Soomfon, \"\"XF\"\"\",1500:3003,470B03783E09,"));
		assert!(line.ends_with(",PASS,PASS,PASS,PASS,PASS,line1 line2"));
	}

	#[test]
	fn csv_gets_a_header_once() {
		let dir = std::env::temp_dir().join(format!("simdeck-devtest-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join(CSV_NAME);
		append_csv(&path, "one").unwrap();
		append_csv(&path, "two").unwrap();
		let text = std::fs::read_to_string(&path).unwrap();
		assert_eq!(text.lines().collect::<Vec<_>>(), vec![CSV_HEADER, "one", "two"]);
		assert_eq!(CSV_HEADER.split(',').count(), 13);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn golf_home_summary_finds_the_first_page_key() {
		let home: serde_json::Value = serde_json::from_str(include_str!("../../simtuner/profiles/Golf Home.json")).unwrap();
		let summary = summarize_home(&home);
		assert_eq!(summary.keys, 18);
		assert_eq!(summary.strip_keys, 8);
		assert_eq!(summary.press, Some((0, "GSPro".to_owned())));
	}

	#[test]
	fn summary_skips_missing_keys_and_self_links() {
		let home = serde_json::json!({ "keys": [
			null,
			{ "action": { "uuid": SWITCH_PROFILE_UUID }, "settings": { "profile": "Golf Home" } },
			{ "action": { "uuid": SWITCH_PROFILE_UUID }, "settings": { "profile": "Range" } }
		]});
		assert_eq!(summarize_home(&home).press, Some((2, "Range".to_owned())));
		assert_eq!(summarize_home(&serde_json::json!({})), HomeSummary::default());
	}

	#[test]
	fn usb_ids_match_the_device_plugin_ids() {
		let soomfon = KNOWN.iter().find(|k| k.vid == 0x1500 && k.pid == 0x3003).unwrap();
		assert_eq!(device_id_for(soomfon, "470B03783E09"), "99-470B03783E09");
		let rev2 = KNOWN.iter().find(|k| k.vid == 0x0300 && k.pid == 0x3010).unwrap();
		assert_eq!(device_id_for(rev2, "4250D278592E"), "99-4250D278592E");
		let v1 = KNOWN.iter().find(|k| k.vid == 0x5548 && k.pid == 0x6674).unwrap();
		assert_eq!(device_id_for(v1, "whatever"), "99-355499441494-153");
	}
}

#[cfg(test)]
pub(crate) fn set_capture_for_test(device: &str, enabled: bool) {
	if enabled {
		SESSIONS.insert(
			device.to_owned(),
			Session {
				mode: Mode::Capture,
				last_seen: Instant::now(),
				presses: Vec::new(),
				strip_images: 0,
				strip_tiles: HashSet::new(),
				switched_to: None,
			},
		);
	} else {
		SESSIONS.remove(device);
	}
}
