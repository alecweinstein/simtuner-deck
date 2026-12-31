//! Sim Deck license activation: HARD lock (paid from the first launch).
//!
//! The user pastes the Sim Deck license key from Whop (or opens a
//! simtuner://activate?key=… link). Sim Deck checks it against
//! POST https://simtuner.com/api/simdeck/licensing/validate with a machine id
//! derived from the Windows MachineGuid, stores it in simdeck-license.json and
//! re-checks it every 12 hours.
//!
//! There is no trial and no grace period. Until a valid key is activated the
//! deck keys do nothing (every press just opens the activation screen) and the
//! window shows a full-screen activation gate that can't be dismissed.
//!
//! Paying users: a key the server accepted keeps working offline for
//! OFFLINE_MAX_DAYS after the last successful check (golf-sim PCs are often
//! offline). Network errors and HTTP 503 never change the stored answer, but
//! a stale one eventually asks for one online check.
//!
//! Full license keys are never logged (only the last 4 characters).

use crate::shared::config_dir;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Emitter;

pub const VALIDATE_URL: &str = "https://simtuner.com/api/simdeck/licensing/validate";
pub const DEACTIVATE_URL: &str = "https://simtuner.com/api/simdeck/licensing/deactivate";
/// How long a previously confirmed key keeps working with no successful online check.
pub const OFFLINE_MAX_DAYS: i64 = 14;
const RECHECK_EVERY: Duration = Duration::from_secs(12 * 3600);
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(20);
const LICENSE_FILE: &str = "simdeck-license.json";
pub const STATE_FILE: &str = "simdeck-license-state.json";
const DAY: i64 = 86_400;

/// What is stored on this PC.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stored {
	/// Unix seconds of the first run of a licensing-aware build (kept for old files; no longer used for any grace).
	pub first_run_at: i64,
	/// Machine id used when the key was activated (fallback ids are kept here too).
	pub machine_id: String,
	pub key: Option<String>,
	/// Last definitive answer from the server for `key` ("ok", "inactive", …).
	pub last_code: Option<String>,
	/// Unix seconds of the last "ok".
	pub last_ok_at: Option<i64>,
	/// Unix seconds of the last attempt (any outcome).
	pub last_checked_at: Option<i64>,
	/// Last attempt could not reach the server.
	pub last_check_offline: bool,
	pub plan_id: Option<String>,
	pub seats_used: Option<u32>,
	pub seats_max: Option<u32>,
}

/// One answer from the license route.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
	/// HTTP 200 with a code (ok, invalid_key, wrong_product, inactive, seat_limit, deactivated).
	Code { code: String, plan_id: Option<String>, seats_used: Option<u32>, seats_max: Option<u32> },
	/// HTTP 400: the key or machine id was rejected as malformed.
	BadInput,
	/// Network error, timeout, 503 or anything else: treat as offline, change nothing.
	Offline(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
	/// Activated; the last check said ok.
	Licensed,
	/// Activated earlier; the server can't be reached right now (still licensed).
	LicensedOffline,
	/// No key yet. Locked.
	Unlicensed,
	/// A stored key the server no longer accepts (inactive, invalid, …). Locked.
	Problem,
	/// Activated, but no successful online check for OFFLINE_MAX_DAYS. Locked until one succeeds.
	OfflineExpired,
}

#[derive(Clone, Debug, Serialize)]
pub struct View {
	pub state: State,
	pub key_hint: Option<String>,
	pub last_code: Option<String>,
	pub last_ok_at: Option<i64>,
	pub last_checked_at: Option<i64>,
	pub offline: bool,
	pub seats_used: Option<u32>,
	pub seats_max: Option<u32>,
	/// Deck keys are disabled and the window shows the activation gate.
	pub locked: bool,
	pub show_reminder: bool,
	pub show_activate_tile: bool,
	pub message: String,
}

/// Mask a key for logs and the UI: "…9D0W".
pub fn mask(key: &str) -> String {
	let chars: Vec<char> = key.trim().chars().collect();
	if chars.len() <= 4 {
		return "…".to_owned();
	}
	format!("…{}", chars[chars.len() - 4..].iter().collect::<String>())
}

/// The route's own rule: 3–256 ASCII letters, digits, hyphens or underscores.
pub fn valid_token(s: &str) -> bool {
	(3..=256).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Clean up a pasted key (spaces, quotes, a "Key:" label).
pub fn normalize_key(raw: &str) -> String {
	let s = raw.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '`').trim();
	let s = s.strip_prefix("License key:").or_else(|| s.strip_prefix("license key:")).or_else(|| s.strip_prefix("Key:")).unwrap_or(s);
	s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn machine_id_from_guid(guid: &str) -> String {
	let mut h = Sha256::new();
	h.update(b"simdeck-machine-v1:");
	h.update(guid.trim().to_lowercase().as_bytes());
	let digest = h.finalize();
	let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
	format!("sd1-{}", &hex[..48])
}

#[cfg(windows)]
fn read_machine_guid() -> Option<String> {
	use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW};
	let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
	let sub = wide("SOFTWARE\\Microsoft\\Cryptography");
	let val = wide("MachineGuid");
	let mut buf = [0u16; 128];
	let mut size = (buf.len() * 2) as u32;
	let rc = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
	if rc != 0 {
		return None;
	}
	let n = (size as usize / 2).saturating_sub(1).min(buf.len());
	let s = String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').trim().to_owned();
	(!s.is_empty()).then_some(s)
}

#[cfg(not(windows))]
fn read_machine_guid() -> Option<String> {
	std::fs::read_to_string("/etc/machine-id").ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Stable id for this PC: the hashed MachineGuid, or a random id kept in the
/// license file when the registry can't be read.
fn machine_id(stored: &mut Stored) -> String {
	if let Some(guid) = read_machine_guid() {
		return machine_id_from_guid(&guid);
	}
	if stored.machine_id.is_empty() || !valid_token(&stored.machine_id) {
		let mut h = Sha256::new();
		h.update(format!("{:?}{}{:?}", std::time::SystemTime::now(), std::process::id(), std::thread::current().id()).as_bytes());
		let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
		stored.machine_id = format!("sdr-{}", &hex[..48]);
	}
	stored.machine_id.clone()
}

pub fn now() -> i64 {
	crate::simfocus::now_secs()
}

pub fn message_for(code: &str) -> &'static str {
	match code {
		"ok" => "Sim Deck is activated on this PC. Thank you!",
		"invalid_key" => "We couldn't find that license key. Copy it from your Whop orders under Sim Deck Download and try again.",
		"wrong_product" => "That key is for a different product (for example Sim Tuner). Use the Sim Deck key from your Whop orders under Sim Deck Download.",
		"inactive" => "This Sim Deck purchase is no longer active. If that's a mistake, reach out on the Sim Tuner Discord and we'll sort it out.",
		"seat_limit" => "Sim Deck is already active on 2 PCs. Deactivate it on one of them (Settings → License), or use Reset key in your Whop orders.",
		"deactivated" => "Sim Deck was deactivated on this PC. You can activate it again any time.",
		"bad_input" => "That doesn't look like a Sim Deck license key. Keys are letters, numbers and dashes — copy the whole key from Whop.",
		"membership_id" => "That's a Whop membership ID (mem_…), not a license key. Open Sim Deck Download in your Whop orders and copy the license key.",
		"offline" => "Couldn't reach simtuner.com right now. Check this PC's internet connection and try again in a minute.",
		_ => "Something unexpected happened while checking the license. Try again in a minute.",
	}
}

pub fn view_of(s: &Stored, now: i64) -> View {
	let stale = |ok_at: Option<i64>| now - ok_at.unwrap_or(0) > OFFLINE_MAX_DAYS * DAY;
	let state = match (&s.key, s.last_code.as_deref()) {
		(Some(_), Some("ok")) if s.last_check_offline && stale(s.last_ok_at) => State::OfflineExpired,
		(Some(_), Some("ok")) if s.last_check_offline => State::LicensedOffline,
		(Some(_), Some("ok")) => State::Licensed,
		(Some(_), Some(_)) => State::Problem,
		// A key that was stored but never confirmed by the server does not unlock anything.
		(Some(_), None) => State::Problem,
		(None, _) => State::Unlicensed,
	};
	let message = match state {
		State::Licensed => message_for("ok").to_owned(),
		State::LicensedOffline => "Sim Deck is activated. We couldn't reach simtuner.com on the last check; that's fine, nothing changes.".to_owned(),
		State::Unlicensed => "Sim Deck is paid software. Enter the Sim Deck license key from your Whop orders (Sim Deck Download) to unlock it.".to_owned(),
		State::OfflineExpired => format!(
			"Sim Deck needs to check your license online (it hasn't been able to for {OFFLINE_MAX_DAYS} days). Connect this PC to the internet and press Check again."
		),
		State::Problem => match s.last_code.as_deref() {
			Some(code) => message_for(code).to_owned(),
			None => "Sim Deck couldn't confirm this license key. Connect to the internet and press Check again, or enter the key again.".to_owned(),
		},
	};
	let locked = matches!(state, State::Unlicensed | State::Problem | State::OfflineExpired);
	View {
		state,
		key_hint: s.key.as_deref().map(mask),
		last_code: s.last_code.clone(),
		last_ok_at: s.last_ok_at,
		last_checked_at: s.last_checked_at,
		offline: s.last_check_offline,
		seats_used: s.seats_used,
		seats_max: s.seats_max,
		locked,
		show_reminder: locked,
		show_activate_tile: locked,
		message,
	}
}

/// Can Sim Deck be used right now? False until a valid Sim Deck license is activated.
pub fn is_licensed() -> bool {
	!view_of(&load(), now()).locked
}

/// Bring the window forward with the activation gate (a deck key was pressed while locked).
pub fn show_gate() {
	if let Some(app) = crate::APP_HANDLE.get() {
		if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
			let _ = window.show();
			let _ = window.unminimize();
			let _ = window.set_focus();
		}
	}
}

/// Apply a re-check of the stored key. Offline never changes the result.
pub fn apply_recheck(s: &mut Stored, reply: &Reply, now: i64) {
	s.last_checked_at = Some(now);
	match reply {
		Reply::Offline(_) => s.last_check_offline = true,
		Reply::BadInput => {
			// The stored key can't be malformed (we checked it before saving); be safe and only note it.
			s.last_check_offline = true;
		}
		Reply::Code { code, plan_id, seats_used, seats_max } => {
			s.last_check_offline = false;
			match code.as_str() {
				"ok" => {
					s.last_code = Some("ok".to_owned());
					s.last_ok_at = Some(now);
					s.plan_id = plan_id.clone().or(s.plan_id.take());
					s.seats_used = seats_used.or(s.seats_used);
					s.seats_max = seats_max.or(s.seats_max);
				}
				// Definitive answers that the key no longer works here.
				"invalid_key" | "wrong_product" | "inactive" | "seat_limit" => s.last_code = Some(code.clone()),
				// Anything else (e.g. a future code): keep the previous result.
				_ => {}
			}
		}
	}
}

fn license_path() -> PathBuf {
	config_dir().join(LICENSE_FILE)
}

static FILE_LOCK: Mutex<()> = Mutex::new(());

pub fn load() -> Stored {
	let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	let mut s: Stored = std::fs::read_to_string(license_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
	if s.first_run_at == 0 {
		s.first_run_at = now();
		let _ = write_locked(&s);
	}
	s
}

fn write_locked(s: &Stored) -> Result<(), anyhow::Error> {
	std::fs::create_dir_all(config_dir())?;
	let tmp = license_path().with_extension("json.tmp");
	std::fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
	std::fs::rename(&tmp, license_path())?;
	Ok(())
}

pub fn save(s: &Stored) -> Result<(), anyhow::Error> {
	let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	write_locked(s)?;
	drop(_g);
	publish(s);
	Ok(())
}

/// Write the state file the strip plugin reads, and tell the window.
pub fn publish(s: &Stored) {
	let v = view_of(s, now());
	let state = serde_json::json!({
		"showActivateTile": v.show_activate_tile,
		"state": v.state,
		"keyHint": v.key_hint,
		"updatedAt": now(),
	});
	let path = config_dir().join(STATE_FILE);
	let tmp = path.with_extension("json.tmp");
	if std::fs::write(&tmp, state.to_string()).and_then(|_| std::fs::rename(&tmp, &path)).is_err() {
		log::warn!("license: could not write {STATE_FILE}");
	}
	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = app.emit("license_changed", v);
	}
}

#[derive(Deserialize)]
struct RawReply {
	code: Option<String>,
	#[serde(rename = "planId")]
	plan_id: Option<String>,
	#[serde(rename = "seatsUsed")]
	seats_used: Option<u32>,
	#[serde(rename = "seatsMax")]
	seats_max: Option<u32>,
}

pub fn parse_reply(status: u16, body: &str) -> Reply {
	match status {
		200 => match serde_json::from_str::<RawReply>(body) {
			Ok(RawReply { code: Some(code), plan_id, seats_used, seats_max }) => Reply::Code { code, plan_id, seats_used, seats_max },
			_ => Reply::Offline("unrecognised reply".to_owned()),
		},
		400 => Reply::BadInput,
		other => Reply::Offline(format!("HTTP {other}")),
	}
}

async fn post(url: &str, key: &str, machine_id: &str) -> Reply {
	let client = match reqwest::Client::builder().timeout(Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build() {
		Ok(c) => c,
		Err(e) => return Reply::Offline(e.to_string()),
	};
	let body = serde_json::json!({ "licenseKey": key, "machineId": machine_id });
	match client.post(url).header("User-Agent", format!("SimDeck/{}", crate::built_info::PKG_VERSION)).json(&body).send().await {
		Ok(resp) => {
			let status = resp.status().as_u16();
			let text = resp.text().await.unwrap_or_default();
			let text: String = text.chars().take(16_384).collect();
			parse_reply(status, &text)
		}
		Err(e) => Reply::Offline(if e.is_timeout() { "timeout".to_owned() } else { "network error".to_owned() }),
	}
}

fn describe(reply: &Reply) -> String {
	match reply {
		Reply::Code { code, .. } => code.clone(),
		Reply::BadInput => "bad_input".to_owned(),
		Reply::Offline(why) => format!("offline ({why})"),
	}
}

static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn recheck() -> View {
	let _busy = BUSY.lock().await;
	let mut s = load();
	let Some(key) = s.key.clone() else {
		publish(&s);
		return view_of(&s, now());
	};
	let mid = machine_id(&mut s);
	let reply = post(VALIDATE_URL, &key, &mid).await;
	log::info!("license: re-check {} → {}", mask(&key), describe(&reply));
	apply_recheck(&mut s, &reply, now());
	let _ = save(&s);
	view_of(&s, now())
}

/// Start-up: publish the current state, then re-check periodically.
pub fn init() {
	let s = load();
	publish(&s);
	if view_of(&s, now()).locked {
		show_gate();
	}
	log::info!("license: {:?} ({})", view_of(&s, now()).state, s.key.as_deref().map(mask).unwrap_or_else(|| "no key".to_owned()));
	tokio::spawn(async {
		tokio::time::sleep(FIRST_CHECK_AFTER).await;
		loop {
			let v = recheck().await;
			// Re-publish daily too so the grace period ending shows up without a restart.
			let wait = if v.offline { Duration::from_secs(3600) } else { RECHECK_EVERY };
			let mut waited = Duration::ZERO;
			while waited < wait {
				let step = Duration::from_secs(3600).min(wait - waited);
				tokio::time::sleep(step).await;
				waited += step;
				publish(&load());
			}
		}
	});
}

#[derive(Serialize)]
pub struct ActionResult {
	pub ok: bool,
	pub code: String,
	pub message: String,
	pub view: View,
}

#[tauri::command]
pub async fn license_status() -> View {
	view_of(&load(), now())
}

#[tauri::command]
pub async fn license_recheck() -> View {
	recheck().await
}

#[tauri::command]
pub async fn license_activate(key: String) -> ActionResult {
	let _busy = BUSY.lock().await;
	let mut s = load();
	let key = normalize_key(&key);
	let fail = |code: &str, s: &Stored| ActionResult { ok: false, code: code.to_owned(), message: message_for(code).to_owned(), view: view_of(s, now()) };
	if key.to_lowercase().starts_with("mem_") {
		return fail("membership_id", &s);
	}
	if !valid_token(&key) {
		return fail("bad_input", &s);
	}
	let mid = machine_id(&mut s);
	let reply = post(VALIDATE_URL, &key, &mid).await;
	log::info!("license: activate {} → {}", mask(&key), describe(&reply));
	match reply {
		Reply::Code { code, plan_id, seats_used, seats_max } if code == "ok" => {
			s.key = Some(key);
			s.machine_id = mid;
			s.last_code = Some("ok".to_owned());
			s.last_ok_at = Some(now());
			s.last_checked_at = Some(now());
			s.last_check_offline = false;
			s.plan_id = plan_id;
			s.seats_used = seats_used;
			s.seats_max = seats_max;
			let _ = save(&s);
			ActionResult { ok: true, code, message: message_for("ok").to_owned(), view: view_of(&s, now()) }
		}
		// A rejected new key never replaces a working stored one.
		Reply::Code { code, .. } => fail(&code, &s),
		Reply::BadInput => fail("bad_input", &s),
		Reply::Offline(_) => fail("offline", &s),
	}
}

#[tauri::command]
pub async fn license_deactivate() -> ActionResult {
	let _busy = BUSY.lock().await;
	let mut s = load();
	let Some(key) = s.key.clone() else {
		return ActionResult { ok: true, code: "deactivated".to_owned(), message: message_for("deactivated").to_owned(), view: view_of(&s, now()) };
	};
	let mid = machine_id(&mut s);
	let reply = post(DEACTIVATE_URL, &key, &mid).await;
	log::info!("license: deactivate {} → {}", mask(&key), describe(&reply));
	match reply {
		// Freed on the server, or the server doesn't know this key: forget it here.
		Reply::Code { code, .. } if code == "deactivated" || code == "invalid_key" || code == "wrong_product" => {
			s.key = None;
			s.last_code = None;
			s.last_ok_at = None;
			s.last_check_offline = false;
			s.plan_id = None;
			s.seats_used = None;
			s.seats_max = None;
			let _ = save(&s);
			ActionResult { ok: true, code: "deactivated".to_owned(), message: message_for("deactivated").to_owned(), view: view_of(&s, now()) }
		}
		Reply::Offline(_) | Reply::BadInput => ActionResult {
			ok: false,
			code: "offline".to_owned(),
			message: "Couldn't reach simtuner.com, so this PC's slot wasn't freed. Nothing changed; try again when you're online.".to_owned(),
			view: view_of(&s, now()),
		},
		Reply::Code { code, .. } => ActionResult { ok: false, code: code.clone(), message: message_for(&code).to_owned(), view: view_of(&s, now()) },
	}
}

// simtuner://activate[?key=…] — from a link, or the strip's ACTIVATE tile.

static PENDING_LINK: Mutex<Option<Option<String>>> = Mutex::new(None);

/// Returns true when `url` was a Sim Deck activation link (and handles it).
pub fn handle_activate_url(url: &str) -> bool {
	let Ok(parsed) = reqwest::Url::parse(url.trim()) else { return false };
	let is_activate = parsed.scheme() == "simtuner" && (parsed.host_str() == Some("activate") || parsed.path().trim_matches('/') == "activate");
	if !is_activate {
		return false;
	}
	let key = parsed.query_pairs().find(|(k, _)| k == "key").map(|(_, v)| normalize_key(&v)).filter(|k| valid_token(k));
	log::info!("license: activation link opened{}", key.as_deref().map(|k| format!(" with key {}", mask(k))).unwrap_or_default());
	*PENDING_LINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(key.clone());
	if let Some(app) = crate::APP_HANDLE.get() {
		if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
			let _ = window.show();
			let _ = window.unminimize();
			let _ = window.set_focus();
		}
		let _ = app.emit("license_open", key);
	}
	true
}

#[derive(Serialize, Debug, PartialEq)]
pub struct PendingLink {
	pub pending: bool,
	pub key: Option<String>,
}

fn take_pending() -> Option<Option<String>> {
	PENDING_LINK.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The window asks on start-up whether it was launched by an activation link.
#[tauri::command]
pub fn license_take_pending_link() -> PendingLink {
	match take_pending() {
		Some(key) => PendingLink { pending: true, key },
		None => PendingLink { pending: false, key: None },
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn base(now: i64) -> Stored {
		Stored { first_run_at: now - 5 * DAY, ..Default::default() }
	}

	#[test]
	fn masking_never_shows_more_than_4() {
		assert_eq!(mask("S-123456-ABCDEFGH-9D0W"), "…9D0W");
		assert_eq!(mask("abc"), "…");
		assert_eq!(mask("  ABCDE "), "…BCDE");
	}

	#[test]
	fn key_cleanup_and_rules() {
		assert_eq!(normalize_key("  \"S-1234-ABCD\" \n"), "S-1234-ABCD");
		assert_eq!(normalize_key("License key: S-1 2 3"), "S-123");
		assert!(valid_token("S-000000-00000000-0000000"));
		assert!(!valid_token("ab"));
		assert!(!valid_token("has space"));
		assert!(!valid_token("emoji🙂key"));
		assert!(!valid_token(&"a".repeat(257)));
	}

	#[test]
	fn machine_id_is_stable_and_valid() {
		let a = machine_id_from_guid("6F9619FF-8B86-D011-B42D-00C04FC964FF");
		let b = machine_id_from_guid(" 6f9619ff-8b86-d011-b42d-00c04fc964ff ");
		assert_eq!(a, b);
		assert!(valid_token(&a), "{a}");
		assert!(!a.contains("6f9619ff"), "raw GUID must not leak");
		assert_ne!(a, machine_id_from_guid("00000000-0000-0000-0000-000000000000"));
	}

	#[test]
	fn replies_parse() {
		assert_eq!(
			parse_reply(200, r#"{"protocolVersion":1,"code":"invalid_key","valid":false,"accessGranted":false,"error":"x"}"#),
			Reply::Code { code: "invalid_key".into(), plan_id: None, seats_used: None, seats_max: None }
		);
		assert_eq!(
			parse_reply(200, r#"{"code":"ok","planId":"plan_x","seatsUsed":1,"seatsMax":2}"#),
			Reply::Code { code: "ok".into(), plan_id: Some("plan_x".into()), seats_used: Some(1), seats_max: Some(2) }
		);
		assert_eq!(parse_reply(400, "{}"), Reply::BadInput);
		assert!(matches!(parse_reply(503, ""), Reply::Offline(_)));
		assert!(matches!(parse_reply(200, "<html>"), Reply::Offline(_)));
		assert!(matches!(parse_reply(500, ""), Reply::Offline(_)));
	}

	#[test]
	fn no_key_is_locked_from_the_first_launch() {
		let n = 1_800_000_000;
		// A brand-new install (first run just now) and an old one are both locked: no trial, no grace.
		for first in [n, n - 5 * DAY, n - 31 * DAY, n - 400 * DAY] {
			let s = Stored { first_run_at: first, ..Default::default() };
			let v = view_of(&s, n);
			assert_eq!(v.state, State::Unlicensed, "first_run_at {first}");
			assert!(v.locked && v.show_reminder && v.show_activate_tile);
		}
		// A default (never-written) record is locked too.
		assert!(view_of(&Stored::default(), n).locked);
	}

	#[test]
	fn stored_but_unconfirmed_key_is_locked() {
		let n = 1_800_000_000;
		let s = Stored { key: Some("S-000000-00000000-0000000".into()), ..Default::default() };
		let v = view_of(&s, n);
		assert_eq!(v.state, State::Problem);
		assert!(v.locked);
	}

	#[test]
	fn confirmed_key_is_unlocked_and_offline_ceiling_applies() {
		let n = 1_800_000_000;
		let mut s = base(n);
		s.key = Some("S-000000-00000000-0000000".into());
		s.last_code = Some("ok".into());
		s.last_ok_at = Some(n - DAY);
		assert_eq!(view_of(&s, n).state, State::Licensed);
		assert!(!view_of(&s, n).locked);
		// Offline within the ceiling: still unlocked.
		s.last_check_offline = true;
		s.last_ok_at = Some(n - (OFFLINE_MAX_DAYS - 1) * DAY);
		let v = view_of(&s, n);
		assert_eq!(v.state, State::LicensedOffline);
		assert!(!v.locked);
		// Offline past the ceiling: locked until one online check succeeds.
		s.last_ok_at = Some(n - (OFFLINE_MAX_DAYS + 1) * DAY);
		let v = view_of(&s, n);
		assert_eq!(v.state, State::OfflineExpired);
		assert!(v.locked);
		apply_recheck(&mut s, &Reply::Code { code: "ok".into(), plan_id: None, seats_used: Some(1), seats_max: Some(2) }, n);
		assert_eq!(view_of(&s, n).state, State::Licensed);
	}

	#[test]
	fn offline_never_changes_the_stored_answer() {
		let n = 1_800_000_000;
		let mut s = base(n);
		s.first_run_at = n - 400 * DAY;
		s.key = Some("S-000000-00000000-0000000".into());
		s.last_code = Some("ok".into());
		s.last_ok_at = Some(n - (OFFLINE_MAX_DAYS - 1) * DAY);
		for r in [Reply::Offline("timeout".into()), Reply::Offline("HTTP 503".into()), Reply::BadInput] {
			let mut t = s.clone();
			apply_recheck(&mut t, &r, n);
			let v = view_of(&t, n);
			assert_eq!(v.state, State::LicensedOffline);
			assert!(!v.locked && !v.show_activate_tile && !v.show_reminder);
			assert_eq!(t.last_code.as_deref(), Some("ok"));
		}
		// Back online: licensed again.
		apply_recheck(&mut s, &Reply::Code { code: "ok".into(), plan_id: None, seats_used: Some(1), seats_max: Some(2) }, n);
		assert_eq!(view_of(&s, n).state, State::Licensed);
		assert_eq!(s.seats_used, Some(1));
	}

	#[test]
	fn definitive_codes_lock() {
		let n = 1_800_000_000;
		for code in ["inactive", "invalid_key", "wrong_product", "seat_limit"] {
			let mut s = base(n);
			s.key = Some("S-000000-00000000-0000000".into());
			s.last_code = Some("ok".into());
			apply_recheck(&mut s, &Reply::Code { code: code.into(), plan_id: None, seats_used: None, seats_max: None }, n);
			let v = view_of(&s, n);
			assert_eq!(v.state, State::Problem, "{code}");
			assert!(v.locked && v.show_activate_tile && v.show_reminder);
			assert_eq!(v.message, message_for(code));
			assert_eq!(v.key_hint.as_deref(), Some("…0000"));
		}
		// Unknown future code keeps the old result.
		let mut s = base(n);
		s.key = Some("k-1234".into());
		s.last_code = Some("ok".into());
		apply_recheck(&mut s, &Reply::Code { code: "something_new".into(), plan_id: None, seats_used: None, seats_max: None }, n);
		assert_eq!(view_of(&s, n).state, State::Licensed);
	}

	#[test]
	fn every_code_has_a_friendly_message() {
		for code in ["ok", "invalid_key", "wrong_product", "inactive", "seat_limit", "deactivated", "bad_input", "membership_id", "offline"] {
			let m = message_for(code);
			assert!(!m.starts_with("Something unexpected"), "{code}");
		}
	}

	#[test]
	fn activation_links() {
		// No app handle in tests: only the parsing / recognition matters.
		assert!(handle_activate_url("simtuner://activate"));
		assert_eq!(take_pending(), Some(None));
		assert!(handle_activate_url("simtuner://activate?key=S-000000-00000000-0000000"));
		assert_eq!(license_take_pending_link(), PendingLink { pending: true, key: Some("S-000000-00000000-0000000".into()) });
		assert!(handle_activate_url("simtuner://activate?key=bad%20key%21"));
		assert_eq!(take_pending(), Some(None), "malformed key is dropped, panel still opens");
		assert!(!handle_activate_url("simtuner://plugins/message/x"));
		assert!(!handle_activate_url("https://simtuner.com/activate"));
		assert_eq!(license_take_pending_link(), PendingLink { pending: false, key: None });
	}

	/// Live route, FAKE keys only (never a real customer key: a real key would bind this
	/// machine id). Run with: cargo test -- --ignored license::tests::live_fake_keys
	#[tokio::test]
	#[ignore]
	async fn live_fake_keys() {
		let mid = machine_id_from_guid("simdeck-box-test-not-a-real-pc");
		let r = post(VALIDATE_URL, "S-000000-00000000-0000000", &mid).await;
		assert_eq!(r, Reply::Code { code: "invalid_key".into(), plan_id: None, seats_used: None, seats_max: None }, "{r:?}");
		let r = post(DEACTIVATE_URL, "S-000000-00000000-0000000", &mid).await;
		assert!(matches!(&r, Reply::Code { code, .. } if code == "invalid_key"), "{r:?}");
		// The route itself rejects a too-short key with 400.
		assert_eq!(post(VALIDATE_URL, "ab", &mid).await, Reply::BadInput);
		// An unreachable host is offline, never a rejection.
		assert!(matches!(post("https://127.0.0.1:9/api/simdeck/licensing/validate", "S-000000-00000000-0000000", &mid).await, Reply::Offline(_)));
	}

	/// Reads the real MachineGuid (Windows / wine). Ignored: needs the registry.
	#[test]
	#[ignore]
	fn machine_guid_reads() {
		let guid = read_machine_guid().expect("MachineGuid");
		let id = machine_id_from_guid(&guid);
		assert!(valid_token(&id) && id.starts_with("sd1-") && id.len() == 52, "{id}");
		let mut s = Stored::default();
		assert_eq!(machine_id(&mut s), id, "uses the registry, not a random id");
		assert!(s.machine_id.is_empty());
	}
}

