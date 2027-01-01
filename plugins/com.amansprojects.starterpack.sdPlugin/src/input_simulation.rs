use std::sync::{LazyLock, MutexGuard};
use std::time::{Duration, Instant};

use openaction::*;

use enigo::{
	Button, Direction, Enigo, Key, Settings,
	agent::{Agent, Token},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value::Null, json};
use tokio::sync::Mutex;

static ENIGO: LazyLock<Mutex<Option<Enigo>>> = LazyLock::new(|| Mutex::new(Option::None));
static TRACKER: LazyLock<std::sync::Mutex<Tracker>> =
	LazyLock::new(|| std::sync::Mutex::new(Tracker::new(MAX_HOLD)));
static WATCHDOG: std::sync::Once = std::sync::Once::new();

/// Longest continuous simulated hold. Long enough for a full aim sweep.
const MAX_HOLD: Duration = Duration::from_secs(10);
const RELEASE_ATTEMPTS: usize = 3;

fn tracker() -> MutexGuard<'static, Tracker> {
	TRACKER.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldInput {
	Key(Key),
	Raw(u16),
	Button(Button),
}

impl HeldInput {
	fn release(self) -> Token {
		match self {
			Self::Key(k) => Token::Key(k, Direction::Release),
			Self::Raw(k) => Token::Raw(k, Direction::Release),
			Self::Button(b) => Token::Button(b, Direction::Release),
		}
	}
}

fn classify(token: &Token) -> Option<(HeldInput, Direction)> {
	match token {
		Token::Key(k, d) => Some((HeldInput::Key(*k), *d)),
		Token::Raw(k, d) => Some((HeldInput::Raw(*k), *d)),
		Token::Button(b, d) => Some((HeldInput::Button(*b), *d)),
		_ => None,
	}
}

#[derive(Clone, Debug)]
struct Hold {
	input: HeldInput,
	owner: Option<String>,
	since: Instant,
}

struct Tracker {
	held: Vec<Hold>,
	/// Owners whose hold was ended by the watchdog; their late release is ignored.
	expired: Vec<String>,
	max_hold: Duration,
	retry_delay: Duration,
}

impl Tracker {
	fn new(max_hold: Duration) -> Self {
		Self {
			held: Vec::new(),
			expired: Vec::new(),
			max_hold,
			retry_delay: Duration::from_millis(20),
		}
	}

	fn send_release<F>(&self, input: HeldInput, exec: &mut F) -> Result<(), anyhow::Error>
	where
		F: FnMut(&Token) -> Result<(), anyhow::Error>,
	{
		let token = input.release();
		let mut attempt = 1;
		loop {
			match exec(&token) {
				Ok(()) => return Ok(()),
				Err(error) => {
					log::error!(
						"Failed to release simulated input {input:?} (attempt {attempt}/{RELEASE_ATTEMPTS}): {error}"
					);
					if attempt >= RELEASE_ATTEMPTS {
						return Err(error);
					}
					attempt += 1;
					std::thread::sleep(self.retry_delay);
				}
			}
		}
	}

	fn record(&mut self, input: HeldInput, owner: Option<&str>, now: Instant) {
		// Keep the earliest time if this input is already down, so repeated
		// presses cannot extend a continuous hold indefinitely.
		let since = self
			.held
			.iter()
			.filter(|h| h.input == input)
			.map(|h| h.since)
			.min()
			.unwrap_or(now);
		if !self
			.held
			.iter()
			.any(|h| h.input == input && h.owner.as_deref() == owner)
		{
			self.held.push(Hold {
				input,
				owner: owner.map(str::to_owned),
				since,
			});
		}
	}

	fn execute<F>(
		&mut self,
		tokens: &[Token],
		owner: Option<&str>,
		phase: Phase,
		now: Instant,
		exec: &mut F,
	) -> Result<(), anyhow::Error>
	where
		F: FnMut(&Token) -> Result<(), anyhow::Error>,
	{
		if let Some(owner) = owner {
			if phase == Phase::Up {
				if let Some(i) = self.expired.iter().position(|o| o == owner) {
					self.expired.remove(i);
					// If the watchdog could not release something, try again now.
					let remaining: Vec<HeldInput> = self
						.held
						.iter()
						.filter(|h| h.owner.as_deref() == Some(owner))
						.map(|h| h.input)
						.collect();
					if remaining.is_empty() {
						return Ok(());
					}
				}
			} else if phase == Phase::Down {
				self.expired.retain(|o| o != owner);
			}
		}

		let mut first_error: Option<anyhow::Error> = None;
		for token in tokens {
			let info = classify(token);
			match info {
				Some((input, Direction::Release)) => {
					let others = self
						.held
						.iter()
						.any(|h| h.input == input && owner.is_some() && h.owner.is_some() && h.owner.as_deref() != owner);
					let mine = self
						.held
						.iter()
						.any(|h| h.input == input && h.owner.as_deref() == owner);
					if others && mine {
						// Another control still holds the same input.
						self.held
							.retain(|h| !(h.input == input && h.owner.as_deref() == owner));
						continue;
					}
					match self.send_release(input, exec) {
						Ok(()) => self.held.retain(|h| h.input != input),
						Err(error) => {
							self.record(input, owner, now);
							if first_error.is_none() {
								first_error = Some(error);
							}
						}
					}
				}
				_ => {
					if let Some((input, Direction::Press)) = info {
						// Record before sending: a failed call may still have injected input.
						self.record(input, owner, now);
					}
					if let Err(error) = exec(token) {
						log::error!("Failed to simulate input {token:?}: {error}");
						if let Some((input, Direction::Click)) = info {
							if self.send_release(input, exec).is_err() {
								self.record(input, owner, now);
							}
						}
						// Undo presses made by this sequence so a partial macro cannot
						// leave a modifier or key held down.
						for previous in tokens {
							if let Some((input, Direction::Press)) = classify(previous) {
								if self
									.held
									.iter()
									.any(|h| h.input == input && h.owner.as_deref() == owner)
								{
									let shared = self.held.iter().any(|h| {
										h.input == input && h.owner.as_deref() != owner
									});
									if shared || self.send_release(input, exec).is_ok() {
										self.held.retain(|h| {
											!(h.input == input && h.owner.as_deref() == owner)
										});
									}
								}
							}
						}
						return Err(error);
					}
				}
			}
		}
		match first_error {
			Some(error) => Err(error),
			None => Ok(()),
		}
	}

	/// Release tracked inputs matching the predicate. Failed releases stay tracked.
	fn release_where<F, P>(&mut self, mut predicate: P, mark_expired: bool, exec: &mut F) -> Result<(), anyhow::Error>
	where
		F: FnMut(&Token) -> Result<(), anyhow::Error>,
		P: FnMut(&Hold) -> bool,
	{
		let targets: Vec<Hold> = self
			.held
			.iter()
			.filter(|h| predicate(h))
			.cloned()
			.rev()
			.collect();
		let mut first_error = None;
		for hold in targets {
			// An earlier iteration may already have released this input.
			if !self
				.held
				.iter()
				.any(|h| h.input == hold.input && h.owner == hold.owner)
			{
				continue;
			}
			let remaining_other = self.held.iter().any(|h| {
				h.input == hold.input && h.owner != hold.owner && !predicate(h)
			});
			let result = if remaining_other {
				Ok(())
			} else {
				self.send_release(hold.input, exec)
			};
			match result {
				Ok(()) => {
					self.held
						.retain(|h| !(h.input == hold.input && h.owner == hold.owner));
					if mark_expired && let Some(owner) = hold.owner {
						if !self.expired.contains(&owner) {
							self.expired.push(owner);
						}
					}
				}
				Err(error) => {
					if first_error.is_none() {
						first_error = Some(error);
					}
				}
			}
		}
		match first_error {
			Some(error) => Err(error),
			None => Ok(()),
		}
	}

	fn expire<F>(&mut self, now: Instant, exec: &mut F) -> Result<(), anyhow::Error>
	where
		F: FnMut(&Token) -> Result<(), anyhow::Error>,
	{
		let max = self.max_hold;
		self.release_where(
			|h| now.saturating_duration_since(h.since) >= max,
			true,
			exec,
		)
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
	Down,
	Up,
	Other,
	ReleaseOwner,
	ReleaseDevice,
	Expire,
}

async fn execute_input(value: Option<String>) -> Result<(), anyhow::Error> {
	run_input(value, None, Phase::Other).await
}

async fn run_input(
	value: Option<String>,
	owner: Option<String>,
	phase: Phase,
) -> Result<(), anyhow::Error> {
	let cleanup = matches!(
		phase,
		Phase::ReleaseOwner | Phase::ReleaseDevice | Phase::Expire
	);
	let tokens: Vec<Token> = if cleanup {
		Vec::new()
	} else {
		let Some(value) = value else {
			return Ok(());
		};
		if value.trim().is_empty() {
			if phase == Phase::Up {
				if let Some(owner) = owner.as_ref() {
					// Still release anything this control pressed.
					if !tracker().held.iter().any(|h| h.owner.as_ref() == Some(owner)) {
						tracker().expired.retain(|o| o != owner);
						return Ok(());
					}
					return Box::pin(run_input(None, Some(owner.clone()), Phase::ReleaseOwner)).await;
				}
			}
			return Ok(());
		}
		ron::from_str(&value)?
	};

	let mut enigo_guard = ENIGO.lock().await;
	if cleanup {
		let t = tracker();
		if t.held.is_empty() {
			return Ok(());
		}
	}
	#[cfg(target_os = "linux")]
	let runtime_handle = tokio::runtime::Handle::current();
	let result = std::thread::spawn(move || -> Result<(), anyhow::Error> {
		if enigo_guard.is_none() {
			#[cfg(target_os = "linux")]
			{
				let mut settings = crate::current_settings().write().unwrap();

				let enigo = Enigo::new(&Settings {
					restore_token: settings.enigo_restore_token.clone(),
					..Default::default()
				})?;

				if let Some(token) = enigo.restore_token() {
					settings.enigo_restore_token = Some(token);
					runtime_handle.spawn(set_global_settings(settings.clone()));
				}

				enigo_guard.replace(enigo);
			}

			#[cfg(not(target_os = "linux"))]
			{
				enigo_guard.replace(Enigo::new(&Settings::default())?);
			}
		}
		let enigo = enigo_guard
			.as_mut()
			.ok_or_else(|| anyhow::anyhow!("Input simulation is not available"))?;
		let mut t = tracker();
		let mut exec = |token: &Token| enigo.execute(token).map_err(anyhow::Error::from);
		match phase {
			Phase::Expire => t.expire(Instant::now(), &mut exec),
			Phase::ReleaseOwner => {
				let owner = owner.as_deref();
				t.release_where(|h| h.owner.as_deref() == owner, false, &mut exec)
			}
			Phase::ReleaseDevice => {
				let prefix = format!("{}.", owner.as_deref().unwrap_or(""));
				t.release_where(
					|h| h.owner.as_ref().is_some_and(|o| o.starts_with(&prefix)),
					false,
					&mut exec,
				)
			}
			_ => t.execute(&tokens, owner.as_deref(), phase, Instant::now(), &mut exec),
		}
	})
	.join();

	let result = match result {
		Ok(result) => result,
		Err(_) => {
			log::error!("Input simulation worker panicked");
			Err(anyhow::anyhow!("Input simulation worker panicked"))
		}
	};
	if !tracker().held.is_empty() {
		start_watchdog();
	}
	result
}

async fn watchdog_loop<F, Fut>(poll: Duration, mut tick: F)
where
	F: FnMut() -> Fut,
	Fut: std::future::Future<Output = ()>,
{
	let mut interval = tokio::time::interval(poll);
	interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
	loop {
		interval.tick().await;
		tick().await;
	}
}

fn start_watchdog() {
	let Ok(handle) = tokio::runtime::Handle::try_current() else {
		return;
	};
	WATCHDOG.call_once(|| {
		handle.spawn(watchdog_loop(Duration::from_millis(200), || async {
			let due = {
				let t = tracker();
				let now = Instant::now();
				t.held
					.iter()
					.any(|h| now.saturating_duration_since(h.since) >= t.max_hold)
			};
			if due {
				log::warn!("Releasing simulated input held for more than {} seconds", MAX_HOLD.as_secs());
				if let Err(error) = run_input(None, None, Phase::Expire).await {
					log::error!("Watchdog could not release simulated input: {error}");
				}
			}
		}));
	});
}

pub async fn release_device(device: &str) {
	if let Err(error) = run_input(None, Some(device.to_owned()), Phase::ReleaseDevice).await {
		log::error!("Failed to release inputs for disconnected device {device}: {error}");
	}
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct InputSimulationSettings {
	down: Option<String>,
	up: Option<String>,
	anticlockwise: Option<String>,
	clockwise: Option<String>,
}

pub struct InputSimulationAction;
#[async_trait]
impl Action for InputSimulationAction {
	const UUID: &'static str = "com.amansprojects.starterpack.inputsimulation";
	type Settings = InputSimulationSettings;

	async fn key_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		if let Err(error) = run_input(settings.down.clone(), Some(instance.instance_id.clone()), Phase::Down).await {
			log::warn!("Failed to simulate input: {error}");
			instance
				.send_to_property_inspector(json!({ "error": error.to_string() }))
				.await?;
		} else if settings.down.as_ref().is_some_and(|x| !x.trim().is_empty()) {
			instance
				.send_to_property_inspector(json!({ "error": Null }))
				.await?;
		}
		Ok(())
	}

	async fn key_up(&self, instance: &Instance, settings: &Self::Settings) -> OpenActionResult<()> {
		if let Err(error) = run_input(settings.up.clone(), Some(instance.instance_id.clone()), Phase::Up).await {
			log::warn!("Failed to simulate input: {error}");
			instance
				.send_to_property_inspector(json!({ "error": error.to_string() }))
				.await?;
		} else if settings.up.as_ref().is_some_and(|x| !x.trim().is_empty()) {
			instance
				.send_to_property_inspector(json!({ "error": Null }))
				.await?;
		}
		Ok(())
	}

	async fn will_disappear(
		&self,
		instance: &Instance,
		_settings: &Self::Settings,
	) -> OpenActionResult<()> {
		if let Err(error) = run_input(
			None,
			Some(instance.instance_id.clone()),
			Phase::ReleaseOwner,
		)
		.await
		{
			log::error!("Failed to release input for hidden action: {error}");
		}
		Ok(())
	}

	async fn dial_down(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		self.key_down(instance, settings).await
	}

	async fn dial_up(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
	) -> OpenActionResult<()> {
		self.key_up(instance, settings).await
	}

	async fn dial_rotate(
		&self,
		instance: &Instance,
		settings: &Self::Settings,
		ticks: i16,
		_pressed: bool,
	) -> OpenActionResult<()> {
		let input = if ticks < 0 {
			&settings.anticlockwise
		} else {
			&settings.clockwise
		};
		for _ in 0..ticks.abs() {
			if let Err(error) = execute_input(input.clone()).await {
				log::warn!("Failed to simulate input: {error}");
				instance
					.send_to_property_inspector(json!({ "error": error.to_string() }))
					.await?;
			} else if input.as_ref().is_some_and(|x| !x.trim().is_empty()) {
				instance
					.send_to_property_inspector(json!({ "error": Null }))
					.await?;
			}
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::{Arc, Mutex as StdMutex};

	fn parse(s: &str) -> Vec<Token> {
		ron::from_str(s).unwrap()
	}

	fn tracker_for_test() -> Tracker {
		let mut t = Tracker::new(MAX_HOLD);
		t.retry_delay = Duration::ZERO;
		t
	}

	#[tokio::test]
	async fn watchdog_releases_held_key_and_late_release_is_noop() {
		let state = Arc::new(StdMutex::new((
			Tracker::new(Duration::from_millis(40)),
			Vec::<Token>::new(),
		)));
		let down = parse("[k(RightArrow,p)]");
		let up = parse("[k(RightArrow,r)]");
		{
			let mut s = state.lock().unwrap();
			let (t, log) = &mut *s;
			t.execute(&down, Some("aim"), Phase::Down, Instant::now(), &mut |token| {
				log.push(token.clone());
				Ok(())
			})
			.unwrap();
		}
		let worker = state.clone();
		let task = tokio::spawn(watchdog_loop(Duration::from_millis(10), move || {
			let worker = worker.clone();
			async move {
				let mut s = worker.lock().unwrap();
				let (t, log) = &mut *s;
				t.expire(Instant::now(), &mut |token| {
					log.push(token.clone());
					Ok(())
				})
				.unwrap();
			}
		}));
		tokio::time::timeout(Duration::from_secs(2), async {
			loop {
				if state.lock().unwrap().0.held.is_empty() {
					break;
				}
				tokio::time::sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("watchdog did not release the key");
		task.abort();

		let mut s = state.lock().unwrap();
		let (t, log) = &mut *s;
		let mut exec = |token: &Token| {
			log.push(token.clone());
			Ok(())
		};
		t.execute(&up, Some("aim"), Phase::Up, Instant::now(), &mut exec).unwrap();
		assert_eq!(*log, vec![down[0].clone(), up[0].clone()]);

		// A fresh press after the timeout works normally.
		t.execute(&down, Some("aim"), Phase::Down, Instant::now(), &mut |token| {
			log.push(token.clone());
			Ok(())
		})
		.unwrap();
		t.execute(&up, Some("aim"), Phase::Up, Instant::now(), &mut |token| {
			log.push(token.clone());
			Ok(())
		})
		.unwrap();
		assert_eq!(log.len(), 4);
		assert!(t.held.is_empty());
	}

	#[test]
	fn watchdog_covers_mouse_and_raw_holds_without_extending_on_repeat() {
		let mut t = tracker_for_test();
		let start = Instant::now();
		let mut log = Vec::new();
		let mut exec = |token: &Token| {
			log.push(token.clone());
			Ok(())
		};
		let down = parse("[b(Left,p),r(30,p)]");
		t.execute(&down, Some("a"), Phase::Down, start, &mut exec).unwrap();
		t.execute(&down, Some("a"), Phase::Down, start + Duration::from_secs(9), &mut exec).unwrap();
		t.expire(start + Duration::from_secs(9), &mut exec).unwrap();
		assert_eq!(t.held.len(), 2);
		t.expire(start + MAX_HOLD, &mut exec).unwrap();
		assert!(t.held.is_empty());
		assert_eq!(log.len(), 6);
	}

	#[test]
	fn release_retries_transient_errors_and_failed_release_remains_tracked() {
		let mut t = tracker_for_test();
		let now = Instant::now();
		let down = parse("[k(RightArrow,p)]");
		let up = parse("[k(RightArrow,r)]");
		t.execute(&down, Some("a"), Phase::Down, now, &mut |_| Ok(())).unwrap();

		let mut attempts = 0;
		t.execute(&up, Some("a"), Phase::Up, now, &mut |_| {
			attempts += 1;
			if attempts < 3 {
				Err(anyhow::anyhow!("transient"))
			} else {
				Ok(())
			}
		})
		.unwrap();
		assert_eq!(attempts, 3);
		assert!(t.held.is_empty());

		t.execute(&down, Some("a"), Phase::Down, now, &mut |_| Ok(())).unwrap();
		let mut failures = 0;
		assert!(
			t.execute(&up, Some("a"), Phase::Up, now, &mut |_| {
				failures += 1;
				Err(anyhow::anyhow!("blocked"))
			})
			.is_err()
		);
		assert_eq!(failures, RELEASE_ATTEMPTS);
		assert_eq!(t.held.len(), 1);
		t.expire(now + MAX_HOLD, &mut |_| Ok(())).unwrap();
		assert!(t.held.is_empty());
	}

	#[test]
	fn failed_macro_releases_modifiers_and_shared_keys_wait_for_last_owner() {
		let mut t = tracker_for_test();
		let now = Instant::now();
		let mut log = Vec::new();
		let macro_tokens = parse("[k(ctrl,p),k(uni('m'),c),k(ctrl,r)]");
		let result = t.execute(&macro_tokens, Some("a"), Phase::Down, now, &mut |token| {
			log.push(token.clone());
			if matches!(token, Token::Key(Key::Unicode('m'), Direction::Click)) {
				Err(anyhow::anyhow!("failed"))
			} else {
				Ok(())
			}
		});
		assert!(result.is_err());
		assert!(t.held.is_empty());
		assert!(log.contains(&parse("[k(ctrl,r)]")[0]));

		let down = parse("[k(RightArrow,p)]");
		let up = parse("[k(RightArrow,r)]");
		let mut events = Vec::new();
		let mut exec = |token: &Token| {
			events.push(token.clone());
			Ok(())
		};
		t.execute(&down, Some("a"), Phase::Down, now, &mut exec).unwrap();
		t.execute(&down, Some("b"), Phase::Down, now, &mut exec).unwrap();
		t.execute(&up, Some("a"), Phase::Up, now, &mut exec).unwrap();
		assert_eq!(t.held.len(), 1);
		t.execute(&up, Some("b"), Phase::Up, now, &mut exec).unwrap();
		assert!(t.held.is_empty());
		assert_eq!(events.iter().filter(|e| **e == up[0]).count(), 1);
	}

	#[test]
	fn shotforge_pages_and_library_emit_the_current_hotkeys_and_release_them() {
		let u = Key::Unicode;
		// Transcribed independently from ShotForge's Keyboard Shortcuts screen.
		let expected: Vec<(&str, Option<Key>, Key)> = vec![
			("Mulligan", Some(Key::Control), u('m')),
			("Fast Forward", None, Key::Space),
			("Replay Shot", None, u('r')),
			("Club Up", None, u('i')),
			("Club Down", None, u('k')),
			("Aim Left", None, Key::LeftArrow),
			("Reset Aim", None, u('a')),
			("Aim Right", None, Key::RightArrow),
			("Putter", None, u('u')),
			("Cancel", None, Key::Escape),
			#[cfg(windows)]
			("Map Zoom In", None, Key::OEMPlus),
			#[cfg(windows)]
			("Map Zoom Out", None, Key::OEMMinus),
			("Free-Fly", Some(Key::Shift), u('f')),
			("Fly Forward", None, u('w')),
			("Fly Back", None, u('s')),
			("Fly Left", None, u('a')),
			("Fly Right", None, u('d')),
			("Fly Up", None, u('e')),
			("Fly Down", None, u('q')),
			("Fly Faster", None, Key::Shift),
			("Flyover", None, u('o')),
			("Heatmap", None, u('y')),
			("Concede", None, u('x')),
			("Green Grid", None, u('g')),
			("Aim Point", None, Key::F3),
			("Flagstick", None, u('p')),
			("Shot Camera", None, u('j')),
			("Camera to Ball", None, u('6')),
			("Scorecard", None, u('t')),
			("Previous Practice Hole", None, u('[')),
			("Next Practice Hole", None, u(']')),
			("Hide HUD", None, u('h')),
			("Frame Rate", None, u('f')),
			("Shortcuts", None, Key::Tab),
			("Fullscreen", None, Key::F11),
			("Mute Course Sounds", None, Key::Backspace),
		];
		let held = ["Aim Left", "Aim Right", "Fly Forward", "Fly Back", "Fly Left", "Fly Right", "Fly Up", "Fly Down", "Fly Faster"];
		let mut checks: Vec<(String, String, serde_json::Value)> = Vec::new();
		for (page, raw) in [
			("ShotForge", include_str!("../../../simtuner/profiles/ShotForge.json")),
			("ShotForge 2", include_str!("../../../simtuner/profiles/ShotForge 2.json")),
		] {
			let page_value: serde_json::Value = serde_json::from_str(raw).unwrap();
			for (i, key) in page_value["keys"].as_array().unwrap().iter().enumerate() {
				if key["action"]["uuid"].as_str() == Some(InputSimulationAction::UUID) {
					checks.push((format!("{page} #{i}"), key["states"][0]["text_override"].as_str().unwrap().to_owned(), key["settings"].clone()));
				}
			}
		}
		let library: serde_json::Value = serde_json::from_str(include_str!("../../../src/lib/sim-presets.json")).unwrap();
		let sim = library["sims"].as_array().unwrap().iter().find(|s| s["name"] == "ShotForge").unwrap();
		for preset in sim["presets"].as_array().unwrap() {
			if preset["uuid"].as_str() == Some(InputSimulationAction::UUID) {
				checks.push(("Actions library".to_owned(), preset["title"].as_str().unwrap().to_owned(), preset["settings"].clone()));
			}
		}

		let mut seen = std::collections::HashSet::new();
		for (source, title, settings) in &checks {
			#[cfg(not(windows))]
			if title == "Map Zoom In" || title == "Map Zoom Out" {
				let want = if title == "Map Zoom In" { "[k(OEMPlus,c)]" } else { "[k(OEMMinus,c)]" };
				assert_eq!(settings["down"].as_str(), Some(want));
				continue;
			}
			let (_, modifier, key) = *expected.iter().find(|(name, _, _)| name == title)
				.unwrap_or_else(|| panic!("{source}: unexpected action {title}"));
			seen.insert(title.as_str());
			let down = settings["down"].as_str().unwrap();
			let up = settings["up"].as_str().unwrap_or("");
			assert_eq!(settings["anticlockwise"].as_str().unwrap_or(""), "");
			assert_eq!(settings["clockwise"].as_str().unwrap_or(""), "");
			let mut wanted: Vec<(Key, Direction)> = Vec::new();
			let is_held = held.contains(&title.as_str());
			if is_held {
				wanted.push((key, Direction::Press));
				assert_eq!(parse(up), vec![Token::Key(key, Direction::Release)], "{source} {title}");
			} else {
				if let Some(m) = modifier { wanted.push((m, Direction::Press)); }
				wanted.push((key, Direction::Click));
				if let Some(m) = modifier { wanted.push((m, Direction::Release)); }
				assert_eq!(up, "", "{source} {title}");
			}
			let wanted_tokens: Vec<Token> = wanted.iter().map(|(k, d)| Token::Key(*k, *d)).collect();
			assert_eq!(parse(down), wanted_tokens, "{source} {title}");

			// Record expanded key transitions, checking that every press is matched.
			let record = |tokens: &[Token], log: &mut Vec<(Key, bool)>, active: &mut Vec<Key>| {
				for token in tokens {
					let Token::Key(k, d) = token else { panic!("unexpected token {token:?}") };
					if matches!(d, Direction::Press | Direction::Click) {
						assert!(!active.contains(k), "{title}: {k:?} pressed twice");
						active.push(*k);
						log.push((*k, true));
					}
					if matches!(d, Direction::Release | Direction::Click) {
						assert_eq!(active.pop(), Some(*k), "{title}: key release order");
						log.push((*k, false));
					}
				}
			};
			let mut t = tracker_for_test();
			let mut log = Vec::new();
			let mut active = Vec::new();
			t.execute(&parse(down), Some("99-TEST.ShotForge.Keypad.0.0"), Phase::Down, Instant::now(), &mut |tokens_error| {
				record(std::slice::from_ref(tokens_error), &mut log, &mut active);
				Ok(())
			}).unwrap();
			if is_held {
				assert_eq!(active, vec![key], "{source} {title} should stay held");
				assert_eq!(t.held.len(), 1);
			} else {
				assert!(active.is_empty(), "{source} {title}");
				assert!(t.held.is_empty(), "{source} {title}");
			}
			if !up.is_empty() {
				t.execute(&parse(up), Some("99-TEST.ShotForge.Keypad.0.0"), Phase::Up, Instant::now(), &mut |token| {
					record(std::slice::from_ref(token), &mut log, &mut active);
					Ok(())
				}).unwrap();
			}
			assert!(active.is_empty() && t.held.is_empty(), "{source} {title}");
			assert!(!log.is_empty());

			// If any event fails, the remaining modifier/key state must still be cleared.
			if !is_held {
				for fail_at in 0..wanted.len() {
					let mut t = tracker_for_test();
					let mut active: Vec<Key> = Vec::new();
					let mut index = 0;
					let result = t.execute(&parse(down), Some("owner"), Phase::Down, Instant::now(), &mut |token| {
						let fail = index == fail_at;
						index += 1;
						if fail { anyhow::bail!("simulated failure"); }
						if let Token::Key(k, d) = token {
							match d {
								Direction::Press => active.push(*k),
								Direction::Release => active.retain(|a| a != k),
								Direction::Click => {}
							}
						}
						Ok(())
					});
					// A transient release failure is retried inside the tracker and can succeed.
					if wanted[fail_at].1 != Direction::Release {
						assert!(result.is_err(), "{source} {title} failure {fail_at}");
					}
					assert!(active.is_empty(), "{source} {title} failure {fail_at}: {active:?}");
					assert!(t.held.is_empty(), "{source} {title} failure {fail_at}");
				}
			}
		}
		for (name, _, _) in &expected {
			assert!(seen.contains(name), "missing {name}");
		}
	}

	#[test]
	fn muni_mulligan_emits_ctrl_m_and_releases_both_keys() {
		let page: serde_json::Value = serde_json::from_str(include_str!("../../../simtuner/profiles/Muni Golf.json")).unwrap();
		let library: serde_json::Value = serde_json::from_str(include_str!("../../../simtuner/artwork/sim-presets.json")).unwrap();
		let sim = library["sims"].as_array().unwrap().iter().find(|s| s["name"] == "Muni Golf").unwrap();
		let preset = sim["presets"].as_array().unwrap().iter().find(|p| p["title"] == "Mulligan").unwrap();
		for settings in [&page["keys"][0]["settings"], &preset["settings"]] {
			let tokens = parse(settings["down"].as_str().unwrap());
			assert_eq!(tokens, vec![
				Token::Key(Key::Control, Direction::Press),
				Token::Key(Key::Unicode('m'), Direction::Click),
				Token::Key(Key::Control, Direction::Release),
			]);
			assert_eq!(settings["up"], "");
			let mut t = tracker_for_test();
			let mut log = Vec::new();
			t.execute(&tokens, Some("99-TEST.Muni Golf.Keypad.0.0"), Phase::Down, Instant::now(), &mut |token| {
				log.push(token.clone());
				Ok(())
			}).unwrap();
			assert_eq!(log, tokens);
			assert!(t.held.is_empty());
		}
	}

}
