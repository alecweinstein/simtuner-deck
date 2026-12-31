//! Idle sleep and screensaver for the deck.
//!
//! A deck is idle when nobody has pressed one of its keys (or touched the Sim Deck window) for the
//! timeout chosen in Settings → Idle (Off, 1, 5, 10, 30 or 60 minutes; 10 by default). Live tiles
//! (camera replays, yardages, shot data) keep redrawing in the background but never count as
//! activity, so they cannot keep the deck lit.
//!
//! * Sleep (keys off): the backlight goes to 0 and every key is blanked.
//! * Photo slideshow: the user's photos fill the deck one at a time (see crate::idle_photos).
//! * Screensaver: the backlight drops to a low level and a dim Sim Deck tile drifts slowly
//!   across the keys with a fading glow behind it (one small step every few seconds, only the keys
//!   that change are redrawn, and the whole grid is repainted now and then).
//!
//! While a deck is idle, key images the page wants to draw are remembered (see crate::replug)
//! but not sent to the deck. The first key press only wakes the deck: both its key-down and the
//! matching key-up are swallowed, so the key's action does not run. Waking redraws the current
//! page from the remembered images (the latest replay frame included) and then restores the
//! brightness. An unplugged deck forgets its idle state; when it is plugged back in it registers
//! again awake and is redrawn by the normal replug path.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use dashmap::{DashMap, DashSet};

/// Timeouts offered in Settings → Idle, in minutes. 0 is Off.
pub const TIMEOUT_CHOICES: [u16; 6] = [0, 1, 5, 10, 30, 60];
/// Timeout used when settings.json has no idle settings yet.
pub const DEFAULT_TIMEOUT_MINUTES: u16 = 10;
/// Bumped when the idle settings were migrated; stored as settings.idle_settings_version.
pub const IDLE_SETTINGS_VERSION: u8 = 1;
/// Screensaver backlight ceiling (percent). The user's brightness is used when it is lower.
pub const SCREENSAVER_MAX_BRIGHTNESS: u8 = 15;
/// Time between screensaver steps.
pub const SCREENSAVER_STEP: Duration = Duration::from_secs(4);
/// Every this many steps the whole grid is repainted (covers any stray image).
pub const SCREENSAVER_FULL_REDRAW_EVERY: u64 = 15;

pub const MODE_SLEEP: &str = "sleep";
pub const MODE_SCREENSAVER: &str = "screensaver";
pub const MODE_PHOTOS: &str = "photos";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleMode {
	Sleep,
	Screensaver,
	Photos,
}

impl IdleMode {
	pub fn parse(value: &str) -> Self {
		let value = value.trim();
		if value.eq_ignore_ascii_case(MODE_SCREENSAVER) {
			IdleMode::Screensaver
		} else if value.eq_ignore_ascii_case(MODE_PHOTOS) {
			IdleMode::Photos
		} else {
			IdleMode::Sleep
		}
	}
	fn to_u8(self) -> u8 {
		match self {
			IdleMode::Sleep => 0,
			IdleMode::Screensaver => 1,
			IdleMode::Photos => 2,
		}
	}
	fn from_u8(value: u8) -> Self {
		match value {
			1 => IdleMode::Screensaver,
			2 => IdleMode::Photos,
			_ => IdleMode::Sleep,
		}
	}
}

/// Snap a stored timeout to the nearest offered choice (0 stays Off).
pub fn snap_timeout(minutes: u16) -> u16 {
	if minutes == 0 {
		return 0;
	}
	*TIMEOUT_CHOICES[1..].iter().min_by_key(|choice| ((**choice as i32 - minutes as i32).abs(), u16::MAX - **choice)).unwrap()
}

/// One-time migration of the idle settings in an existing settings.json. Returns true when the
/// settings changed and should be saved. Older builds stored sleep_timeout_minutes with 0 (Off)
/// as their default, which nobody could tell apart from a deliberate Off, so 0 becomes the new
/// 10-minute default; any other value the user typed is kept, snapped to the nearest choice.
/// Nothing else in the settings (or any page or layout) is touched.
pub fn migrate_idle_settings(settings: &mut crate::store::Settings) -> bool {
	if settings.idle_settings_version >= IDLE_SETTINGS_VERSION {
		return false;
	}
	settings.sleep_timeout_minutes = if settings.sleep_timeout_minutes == 0 { DEFAULT_TIMEOUT_MINUTES } else { snap_timeout(settings.sleep_timeout_minutes) };
	settings.idle_mode = match IdleMode::parse(&settings.idle_mode) {
		IdleMode::Sleep => MODE_SLEEP.to_owned(),
		IdleMode::Screensaver => MODE_SCREENSAVER.to_owned(),
		IdleMode::Photos => MODE_PHOTOS.to_owned(),
	};
	settings.idle_settings_version = IDLE_SETTINGS_VERSION;
	true
}

/// True when a deck whose last activity was at last has been idle for timeout_minutes.
pub fn is_idle(last: Instant, now: Instant, timeout_minutes: u16) -> bool {
	timeout_minutes != 0 && now.saturating_duration_since(last) >= Duration::from_secs(timeout_minutes as u64 * 60)
}

/// What a deck is showing while idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleState {
	Sleeping,
	Screensaver,
	Photos,
}

/// What to do with a key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressOutcome {
	/// Normal press: run the action.
	Pass,
	/// The press woke the deck from this state: redraw it and swallow the event.
	Wake(IdleState),
	/// The release of the press that woke the deck: swallow it.
	Swallow,
}

/// Idle bookkeeping with no device I/O, so it can be unit tested.
#[derive(Default)]
pub struct IdleCore {
	last_activity: DashMap<String, Instant>,
	idle: DashMap<String, (IdleState, u64)>,
	wake_presses: DashSet<(String, u8)>,
	generation: AtomicU64,
}

impl IdleCore {
	pub fn touch(&self, device: &str, now: Instant) {
		self.last_activity.insert(device.to_owned(), now);
	}

	pub fn idle_state(&self, device: &str) -> Option<(IdleState, u64)> {
		self.idle.get(device).map(|entry| *entry.value())
	}

	pub fn is_idle(&self, device: &str) -> bool {
		self.idle.contains_key(device)
	}

	pub fn idle_devices(&self) -> Vec<String> {
		self.idle.iter().map(|entry| entry.key().clone()).collect()
	}

	/// Mark a deck idle. Returns the new generation, or None if it was already in that state.
	pub fn begin_idle(&self, device: &str, state: IdleState) -> Option<u64> {
		if self.idle_state(device).map(|(s, _)| s) == Some(state) {
			return None;
		}
		let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
		self.idle.insert(device.to_owned(), (state, generation));
		Some(generation)
	}

	/// Mark a deck awake. Returns the state it was in, if it was idle.
	pub fn end_idle(&self, device: &str) -> Option<IdleState> {
		self.idle.remove(device).map(|(_, (state, _))| state)
	}

	/// Decks that have passed the timeout and are not idle yet.
	pub fn due_for_idle(&self, now: Instant, timeout_minutes: u16) -> Vec<String> {
		if timeout_minutes == 0 {
			return vec![];
		}
		let mut due: Vec<String> = self
			.last_activity
			.iter()
			.filter(|entry| is_idle(*entry.value(), now, timeout_minutes) && !self.idle.contains_key(entry.key()))
			.map(|entry| entry.key().clone())
			.collect();
		due.sort();
		due
	}

	/// A key (or dial / touch) went down or up on a deck.
	pub fn press(&self, device: &str, position: u8, down: bool, now: Instant) -> PressOutcome {
		self.touch(device, now);
		let key = (device.to_owned(), position);
		if down {
			match self.end_idle(device) {
				Some(state) => {
					self.wake_presses.insert(key);
					PressOutcome::Wake(state)
				}
				None => PressOutcome::Pass,
			}
		} else {
			let was_wake_press = self.wake_presses.remove(&key).is_some();
			match self.end_idle(device) {
				// A key held down through the timeout and released while idle: wake, run nothing.
				Some(state) => PressOutcome::Wake(state),
				None if was_wake_press => PressOutcome::Swallow,
				None => PressOutcome::Pass,
			}
		}
	}

	/// The deck was unplugged: forget everything about it.
	pub fn forget(&self, device: &str) {
		self.last_activity.remove(device);
		self.idle.remove(device);
		self.wake_presses.retain(|(d, _)| d != device);
	}
}

static CORE: LazyLock<IdleCore> = LazyLock::new(IdleCore::default);

static SLEEP_TIMEOUT_MINUTES: AtomicU16 = AtomicU16::new(DEFAULT_TIMEOUT_MINUTES);
static IDLE_MODE: AtomicU8 = AtomicU8::new(0);
static BRIGHTNESS: AtomicU8 = AtomicU8::new(50);

static SLEEP_WHEN_COMPUTER_LOCKED: AtomicBool = AtomicBool::new(false);
static COMPUTER_LOCKED: AtomicBool = AtomicBool::new(false);

/// Serialises screen changes per deck (screensaver frames vs. waking).
static SCREEN_LOCKS: LazyLock<DashMap<String, Arc<tokio::sync::Mutex<()>>>> = LazyLock::new(DashMap::new);

pub(crate) fn screen_lock(device: &str) -> Arc<tokio::sync::Mutex<()>> {
	SCREEN_LOCKS.entry(device.to_owned()).or_default().clone()
}

/// True while the deck is still in this idle period (an animation loop keeps going only while so).
pub fn still_idle(device: &str, state: IdleState, generation: u64) -> bool {
	CORE.idle_state(device) == Some((state, generation)) && crate::shared::DEVICES.contains_key(device)
}

fn locked_out() -> bool {
	SLEEP_WHEN_COMPUTER_LOCKED.load(Ordering::Relaxed) && COMPUTER_LOCKED.load(Ordering::Relaxed)
}

/// True while the deck is asleep or showing the screensaver.
pub fn is_device_sleeping(device: &str) -> bool {
	CORE.is_idle(device)
}

/// True when the page must not draw on the deck right now (images are only remembered).
pub fn screen_suppressed(device: &str) -> bool {
	CORE.is_idle(device)
}

pub fn screensaver_brightness(user: u8) -> u8 {
	user.min(SCREENSAVER_MAX_BRIGHTNESS)
}

pub fn init_device_sleep() {
	let settings = crate::store::get_settings().value;
	SLEEP_TIMEOUT_MINUTES.store(settings.sleep_timeout_minutes, Ordering::Relaxed);
	SLEEP_WHEN_COMPUTER_LOCKED.store(settings.sleep_when_computer_locked, Ordering::Relaxed);
	IDLE_MODE.store(IdleMode::parse(&settings.idle_mode).to_u8(), Ordering::Relaxed);
	BRIGHTNESS.store(settings.brightness, Ordering::Relaxed);
	crate::idle_photos::apply_settings(&settings);
	log::info!("Idle: after {} minute(s) (0 = off), mode {}", settings.sleep_timeout_minutes, settings.idle_mode);

	tokio::spawn(async {
		loop {
			if let Err(error) = idle_due_devices().await {
				log::warn!("Failed to update sleeping devices: {error}");
			}
			tokio::time::sleep(Duration::from_secs(2)).await;
		}
	});
}

/// Settings changed in the window.
pub async fn apply_settings(settings: &crate::store::Settings) -> Result<(), anyhow::Error> {
	BRIGHTNESS.store(settings.brightness, Ordering::Relaxed);
	crate::idle_photos::apply_settings(settings);
	let mode = IdleMode::parse(&settings.idle_mode);
	let old_mode = IdleMode::from_u8(IDLE_MODE.swap(mode.to_u8(), Ordering::Relaxed));
	update_sleep_timeout_minutes(settings.sleep_timeout_minutes).await?;
	if old_mode != mode && !locked_out() {
		wake_all().await;
	}
	update_sleep_when_computer_locked(settings.sleep_when_computer_locked).await
}

pub async fn update_sleep_timeout_minutes(minutes: u16) -> Result<(), anyhow::Error> {
	SLEEP_TIMEOUT_MINUTES.store(minutes, Ordering::Relaxed);
	if minutes == 0 && !locked_out() {
		wake_all().await;
	}
	Ok(())
}

async fn wake_all() {
	let now = Instant::now();
	for device in CORE.idle_devices() {
		CORE.touch(&device, now);
		if let Err(error) = wake_device(&device).await {
			log::warn!("Failed to wake {device}: {error}");
		}
	}
}

/// Activity in the Sim Deck window (focus, click, key): every deck counts as used and wakes.
pub async fn note_window_activity() {
	if locked_out() {
		return;
	}
	let now = Instant::now();
	for device in crate::shared::DEVICES.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>() {
		CORE.touch(&device, now);
	}
	wake_all().await;
}

/// Kept for dials and touch strips: note activity, returns true when the event must be swallowed.
pub async fn note_activity(device: &str) -> Result<bool, anyhow::Error> {
	if locked_out() {
		return Ok(true);
	}
	CORE.touch(device, Instant::now());
	wake_device(device).await
}

/// Key down / key up gate. Returns true when the event must not reach the key's action.
pub async fn key_event(device: &str, position: u8, down: bool) -> bool {
	if locked_out() {
		return true;
	}
	match CORE.press(device, position, down, Instant::now()) {
		PressOutcome::Pass => false,
		PressOutcome::Swallow => true,
		PressOutcome::Wake(state) => {
			log::info!("Device {device} woken by key {position} ({state:?}); the press is not sent to the action");
			if let Err(error) = restore_screen(device).await {
				log::warn!("Failed to redraw {device} after waking: {error}");
			}
			true
		}
	}
}

pub fn deregister_device(device: &str) {
	CORE.forget(device);
	SCREEN_LOCKS.remove(device);
}

/// Put a deck to sleep (keys off) now.
pub async fn sleep_device(device: String) -> Result<(), anyhow::Error> {
	enter_idle(&device, IdleMode::Sleep).await
}

async fn enter_idle(device: &str, mode: IdleMode) -> Result<(), anyhow::Error> {
	crate::events::outbound::keypad::release_device(device).await;
	let state = match mode {
		IdleMode::Sleep => IdleState::Sleeping,
		IdleMode::Screensaver => IdleState::Screensaver,
		IdleMode::Photos => IdleState::Photos,
	};
	let Some(generation) = CORE.begin_idle(device, state) else { return Ok(()) };
	let lock = screen_lock(device);
	let _guard = lock.lock().await;
	match mode {
		IdleMode::Sleep => {
			log::info!("Device {device} sleeping (keys off)");
			crate::events::outbound::devices::set_device_brightness_unchecked(device, 0).await?;
			crate::events::outbound::devices::clear_screen_unchecked(device.to_owned()).await?;
		}
		IdleMode::Screensaver => {
			let brightness = screensaver_brightness(BRIGHTNESS.load(Ordering::Relaxed));
			log::info!("Device {device} screensaver on (brightness {brightness})");
			crate::events::outbound::devices::set_device_brightness_unchecked(device, brightness).await?;
			crate::events::outbound::devices::clear_screen_unchecked(device.to_owned()).await?;
			tokio::spawn(run_screensaver(device.to_owned(), generation, IdleState::Screensaver));
		}
		IdleMode::Photos => {
			let brightness = crate::idle_photos::photo_brightness(BRIGHTNESS.load(Ordering::Relaxed));
			log::info!("Device {device} photo slideshow on (brightness {brightness})");
			crate::events::outbound::devices::set_device_brightness_unchecked(device, brightness).await?;
			crate::events::outbound::devices::clear_screen_unchecked(device.to_owned()).await?;
			tokio::spawn(crate::idle_photos::run_slideshow(device.to_owned(), generation));
		}
	}
	Ok(())
}

async fn idle_due_devices() -> Result<(), anyhow::Error> {
	let timeout = SLEEP_TIMEOUT_MINUTES.load(Ordering::Relaxed);
	let mode = IdleMode::from_u8(IDLE_MODE.load(Ordering::Relaxed));
	for device in CORE.due_for_idle(Instant::now(), timeout) {
		if !crate::shared::DEVICES.contains_key(&device) || crate::device_test::screen_is_owned(&device) {
			continue;
		}
		enter_idle(&device, mode).await?;
	}
	Ok(())
}

/// Wake a deck if it is idle. Returns true if it was.
pub async fn wake_device(device: &str) -> Result<bool, anyhow::Error> {
	if let Some(state) = CORE.end_idle(device) {
		log::info!("Device {device} waking ({state:?})");
		restore_screen(device).await?;
		return Ok(true);
	}
	Ok(false)
}

/// Redraw the current page from the remembered key images, then restore the brightness.
async fn restore_screen(device: &str) -> Result<(), anyhow::Error> {
	let lock = screen_lock(device);
	let _guard = lock.lock().await;
	let info = crate::shared::DEVICES.get(device).map(|entry| entry.value().clone());
	// Device Test draws its own images; leave them alone.
	if let Some(info) = info.filter(|_| !crate::device_test::screen_is_owned(device)) {
		let profile = crate::store::profiles::DEVICE_STORES.write().await.get_selected_profile(device)?;
		let remembered = crate::replug::IMAGES.images_for(device, &profile);
		let key_count = info.rows as u16 * info.columns as u16;
		for position in 0..key_count.min(u8::MAX as u16) as u8 {
			if !remembered.iter().any(|(c, _)| c.controller == "Keypad" && c.position == position) {
				let context = crate::shared::Context {
					device: device.to_owned(),
					profile: profile.clone(),
					controller: "Keypad".to_owned(),
					position,
				};
				let _ = crate::events::outbound::devices::update_image_unchecked(context, None).await;
			}
		}
		for (context, _) in remembered {
			// Read again right before sending, so a tile that updated meanwhile shows its newest image.
			let image = crate::replug::IMAGES.image_at(&context);
			let _ = crate::events::outbound::devices::update_image_unchecked(context, image).await;
		}
	}
	crate::events::outbound::devices::set_device_brightness_unchecked(device, BRIGHTNESS.load(Ordering::Relaxed)).await?;
	Ok(())
}

pub async fn update_sleep_when_computer_locked(enabled: bool) -> Result<(), anyhow::Error> {
	let was = SLEEP_WHEN_COMPUTER_LOCKED.swap(enabled, Ordering::Relaxed);
	if enabled && !was && COMPUTER_LOCKED.load(Ordering::Relaxed) {
		sleep_for_computer_lock().await?;
	} else if !enabled && was && COMPUTER_LOCKED.load(Ordering::Relaxed) {
		wake_all().await;
	}
	Ok(())
}

pub async fn sleep_for_computer_lock() -> Result<(), anyhow::Error> {
	COMPUTER_LOCKED.store(true, Ordering::Relaxed);
	crate::events::outbound::keypad::release_all().await;
	if !SLEEP_WHEN_COMPUTER_LOCKED.load(Ordering::Relaxed) {
		return Ok(());
	}
	let device_ids = crate::shared::DEVICES.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>();
	for device in device_ids {
		// Locking always turns the keys off, whatever the idle mode.
		CORE.end_idle(&device);
		enter_idle(&device, IdleMode::Sleep).await?;
	}
	Ok(())
}

pub async fn wake_from_computer_lock() -> Result<(), anyhow::Error> {
	let was_locked_out = locked_out();
	COMPUTER_LOCKED.store(false, Ordering::Relaxed);
	if was_locked_out {
		wake_all().await;
	}
	Ok(())
}

pub async fn apply_initial_device_sleep(device: &str) -> Result<(), anyhow::Error> {
	CORE.touch(device, Instant::now());
	if locked_out() {
		enter_idle(device, IdleMode::Sleep).await?;
	}
	Ok(())
}

// ---------------------------------------------------------------- screensaver

/// What one key shows in a screensaver frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaverTile {
	Off,
	GlowFaint,
	GlowSoft,
	Logo,
}

const LOGO_JPEG: &[u8] = include_bytes!("../assets/screensaver/logo.jpg");
const GLOW_SOFT_JPEG: &[u8] = include_bytes!("../assets/screensaver/glow2.jpg");
const GLOW_FAINT_JPEG: &[u8] = include_bytes!("../assets/screensaver/glow1.jpg");

fn data_uri(bytes: &[u8]) -> String {
	use base64::Engine;
	format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

static TILE_URIS: LazyLock<[Option<String>; 4]> = LazyLock::new(|| [None, Some(data_uri(GLOW_FAINT_JPEG)), Some(data_uri(GLOW_SOFT_JPEG)), Some(data_uri(LOGO_JPEG))]);

fn tile_image(tile: SaverTile) -> Option<String> {
	TILE_URIS[tile as usize].clone()
}

/// The drifting Sim Deck tile: a slow random walk over the grid that never stays on a key for more
/// than one step and never steps straight back, with a two-key fading trail.
pub struct Drift {
	rows: u8,
	columns: u8,
	seed: u64,
	trail: Vec<u8>,
}

impl Drift {
	pub fn new(rows: u8, columns: u8, seed: u64) -> Self {
		let rows = rows.max(1);
		let columns = columns.max(1);
		let start = (seed % (rows as u64 * columns as u64)) as u8;
		Self { rows, columns, seed: seed | 1, trail: vec![start] }
	}

	fn next_random(&mut self) -> u64 {
		// xorshift64
		let mut x = self.seed;
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		self.seed = x;
		x
	}

	pub fn head(&self) -> u8 {
		self.trail[0]
	}

	/// Move one step.
	pub fn step(&mut self) {
		let head = self.head() as i16;
		let (r, c) = (head / self.columns as i16, head % self.columns as i16);
		let previous = self.trail.get(1).copied();
		let mut options = vec![];
		for dr in -1..=1i16 {
			for dc in -1..=1i16 {
				if dr == 0 && dc == 0 {
					continue;
				}
				let (nr, nc) = (r + dr, c + dc);
				if nr < 0 || nc < 0 || nr >= self.rows as i16 || nc >= self.columns as i16 {
					continue;
				}
				let next = (nr * self.columns as i16 + nc) as u8;
				if Some(next) != previous {
					options.push(next);
				}
			}
		}
		if options.is_empty() {
			options.extend(previous);
		}
		if options.is_empty() {
			return; // a 1x1 grid
		}
		let pick = options[(self.next_random() % options.len() as u64) as usize];
		self.trail.insert(0, pick);
		self.trail.truncate(3);
	}

	/// The tile for every key position.
	pub fn frame(&self) -> Vec<SaverTile> {
		let mut tiles = vec![SaverTile::Off; self.rows as usize * self.columns as usize];
		for (age, position) in self.trail.iter().enumerate().rev() {
			tiles[*position as usize] = match age {
				0 => SaverTile::Logo,
				1 => SaverTile::GlowSoft,
				_ => SaverTile::GlowFaint,
			};
		}
		tiles
	}
}

pub(crate) async fn run_screensaver(device: String, generation: u64, state: IdleState) {
	let Some(info) = crate::shared::DEVICES.get(&device).map(|entry| entry.value().clone()) else { return };
	let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
	let seed = generation.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ nanos;
	let mut drift = Drift::new(info.rows, info.columns, seed);
	let mut shown: Vec<Option<SaverTile>> = vec![None; info.rows as usize * info.columns as usize];
	let mut step: u64 = 0;
	loop {
		{
			let lock = screen_lock(&device);
			let _guard = lock.lock().await;
			if !still_idle(&device, state, generation) {
				return;
			}
			let full = step % SCREENSAVER_FULL_REDRAW_EVERY == 0;
			for (position, tile) in drift.frame().into_iter().enumerate() {
				if !full && shown[position] == Some(tile) {
					continue;
				}
				let context = crate::shared::Context {
					device: device.clone(),
					profile: String::new(),
					controller: "Keypad".to_owned(),
					position: position as u8,
				};
				if crate::events::outbound::devices::update_image_unchecked(context, tile_image(tile)).await.is_ok() {
					shown[position] = Some(tile);
				}
			}
		}
		tokio::time::sleep(SCREENSAVER_STEP).await;
		drift.step();
		step += 1;
	}
}

#[cfg(test)]
#[path = "device_sleep_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn mark_idle_for_test(device: &str) {
	CORE.begin_idle(device, IdleState::Sleeping);
}
