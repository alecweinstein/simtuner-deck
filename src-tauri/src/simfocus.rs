//! Sim Deck 2.16.0: bring the sim's window to the front before a Simulate Input
//! key types into it.
//!
//! Each Golf Deck sim page (GSPro, GSPro 2, PurePlay, …) belongs to a sim group.
//! Before a Simulate Input key-down on such a page, Sim Deck finds that sim's
//! window and makes it the foreground window, then lets the key through. If the
//! window can't be found, or Windows refuses to bring it forward, the key shows
//! its alert and nothing is typed (typing into the wrong window is the problem
//! this solves).
//!
//! Window lookup order:
//! 1. The user's link for the group (`sim-links.json`): the exe captured by the
//!    "Link to Sim" key or Settings → Sim windows, then its title as a fallback.
//! 2. The built-in guesses in `sim-targets.json` (user-editable; every shipped
//!    entry is marked unverified until Alec confirms the real exe names).
//! 3. Nothing found: alert, type nothing.
//!
//! Auto-learn: while a sim page is showing and the group has no link yet, the
//! first foreground window whose exe or title matches the built-in guess is
//! saved as the link (source "auto") and a toast says so.

use crate::shared::{ActionContext, config_dir};

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use tauri::Emitter;

pub const LINK_ACTION_UUID: &str = "simdeck.linksim";
pub const INPUT_SIMULATION_UUID: &str = "com.amansprojects.starterpack.inputsimulation";

/// Bump when the built-in defaults change; an unedited sim-targets.json with a
/// lower version is rewritten with the new defaults.
pub const TARGETS_VERSION: u32 = 1;
const TARGETS_FILE: &str = "sim-targets.json";
const LINKS_FILE: &str = "sim-links.json";

/// Programs whose windows are never a sim, so a title substring match on them
/// is ignored (a browser tab titled "GSPro keyboard shortcuts", Explorer, …).
/// Exact-title targets (Sim Tuner) and user links by exe are not filtered.
pub const NEVER_A_SIM: &[&str] = &[
	"chrome.exe",
	"msedge.exe",
	"firefox.exe",
	"brave.exe",
	"opera.exe",
	"vivaldi.exe",
	"explorer.exe",
	"discord.exe",
	"slack.exe",
	"code.exe",
	"notepad.exe",
	"sim-deck.exe",
	"opendeck.exe",
	"steamwebhelper.exe",
	"applicationframehost.exe",
	"searchhost.exe",
	"shellexperiencehost.exe",
	"startmenuexperiencehost.exe",
	"lockapp.exe",
	"textinputhost.exe",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SimTarget {
	pub id: String,
	pub name: String,
	/// Deck page (profile) names that belong to this sim.
	pub pages: Vec<String>,
	/// Process exe names (case-insensitive), e.g. "GSPro.exe".
	pub exes: Vec<String>,
	/// Window title substrings (case-insensitive), used when no exe matches.
	pub titles: Vec<String>,
	/// Titles must match exactly (Sim Tuner's window is titled exactly "Sim Tuner").
	pub title_exact: bool,
	/// false until the exe / title were confirmed on a real install.
	pub verified: bool,
}

impl Default for SimTarget {
	fn default() -> Self {
		Self { id: String::new(), name: String::new(), pages: vec![], exes: vec![], titles: vec![], title_exact: false, verified: false }
	}
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetsFile {
	#[serde(rename = "_readme")]
	pub readme: Vec<String>,
	pub version: u32,
	/// Set to true after editing by hand so updates never overwrite the file.
	pub edited: bool,
	pub sims: Vec<SimTarget>,
}

impl Default for TargetsFile {
	fn default() -> Self {
		Self { readme: vec![], version: 0, edited: false, sims: vec![] }
	}
}

fn t(id: &str, name: &str, pages: &[&str], exes: &[&str], titles: &[&str]) -> SimTarget {
	SimTarget {
		id: id.to_owned(),
		name: name.to_owned(),
		pages: pages.iter().map(|s| s.to_string()).collect(),
		exes: exes.iter().map(|s| s.to_string()).collect(),
		titles: titles.iter().map(|s| s.to_string()).collect(),
		title_exact: false,
		verified: false,
	}
}

/// The shipped guesses. None of the exe names are confirmed from a live install
/// yet (only Sim Tuner's exact window title is), so all are `verified: false`.
pub fn default_targets() -> TargetsFile {
	let mut sim_tuner = t(
		"simtuner",
		"Sim Tuner",
		&["Sim Tuner", "Sim Tuner Range", "Sim Tuner Neon Links", "Sim Tuner Replay", "Sim Tuner Simulator", "Sim Tuner Device"],
		&[],
		&["Sim Tuner"],
	);
	sim_tuner.title_exact = true;
	TargetsFile {
		readme: vec![
			"Sim Deck: which window each sim page types into. Edit freely, then set \"edited\": true so updates leave this file alone.".to_owned(),
			"exes: process names from Task Manager > Details (case does not matter). titles: part of the window title, used when no exe matches.".to_owned(),
			"verified: false means the names are a guess. A link made with the Link to Sim key (sim-links.json) always wins over this file.".to_owned(),
		],
		version: TARGETS_VERSION,
		edited: false,
		sims: vec![
			t("gspro", "GSPro", &["GSPro", "GSPro 2"], &["GSPro.exe"], &["GSPro"]),
			t("pureplay", "PurePlay", &["PurePlay", "PurePlay 2"], &["PurePlay.exe", "Pureplay-Win64-Shipping.exe"], &["PurePlay"]),
			t("muni", "Muni Golf", &["Muni Golf"], &["MuniGolf.exe", "Muni Golf.exe"], &["Muni Golf", "MuniGolf"]),
			t("awesomegolf", "Awesome Golf", &["Awesome Golf"], &["AwesomeGolf.exe", "Awesome Golf.exe"], &["Awesome Golf", "AwesomeGolf"]),
			t("squaregolf", "Square Golf", &["Square Golf"], &["SquareGolf.exe", "Square Golf.exe"], &["Square Golf", "SquareGolf"]),
			t("proteeplay", "ProTee Play", &["ProTee Play", "ProTee Play 2"], &["ProTeePlay.exe", "ProTee Play.exe"], &["ProTee Play", "ProTeePlay"]),
			t("creativegolf", "Creative Golf", &["Creative Golf"], &["CreativeGolf.exe", "Creative Golf 3D.exe", "CreativeGolf3D.exe"], &["Creative Golf"]),
			t("fsxplay", "FSX Play", &["FSX Play", "FSX Play 2"], &["FSXPlay.exe", "FSX Play.exe"], &["FSX Play", "FSXPlay"]),
			t("infinitetees", "Infinite Tees", &["Infinite Tees"], &["InfiniteTees.exe", "Infinite Tees.exe"], &["Infinite Tees", "InfiniteTees"]),
			sim_tuner,
		],
	}
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SimLink {
	/// Process exe name (file name only), e.g. "GSPro.exe".
	pub exe: String,
	/// Window title when linked; a case-insensitive substring fallback.
	pub title: String,
	/// Unix seconds.
	pub linked_at: i64,
	/// "key", "settings" or "auto".
	pub source: String,
}

pub type Links = HashMap<String, SimLink>;

fn targets_path() -> PathBuf {
	config_dir().join(TARGETS_FILE)
}
fn links_path() -> PathBuf {
	config_dir().join(LINKS_FILE)
}

/// Decide what to do with the on-disk targets text. Returns the targets to use
/// and, when the file must be (re)written, the new contents.
pub fn reconcile_targets(existing: Option<&str>) -> (TargetsFile, Option<TargetsFile>) {
	let defaults = default_targets();
	match existing.map(serde_json::from_str::<TargetsFile>) {
		None => (defaults.clone(), Some(defaults)),
		Some(Err(error)) => {
			log::warn!("simfocus: {TARGETS_FILE} is not valid JSON ({error}); using built-in defaults until it is fixed");
			(defaults, None)
		}
		Some(Ok(file)) if !file.edited && file.version < TARGETS_VERSION => (defaults.clone(), Some(defaults)),
		Some(Ok(file)) => (file, None),
	}
}

pub fn load_targets() -> TargetsFile {
	let path = targets_path();
	let text = std::fs::read_to_string(&path).ok();
	let (targets, write) = reconcile_targets(text.as_deref());
	if let Some(file) = write
		&& let Ok(json) = serde_json::to_string_pretty(&file)
	{
		let _ = std::fs::create_dir_all(config_dir());
		if let Err(error) = std::fs::write(&path, json) {
			log::warn!("simfocus: could not write {TARGETS_FILE}: {error}");
		}
	}
	targets
}

static LINKS_LOCK: Mutex<()> = Mutex::new(());

pub fn load_links() -> Links {
	let _guard = LINKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	std::fs::read_to_string(links_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn update_links(f: impl FnOnce(&mut Links)) -> Result<Links, anyhow::Error> {
	let _guard = LINKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	let mut links: Links = std::fs::read_to_string(links_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
	f(&mut links);
	std::fs::create_dir_all(config_dir())?;
	let tmp = links_path().with_extension("json.tmp");
	std::fs::write(&tmp, serde_json::to_string_pretty(&links)?)?;
	std::fs::rename(&tmp, links_path())?;
	Ok(links)
}

/// The sim group a page belongs to: a built-in sim id, or "page:<name>" for
/// any other page (a link then applies to that page only).
pub fn group_for_profile<'a>(targets: &'a TargetsFile, profile: &str) -> (String, Option<&'a SimTarget>) {
	let wanted = profile.trim();
	let base = wanted.rsplit(['/', '\\']).next().unwrap_or(wanted);
	for sim in &targets.sims {
		if sim.pages.iter().any(|p| p.eq_ignore_ascii_case(base)) {
			return (sim.id.clone(), Some(sim));
		}
	}
	(format!("page:{base}"), None)
}

/// One top-level window, as seen by the lookup.
#[derive(Clone, Debug, PartialEq)]
pub struct WinInfo {
	pub hwnd: isize,
	pub pid: u32,
	/// File name only, e.g. "GSPro.exe" (empty if it couldn't be read).
	pub exe: String,
	pub title: String,
	pub minimized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchedBy {
	LinkedExe,
	LinkedTitle,
	BuiltinExe,
	BuiltinTitle,
}

pub fn never_a_sim(exe: &str) -> bool {
	NEVER_A_SIM.iter().any(|n| n.eq_ignore_ascii_case(exe))
}

fn title_contains(title: &str, needle: &str) -> bool {
	!needle.trim().is_empty() && title.to_lowercase().contains(&needle.trim().to_lowercase())
}

/// Pick the window a key on this group's page should type into. `windows` is
/// in Z order (front first), as EnumWindows returns them.
pub fn resolve<'w>(target: Option<&SimTarget>, link: Option<&SimLink>, windows: &'w [WinInfo]) -> Option<(&'w WinInfo, MatchedBy)> {
	if let Some(link) = link {
		if !link.exe.is_empty()
			&& let Some(w) = windows.iter().find(|w| w.exe.eq_ignore_ascii_case(&link.exe))
		{
			return Some((w, MatchedBy::LinkedExe));
		}
		if let Some(w) = windows.iter().find(|w| !never_a_sim(&w.exe) && title_contains(&w.title, &link.title)) {
			return Some((w, MatchedBy::LinkedTitle));
		}
	}
	let target = target?;
	for exe in &target.exes {
		if let Some(w) = windows.iter().find(|w| !exe.is_empty() && w.exe.eq_ignore_ascii_case(exe)) {
			return Some((w, MatchedBy::BuiltinExe));
		}
	}
	for title in &target.titles {
		let hit = if target.title_exact {
			windows.iter().find(|w| w.title == *title)
		} else {
			windows.iter().find(|w| !never_a_sim(&w.exe) && title_contains(&w.title, title))
		};
		if let Some(w) = hit {
			return Some((w, MatchedBy::BuiltinTitle));
		}
	}
	None
}

/// Does this foreground window look like the group's built-in sim? (auto-learn)
pub fn matches_builtin(target: &SimTarget, exe: &str, title: &str) -> bool {
	if exe.is_empty() || never_a_sim(exe) {
		return false;
	}
	if target.exes.iter().any(|e| e.eq_ignore_ascii_case(exe)) {
		return true;
	}
	if target.title_exact {
		return target.titles.iter().any(|t| t == title);
	}
	target.titles.iter().any(|t| title_contains(title, t))
}

/// Can this foreground window be captured as a link?
pub fn capturable(w: &WinInfo, own_pid: u32) -> bool {
	w.pid != own_pid && !w.exe.is_empty() && !w.title.trim().is_empty() && !never_a_sim_shell(&w.exe)
}

/// Shell windows that are never a sim even for an explicit link.
fn never_a_sim_shell(exe: &str) -> bool {
	["explorer.exe", "sim-deck.exe", "opendeck.exe", "searchhost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "lockapp.exe", "textinputhost.exe"]
		.iter()
		.any(|n| n.eq_ignore_ascii_case(exe))
}

/// A short title to keep as the fallback: drops a " - suffix" some games add
/// (e.g. "GSPro - Pebble Beach" → "GSPro").
pub fn title_hint(title: &str) -> String {
	let t = title.trim();
	let short = t.split(" - ").next().unwrap_or(t).trim();
	let short = if short.is_empty() { t } else { short };
	short.chars().take(80).collect()
}

pub fn now_secs() -> i64 {
	std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ---------------------------------------------------------------- Windows ---

#[cfg(windows)]
mod win {
	use super::WinInfo;
	use std::time::{Duration, Instant};
	use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
	use windows_sys::Win32::System::Threading::{
		AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
	};
	use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput};
	use windows_sys::Win32::UI::WindowsAndMessaging::{
		BringWindowToTop, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
		IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
	};

	pub fn own_pid() -> u32 {
		unsafe { GetCurrentProcessId() }
	}

	fn exe_of(pid: u32) -> String {
		unsafe {
			let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
			if h.is_null() {
				return String::new();
			}
			let mut buf = [0u16; 1024];
			let mut len = buf.len() as u32;
			let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
			CloseHandle(h);
			if ok == 0 {
				return String::new();
			}
			let path = String::from_utf16_lossy(&buf[..len as usize]);
			path.rsplit(['\\', '/']).next().unwrap_or("").to_owned()
		}
	}

	fn title_of(h: HWND) -> String {
		unsafe {
			let n = GetWindowTextLengthW(h);
			if n <= 0 {
				return String::new();
			}
			let mut buf = vec![0u16; n as usize + 1];
			let got = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
			String::from_utf16_lossy(&buf[..got.max(0) as usize])
		}
	}

	fn info(h: HWND) -> WinInfo {
		let mut pid = 0u32;
		unsafe { GetWindowThreadProcessId(h, &mut pid) };
		WinInfo { hwnd: h as isize, pid, exe: exe_of(pid), title: title_of(h), minimized: unsafe { IsIconic(h) } != 0 }
	}

	unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
		let out = unsafe { &mut *(lparam as *mut Vec<HWND>) };
		unsafe {
			if IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() && (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW) == 0 && GetWindowTextLengthW(h) > 0 {
				out.push(h);
			}
		}
		1
	}

	/// Visible, unowned, non-tool top-level windows with a title, front first.
	pub fn windows() -> Vec<WinInfo> {
		let mut hs: Vec<HWND> = Vec::new();
		unsafe { EnumWindows(Some(collect), &mut hs as *mut Vec<HWND> as LPARAM) };
		let me = own_pid();
		hs.into_iter().map(info).filter(|w| w.pid != me).collect()
	}

	pub fn foreground() -> Option<WinInfo> {
		let h = unsafe { GetForegroundWindow() };
		if h.is_null() { None } else { Some(info(h)) }
	}

	fn fg_matches(h: HWND, pid: u32) -> bool {
		let fg = unsafe { GetForegroundWindow() };
		if fg.is_null() {
			return false;
		}
		if fg == h {
			return true;
		}
		// A game may put a child/popup window of the same process in front.
		let mut fpid = 0u32;
		unsafe { GetWindowThreadProcessId(fg, &mut fpid) };
		fpid == pid
	}

	fn wait_foreground(h: HWND, pid: u32, d: Duration) -> bool {
		let deadline = Instant::now() + d;
		loop {
			if fg_matches(h, pid) {
				return true;
			}
			if Instant::now() >= deadline {
				return false;
			}
			std::thread::sleep(Duration::from_millis(15));
		}
	}

	/// VK_NONAME key-up: no visible effect, but makes Sim Deck the source of the
	/// last input, which Windows requires before SetForegroundWindow succeeds.
	/// Never an Alt tap (Alt+Enter / Alt+1..4 are sim shortcuts).
	fn noname_keyup() {
		let input = INPUT {
			r#type: INPUT_KEYBOARD,
			Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0xFC, wScan: 0, dwFlags: KEYEVENTF_KEYUP, time: 0, dwExtraInfo: 0 } },
		};
		unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
	}

	/// Bring the window forward. Returns whether it is confirmed in front after
	/// the settle delay. Blocking (up to ~0.5 s); call from a blocking thread.
	pub fn focus(hwnd: isize, pid: u32, settle: Duration) -> Result<bool, String> {
		let h = hwnd as HWND;
		if fg_matches(h, pid) {
			// Already in front: no delay at all.
			return Ok(false);
		}
		unsafe {
			if IsIconic(h) != 0 {
				ShowWindow(h, SW_RESTORE);
			}
			let fg = GetForegroundWindow();
			let fg_thread = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
			let me = GetCurrentThreadId();
			if fg_thread != 0 && fg_thread != me {
				AttachThreadInput(me, fg_thread, 1);
				BringWindowToTop(h);
				SetForegroundWindow(h);
				AttachThreadInput(me, fg_thread, 0);
			} else {
				BringWindowToTop(h);
				SetForegroundWindow(h);
			}
		}
		if !wait_foreground(h, pid, Duration::from_millis(150)) {
			noname_keyup();
			unsafe { SetForegroundWindow(h) };
			if !wait_foreground(h, pid, Duration::from_millis(250)) {
				return Err("Windows did not let Sim Deck bring the window to the front".to_owned());
			}
		}
		// Settle so the game routes keyboard input to its new focus, then confirm.
		std::thread::sleep(settle);
		if !fg_matches(h, pid) {
			return Err("the window lost the foreground right after focusing".to_owned());
		}
		Ok(true)
	}
}

#[cfg(not(windows))]
mod win {
	use super::WinInfo;
	use std::time::Duration;
	pub fn own_pid() -> u32 {
		std::process::id()
	}
	pub fn windows() -> Vec<WinInfo> {
		Vec::new()
	}
	pub fn foreground() -> Option<WinInfo> {
		None
	}
	pub fn focus(_hwnd: isize, _pid: u32, _settle: Duration) -> Result<bool, String> {
		Err("window focus is only supported on Windows".to_owned())
	}
}

pub const SETTLE: std::time::Duration = std::time::Duration::from_millis(60);

/// What a Simulate Input key-down should do after the focus step.
#[derive(Debug, PartialEq)]
pub enum KeyDecision {
	/// Send the key (sim in front, or this page isn't tied to a sim).
	Send,
	/// Show the key alert and type nothing.
	Skip(String),
}

/// Called before a Simulate Input key-down on `profile`.
pub async fn prepare_for_key(profile: &str) -> KeyDecision {
	if !crate::store::get_settings().value.autofocus_sim {
		return KeyDecision::Send;
	}
	let profile = profile.to_owned();
	tokio::task::spawn_blocking(move || prepare_blocking(&profile)).await.unwrap_or_else(|e| KeyDecision::Skip(format!("focus task failed: {e}")))
}

fn prepare_blocking(profile: &str) -> KeyDecision {
	let targets = load_targets();
	let (group, target) = group_for_profile(&targets, profile);
	let links = load_links();
	let link = links.get(&group);
	if target.is_none() && link.is_none() {
		// A page that isn't a known sim and was never linked: unchanged behaviour.
		return KeyDecision::Send;
	}
	let windows = win::windows();
	let Some((w, how)) = resolve(target, link, &windows) else {
		let what = match (link, target) {
			(Some(l), _) => format!("linked {} / \"{}\"", l.exe, l.title),
			(None, Some(t)) => format!("built-in guesses {:?} / {:?} (unverified)", t.exes, t.titles),
			_ => String::new(),
		};
		return KeyDecision::Skip(format!("no window for page \"{profile}\" ({what}); is the sim running?"));
	};
	match win::focus(w.hwnd, w.pid, SETTLE) {
		Ok(changed) => {
			if changed {
				log::info!("simfocus: focused {} \"{}\" for page \"{profile}\" ({how:?})", w.exe, w.title);
			}
			KeyDecision::Send
		}
		Err(error) => KeyDecision::Skip(format!("could not focus {} for page \"{profile}\": {error}", w.exe)),
	}
}

/// Flash the key's alert (same overlay the strip plugin uses).
pub fn show_alert(context: &ActionContext) {
	if let Some(app) = crate::APP_HANDLE.get()
		&& let Some(window) = tauri::Manager::get_webview_window(app, "main")
	{
		let _ = window.emit("show_alert", context);
	}
}

#[derive(Clone, Serialize)]
pub struct Toast {
	pub kind: &'static str,
	pub message: String,
}

pub fn toast(kind: &'static str, message: impl Into<String>) {
	let message = message.into();
	log::info!("toast: {message}");
	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = app.emit("simdeck_toast", Toast { kind, message });
	}
}

// --------------------------------------------------------------- linking ---

pub fn save_link(group: &str, w: &WinInfo, source: &str) -> Result<SimLink, anyhow::Error> {
	let link = SimLink { exe: w.exe.clone(), title: title_hint(&w.title), linked_at: now_secs(), source: source.to_owned() };
	let l = link.clone();
	let g = group.to_owned();
	update_links(move |links| {
		links.insert(g, l);
	})?;
	log::info!("simfocus: linked {group} to {} (\"{}\", {source})", link.exe, link.title);
	Ok(link)
}

pub fn unlink(group: &str) -> Result<bool, anyhow::Error> {
	let mut removed = false;
	update_links(|links| removed = links.remove(group).is_some())?;
	if removed {
		log::info!("simfocus: unlinked {group}");
	}
	Ok(removed)
}

/// Capture the current foreground window, if it can be a sim.
pub fn capture_foreground() -> Option<WinInfo> {
	win::foreground().filter(|w| capturable(w, win::own_pid()))
}

pub fn group_display_name(targets: &TargetsFile, group: &str) -> String {
	targets.sims.iter().find(|s| s.id == group).map(|s| s.name.clone()).unwrap_or_else(|| group.trim_start_matches("page:").to_owned())
}

// "Link to Sim" key: short press links (now, or after a 3 s countdown when no
// sim is in front); hold for 2 s or more to unlink.

static LINK_PRESSES: LazyLock<Mutex<HashMap<String, std::time::Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
pub const UNLINK_HOLD: std::time::Duration = std::time::Duration::from_secs(2);
pub const LINK_COUNTDOWN: u32 = 3;

pub fn link_key_down(context: &ActionContext) {
	LINK_PRESSES.lock().unwrap_or_else(|e| e.into_inner()).insert(context.to_string(), std::time::Instant::now());
}

pub fn link_key_up(context: ActionContext) {
	let Some(at) = LINK_PRESSES.lock().unwrap_or_else(|e| e.into_inner()).remove(&context.to_string()) else {
		return;
	};
	let held = at.elapsed();
	tokio::spawn(async move {
		if held >= UNLINK_HOLD {
			link_key_unlink(context).await;
		} else {
			link_key_link(context).await;
		}
	});
}

async fn set_key_title(context: &ActionContext, title: Option<String>) -> Option<String> {
	use crate::store::profiles::{acquire_locks_mut, get_instance_mut};
	let mut locks = acquire_locks_mut().await;
	let Ok(Some(instance)) = get_instance_mut(context, &mut locks).await else {
		return None;
	};
	let idx = (instance.current_state as usize).min(instance.states.len().saturating_sub(1));
	let state = instance.states.get_mut(idx)?;
	let previous = state.text.clone();
	state.text = title.unwrap_or_default();
	let ctx = instance.context.clone();
	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = crate::events::frontend::instances::update_state(app, ctx, &mut locks).await;
	}
	Some(previous)
}

/// Show `title` on the key for `secs`, then put back `restore` (or whatever
/// the key showed before).
async fn flash_title(context: &ActionContext, title: String, restore: Option<String>, secs: u64) {
	let before = set_key_title(context, Some(title)).await;
	tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
	set_key_title(context, restore.or(before)).await;
}

async fn link_key_link(context: ActionContext) {
	let targets = load_targets();
	let (group, _) = group_for_profile(&targets, &context.profile);
	let name = group_display_name(&targets, &group);
	let mut captured = tokio::task::spawn_blocking(capture_foreground).await.ok().flatten();
	// Title the key had before a countdown replaced it.
	let mut restore = None;
	if captured.is_none() {
		// No sim in front (Sim Deck or the desktop is): count down so the user
		// can click into the sim.
		for n in (1..=LINK_COUNTDOWN).rev() {
			let before = set_key_title(&context, Some(format!("Click sim\n{n}"))).await;
			if n == LINK_COUNTDOWN {
				restore = before;
			}
			tokio::time::sleep(std::time::Duration::from_secs(1)).await;
		}
		captured = tokio::task::spawn_blocking(capture_foreground).await.ok().flatten();
	}
	match captured {
		Some(w) => match save_link(&group, &w, "key") {
			Ok(link) => {
				toast("ok", format!("Linked {name} to {}. Sim Deck will bring it to the front before each command.", link.exe));
				flash_title(&context, format!("Linked\n{}", short_exe(&link.exe)), restore, 4).await;
			}
			Err(error) => {
				log::error!("simfocus: saving link failed: {error}");
				show_alert(&context);
				if restore.is_some() {
					set_key_title(&context, restore).await;
				}
			}
		},
		None => {
			toast("warn", format!("No sim window was in front, so {name} was not linked. Click into the sim, then press Link to Sim again."));
			show_alert(&context);
			flash_title(&context, "No sim\nfound".to_owned(), restore, 3).await;
		}
	}
}

async fn link_key_unlink(context: ActionContext) {
	let targets = load_targets();
	let (group, _) = group_for_profile(&targets, &context.profile);
	let name = group_display_name(&targets, &group);
	match unlink(&group) {
		Ok(true) => {
			toast("ok", format!("Unlinked {name}. Sim Deck will use its built-in guess until you link it again."));
			flash_title(&context, "Unlinked".to_owned(), None, 3).await;
		}
		Ok(false) => flash_title(&context, "Not\nlinked".to_owned(), None, 3).await,
		Err(error) => {
			log::error!("simfocus: unlink failed: {error}");
			show_alert(&context);
		}
	}
}

fn short_exe(exe: &str) -> String {
	let e = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
	if e.chars().count() > 10 { e.chars().take(9).collect::<String>() + "…" } else { e.to_owned() }
}

// ------------------------------------------------------------ auto-learn ---

static LAST_AUTO_SEEN: Mutex<String> = Mutex::new(String::new());

/// Called by the application watcher when the foreground window changes.
/// `selected_profiles` are the pages currently shown on the connected decks.
pub fn observe_foreground(exe: &str, title: &str, pid: u32, selected_profiles: &[String]) {
	if pid == win::own_pid() || exe.is_empty() || selected_profiles.is_empty() {
		return;
	}
	{
		let mut last = LAST_AUTO_SEEN.lock().unwrap_or_else(|e| e.into_inner());
		let key = format!("{exe}\u{1}{title}\u{1}{}", selected_profiles.join("\u{2}"));
		if *last == key {
			return;
		}
		*last = key;
	}
	let targets = load_targets();
	let links = load_links();
	for profile in selected_profiles {
		let (group, Some(target)) = group_for_profile(&targets, profile) else { continue };
		if links.contains_key(&group) || !matches_builtin(target, exe, title) {
			continue;
		}
		let w = WinInfo { hwnd: 0, pid, exe: exe.to_owned(), title: title.to_owned(), minimized: false };
		if let Ok(link) = save_link(&group, &w, "auto") {
			toast(
				"ok",
				format!("Sim Deck linked {} to {} automatically. If that's the wrong window, use Settings → Sim windows to relink.", target.name, link.exe),
			);
		}
		return;
	}
}

// -------------------------------------------------------------- commands ---

#[derive(Serialize)]
pub struct SimRow {
	pub group: String,
	pub name: String,
	pub pages: Vec<String>,
	pub link: Option<SimLink>,
	pub guess_exes: Vec<String>,
	pub guess_titles: Vec<String>,
	pub verified: bool,
	/// The window a key would type into right now, if the sim is running.
	pub found: Option<String>,
	pub found_by: Option<MatchedBy>,
}

#[tauri::command]
pub async fn sim_links_list() -> Vec<SimRow> {
	tokio::task::spawn_blocking(|| {
		let targets = load_targets();
		let links = load_links();
		let windows = win::windows();
		let mut rows: Vec<SimRow> = targets
			.sims
			.iter()
			.map(|s| {
				let link = links.get(&s.id).cloned();
				let found = resolve(Some(s), link.as_ref(), &windows);
				SimRow {
					group: s.id.clone(),
					name: s.name.clone(),
					pages: s.pages.clone(),
					link,
					guess_exes: s.exes.clone(),
					guess_titles: s.titles.clone(),
					verified: s.verified,
					found: found.map(|(w, _)| format!("{} — {}", w.exe, w.title)),
					found_by: found.map(|(_, m)| m),
				}
			})
			.collect();
		let mut extra: Vec<_> = links.iter().filter(|(g, _)| g.starts_with("page:")).collect();
		extra.sort_by(|a, b| a.0.cmp(b.0));
		for (g, l) in extra {
			let found = resolve(None, Some(l), &windows);
			rows.push(SimRow {
				group: g.clone(),
				name: g.trim_start_matches("page:").to_owned(),
				pages: vec![g.trim_start_matches("page:").to_owned()],
				link: Some(l.clone()),
				guess_exes: vec![],
				guess_titles: vec![],
				verified: false,
				found: found.map(|(w, _)| format!("{} — {}", w.exe, w.title)),
				found_by: found.map(|(_, m)| m),
			});
		}
		rows
	})
	.await
	.unwrap_or_default()
}

/// Settings → Sim windows → Link: wait `delay_secs` (the UI shows a countdown
/// while the user clicks into the sim), then capture the foreground window.
#[tauri::command]
pub async fn sim_link_capture(group: String, delay_secs: u64) -> Result<SimLink, crate::events::frontend::Error> {
	tokio::time::sleep(std::time::Duration::from_secs(delay_secs.min(15))).await;
	let captured = tokio::task::spawn_blocking(capture_foreground).await.ok().flatten();
	let Some(w) = captured else {
		return Err(anyhow::anyhow!("No sim window was in front. Click into the sim during the countdown and try again.").into());
	};
	Ok(save_link(&group, &w, "settings")?)
}

#[tauri::command]
pub async fn sim_unlink(group: String) -> Result<bool, crate::events::frontend::Error> {
	Ok(unlink(&group)?)
}

#[tauri::command]
pub async fn sim_targets_open() -> Result<(), crate::events::frontend::Error> {
	let _ = load_targets();
	open::that_detached(targets_path()).map_err(anyhow::Error::from)?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn w(hwnd: isize, exe: &str, title: &str) -> WinInfo {
		WinInfo { hwnd, pid: hwnd as u32, exe: exe.to_owned(), title: title.to_owned(), minimized: false }
	}

	fn gspro() -> SimTarget {
		default_targets().sims.into_iter().find(|s| s.id == "gspro").unwrap()
	}

	#[test]
	fn pages_map_to_groups() {
		let t = default_targets();
		assert_eq!(group_for_profile(&t, "GSPro 2").0, "gspro");
		assert_eq!(group_for_profile(&t, "gspro").0, "gspro");
		assert_eq!(group_for_profile(&t, "PurePlay 2").0, "pureplay");
		assert_eq!(group_for_profile(&t, "Sim Tuner Neon Links").0, "simtuner");
		assert_eq!(group_for_profile(&t, "FSX Play 2").0, "fsxplay");
		assert_eq!(group_for_profile(&t, "Golf Home"), ("page:Golf Home".to_owned(), None));
		assert_eq!(group_for_profile(&t, "My Page").0, "page:My Page");
		// Every bundled sim page belongs to a group.
		for p in ["Awesome Golf", "Creative Golf", "Infinite Tees", "Muni Golf", "ProTee Play", "ProTee Play 2", "Square Golf", "FSX Play", "GSPro", "PurePlay"] {
			assert!(group_for_profile(&t, p).1.is_some(), "{p}");
		}
		assert!(t.sims.iter().all(|s| !s.verified), "shipped guesses must be marked unverified");
	}

	#[test]
	fn lookup_order_link_exe_then_link_title_then_builtin() {
		let wins = vec![w(1, "chrome.exe", "GSPro keyboard shortcuts - Google Chrome"), w(2, "GSPro.exe", "GSPro"), w(3, "Custom.exe", "My GSPro Build")];
		let t = gspro();
		// Link by exe wins over the built-in guess.
		let link = SimLink { exe: "custom.EXE".into(), title: "nothing".into(), linked_at: 0, source: "key".into() };
		assert_eq!(resolve(Some(&t), Some(&link), &wins).map(|(w, m)| (w.hwnd, m)), Some((3, MatchedBy::LinkedExe)));
		// Linked exe not running: linked title fallback (browser excluded).
		let link = SimLink { exe: "Gone.exe".into(), title: "my gspro".into(), linked_at: 0, source: "key".into() };
		assert_eq!(resolve(Some(&t), Some(&link), &wins).map(|(w, m)| (w.hwnd, m)), Some((3, MatchedBy::LinkedTitle)));
		// No link: built-in exe guess.
		assert_eq!(resolve(Some(&t), None, &wins).map(|(w, m)| (w.hwnd, m)), Some((2, MatchedBy::BuiltinExe)));
		// Built-in title substring, never a browser tab.
		let wins2 = vec![w(1, "chrome.exe", "GSPro - Chrome"), w(5, "Game-Win64.exe", "GSPro v2")];
		assert_eq!(resolve(Some(&t), None, &wins2).map(|(w, m)| (w.hwnd, m)), Some((5, MatchedBy::BuiltinTitle)));
		let wins3 = vec![w(1, "chrome.exe", "GSPro - Chrome"), w(4, "explorer.exe", "GSPro folder")];
		assert_eq!(resolve(Some(&t), None, &wins3), None);
		// Nothing running.
		assert_eq!(resolve(Some(&t), None, &[]), None);
		// Unknown page with no link: nothing to resolve.
		assert_eq!(resolve(None, None, &wins), None);
	}

	#[test]
	fn sim_tuner_title_is_exact() {
		let st = default_targets().sims.into_iter().find(|s| s.id == "simtuner").unwrap();
		let wins = vec![w(1, "chrome.exe", "Sim Tuner shortcuts"), w(2, "chrome.exe", "Sim Tuner")];
		assert_eq!(resolve(Some(&st), None, &wins).map(|(w, _)| w.hwnd), Some(2));
		assert!(matches_builtin(&st, "Sim Tuner.exe", "Sim Tuner"));
		assert!(!matches_builtin(&st, "Sim Tuner.exe", "Sim Tuner Pro help"));
	}

	#[test]
	fn auto_learn_matching() {
		let t = gspro();
		assert!(matches_builtin(&t, "GSPro.exe", "anything"));
		assert!(matches_builtin(&t, "Unity.exe", "GSPro"));
		assert!(!matches_builtin(&t, "chrome.exe", "GSPro - Chrome"));
		assert!(!matches_builtin(&t, "", "GSPro"));
		assert!(!matches_builtin(&t, "Discord.exe", "gspro chat"));
	}

	#[test]
	fn capture_rules() {
		assert!(capturable(&w(1, "GSPro.exe", "GSPro"), 99));
		assert!(capturable(&w(1, "chrome.exe", "Sim Tuner"), 99), "an explicit link may be a browser app window");
		assert!(!capturable(&w(1, "explorer.exe", "Desktop"), 99));
		assert!(!capturable(&w(1, "sim-deck.exe", "Sim Deck"), 99));
		assert!(!capturable(&w(99, "GSPro.exe", "GSPro"), 99), "own process");
		assert!(!capturable(&w(1, "GSPro.exe", "  "), 99));
		assert_eq!(title_hint("GSPro - Pebble Beach"), "GSPro");
		assert_eq!(title_hint("Muni Golf"), "Muni Golf");
		assert_eq!(short_exe("GSPro.exe"), "GSPro");
		assert_eq!(short_exe("Pureplay-Win64-Shipping.exe"), "Pureplay-…");
	}

	#[test]
	fn targets_file_reconcile() {
		let (t, write) = reconcile_targets(None);
		assert_eq!(t.version, TARGETS_VERSION);
		assert!(write.is_some());
		let mut old = default_targets();
		old.version = 0;
		old.sims.truncate(1);
		let (t, write) = reconcile_targets(Some(&serde_json::to_string(&old).unwrap()));
		assert!(write.is_some() && t.sims.len() > 1, "unedited old file is refreshed");
		old.edited = true;
		let (t, write) = reconcile_targets(Some(&serde_json::to_string(&old).unwrap()));
		assert!(write.is_none() && t.sims.len() == 1, "edited file is kept");
		let (t, write) = reconcile_targets(Some("{ broken"));
		assert!(write.is_none() && t.sims.len() > 1, "broken file: defaults, file left for the user to fix");
		// Round trip with the readme key.
		let text = serde_json::to_string_pretty(&default_targets()).unwrap();
		assert!(text.contains("\"_readme\""));
		let back: TargetsFile = serde_json::from_str(&text).unwrap();
		assert_eq!(back.sims, default_targets().sims);
	}
}
