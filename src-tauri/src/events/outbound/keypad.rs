use super::{GenericInstancePayload, send_to_plugin};

use crate::events::frontend::instances::{key_moved, update_state};
use crate::shared::{ActionContext, Context};
use crate::store::profiles::{acquire_locks_mut, get_slot_mut, mark_profile_stale};

use std::sync::LazyLock;
use std::time::Duration;

use dashmap::DashMap;
use serde::Serialize;

/// The original action is saved when it is pressed, so its release never depends
/// on which page or tile is visible when the button comes back up.
#[derive(Clone)]
struct SavedTarget {
	plugin: String,
	action: String,
	context: ActionContext,
	parent: ActionContext,
	payload: GenericInstancePayload,
	dial: bool,
}

impl SavedTarget {
	fn new(target: &crate::shared::ActionInstance, parent: &crate::shared::ActionInstance, dial: bool) -> Self {
		Self {
			plugin: target.action.plugin.clone(),
			action: target.action.uuid.clone(),
			context: target.context.clone(),
			parent: parent.context.clone(),
			payload: GenericInstancePayload::new(target),
			dial,
		}
	}

	fn is_input(&self) -> bool {
		self.action == crate::simfocus::INPUT_SIMULATION_UUID
	}

	async fn release(&self) -> Result<(), anyhow::Error> {
		let event = KeyEvent {
			event: if self.dial { "dialUp" } else { "keyUp" },
			action: self.action.clone(),
			context: self.context.clone(),
			device: self.context.device.clone(),
			payload: self.payload.clone(),
		};
		let mut attempt = 0;
		loop {
			match send_to_plugin(&self.plugin, &event).await {
				Ok(()) => return Ok(()),
				Err(error) if self.is_input() && attempt < 2 => {
					attempt += 1;
					log::warn!("Failed to send release to {}: {error}; retrying", self.plugin);
					tokio::time::sleep(Duration::from_millis(20)).await;
				}
				Err(error) => return Err(error),
			}
		}
	}
}

#[derive(Clone)]
struct Pressed {
	id: u64,
	context: Context,
	target: Option<SavedTarget>,
}

type PressKey = (String, u8);
static KEY_DOWN_TARGETS: LazyLock<DashMap<PressKey, Pressed>> = LazyLock::new(DashMap::new);
static DIAL_DOWN_TARGETS: LazyLock<DashMap<PressKey, Pressed>> = LazyLock::new(DashMap::new);
static CANCELLED_DIALS: LazyLock<DashMap<PressKey, ()>> = LazyLock::new(DashMap::new);
static NEXT_PRESS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// Orders dispatch of presses and releases, including cleanup from sleep or exit.
static DISPATCH: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

fn new_press(context: Context) -> Pressed {
	Pressed {
		id: NEXT_PRESS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
		context,
		target: None,
	}
}
/// Sim Deck 2.16.0: key-downs that were not sent because the sim window could
/// not be brought forward; their key-up is swallowed too.
static FOCUS_SKIPPED: LazyLock<DashMap<(String, u8), ()>> = LazyLock::new(DashMap::new);

fn input_has_down(instance: &crate::shared::ActionInstance) -> bool {
	instance.action.uuid == crate::simfocus::INPUT_SIMULATION_UUID && instance.settings.get("down").and_then(|v| v.as_str()).is_some_and(|v| !v.trim().is_empty())
}

/// Does this key-down type into a window (Simulate Input), so the sim should be
/// focused first? Navigation, Camera Replay, Face Impact, info tiles, Club
/// Up/Down and Sim Tuner keys are other actions and never get here.
fn needs_focus(instance: &crate::shared::ActionInstance) -> bool {
	match instance.action.uuid.as_str() {
		"opendeck.multiaction" => instance.children.iter().flatten().any(input_has_down),
		"opendeck.toggleaction" => instance.children.as_ref().and_then(|c| c.get(instance.current_state as usize)).is_some_and(input_has_down),
		_ => input_has_down(instance),
	}
}

#[derive(Serialize)]
struct KeyEvent {
	event: &'static str,
	action: String,
	context: ActionContext,
	device: String,
	payload: GenericInstancePayload,
}

pub async fn key_down(device: &str, key: u8) -> Result<(), anyhow::Error> {
	let locks = acquire_locks_mut().await;
	// A new press replaces any press whose release was lost.
	if !crate::license::is_licensed() {
		force_release_one(&KEY_DOWN_TARGETS, &(device.to_owned(), key)).await;
	}
	// Sim Deck is paid software: until a valid Sim Deck license is activated a key press
	// does nothing except bring up the activation screen (no key-down target is recorded, so the key-up is ignored too).
	if !crate::license::is_licensed() {
		crate::license::show_gate();
		return Ok(());
	}
	key_down_locked(device, key, locks).await
}

async fn key_down_locked(device: &str, key: u8, mut locks: crate::store::profiles::LocksMut<'static>) -> Result<(), anyhow::Error> {
	// A new press replaces any press whose release was lost.
	force_release_one(&KEY_DOWN_TARGETS, &(device.to_owned(), key)).await;
	let selected_profile = locks.device_stores.get_selected_profile(device)?;
	let context = Context {
		device: device.to_owned(),
		profile: selected_profile.to_owned(),
		controller: "Keypad".to_owned(),
		position: key,
	};

	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = key_moved(app, context.clone(), true).await;
	}
	let press = new_press(context.clone());
	let press_id = press.id;
	KEY_DOWN_TARGETS.insert((device.to_owned(), key), press);

	FOCUS_SKIPPED.remove(&(device.to_owned(), key));
	let focus_for = {
		let Some(instance) = get_slot_mut(&context, &mut locks).await? else { return Ok(()) };
		if instance.action.uuid == crate::simfocus::LINK_ACTION_UUID {
			crate::simfocus::link_key_down(&instance.context);
			return Ok(());
		}
		needs_focus(instance).then(|| instance.context.clone())
	};
	if let Some(instance_context) = focus_for {
		// Bring the sim forward before the key types (never on key-up).
		drop(locks);
		if let crate::simfocus::KeyDecision::Skip(why) = crate::simfocus::prepare_for_key(&context.profile).await {
			log::warn!("simfocus: {why}; key not sent");
			crate::simfocus::show_alert(&instance_context);
			FOCUS_SKIPPED.insert((device.to_owned(), key), ());
			return Ok(());
		}
		locks = acquire_locks_mut().await;
		// The page changed, the deck disconnected or the deck slept while focusing.
		if !is_current((device, key), press_id) || locks.device_stores.get_selected_profile(device)? != context.profile {
			KEY_DOWN_TARGETS.remove_if(&(device.to_owned(), key), |_, p| p.id == press_id);
			return Ok(());
		}
	}

	let Some(instance) = get_slot_mut(&context, &mut locks).await? else { return Ok(()) };
	if instance.action.uuid == "opendeck.multiaction" {
		let children = instance.children.clone().unwrap_or_default();
		let delays: Vec<u64> = instance
			.settings
			.get("delays")
			.and_then(|v| v.as_array())
			.map(|arr| arr.iter().filter_map(|v| v.as_u64()).collect())
			.unwrap_or_default();

		drop(locks);

		for (i, child) in children.iter().enumerate() {
			if !is_current((device, key), press_id) {
				break;
			}
			let saved = SavedTarget::new(child, child, false);
			{
				let _dispatch = DISPATCH.lock().await;
				if !set_target(&KEY_DOWN_TARGETS, (device, key), press_id, saved.clone()) {
					break;
				}
				let down = send_to_plugin(
					&child.action.plugin,
					&KeyEvent {
						event: "keyDown",
						action: child.action.uuid.clone(),
						context: child.context.clone(),
						device: child.context.device.clone(),
						payload: GenericInstancePayload::new(child),
					},
				)
				.await;
				if let Err(error) = down {
					// The press may have reached the plugin; release it before returning.
					if let Some(target) = take_target(&KEY_DOWN_TARGETS, (device, key), press_id) {
						let _ = target.release().await;
					}
					return Err(error);
				}
			}

			tokio::time::sleep(Duration::from_millis(100)).await;

			{
				let _dispatch = DISPATCH.lock().await;
				if let Some(target) = take_target(&KEY_DOWN_TARGETS, (device, key), press_id) {
					target.release().await?;
				}
			}

			let delay = delays.get(i).copied().unwrap_or(100);
			if delay > 0 {
				tokio::time::sleep(Duration::from_millis(delay)).await;
			}
		}

		let mut locks = acquire_locks_mut().await;

		if let Some(instance) = get_slot_mut(&context, &mut locks).await?
			&& let Some(children) = &mut instance.children
		{
			for child in &mut *children {
				if child.states.len() == 2 && !child.action.disable_automatic_states {
					child.current_state = (child.current_state + 1) % (child.states.len() as u16);
				}
			}

			for child in children.iter().map(|x| x.context.clone()).collect::<Vec<_>>() {
				let _ = update_state(crate::APP_HANDLE.get().unwrap(), child, &mut locks).await;
			}
		}

		mark_profile_stale(device, &mut locks).await?;
	} else {
		let target = if instance.action.uuid == "opendeck.toggleaction" {
			let children = instance.children.as_ref().unwrap();
			if children.is_empty() {
				return Ok(());
			}
			let Some(child) = children.get(instance.current_state as usize) else {
				return Err(anyhow::anyhow!("Toggle action state is out of range"));
			};
			child
		} else {
			&*instance
		};
		let saved = SavedTarget::new(target, instance, false);
		let _dispatch = DISPATCH.lock().await;
		if !set_target(&KEY_DOWN_TARGETS, (device, key), press_id, saved.clone()) {
			return Ok(());
		}
		let result = send_to_plugin(
			&saved.plugin,
			&KeyEvent {
				event: "keyDown",
				action: saved.action.clone(),
				context: saved.context.clone(),
				device: saved.context.device.clone(),
				payload: saved.payload.clone(),
			},
		)
		.await;
		if let Err(error) = result {
			if saved.is_input() {
				if let Some(target) = take_target(&KEY_DOWN_TARGETS, (device, key), press_id) {
					let _ = target.release().await;
				}
			}
			return Err(error);
		}
	}

	Ok(())
}

pub async fn key_up(device: &str, key: u8) -> Result<(), anyhow::Error> {
	let mut locks = acquire_locks_mut().await;
	let selected_profile = locks.device_stores.get_selected_profile(device);
	let current = selected_profile.as_ref().ok().map(|profile| Context {
		device: device.to_owned(),
		profile: profile.clone(),
		controller: "Keypad".to_owned(),
		position: key,
	});
	if let (Some(app), Some(context)) = (crate::APP_HANDLE.get(), current.as_ref()) {
		let _ = key_moved(app, context.clone(), false).await;
	}

	let map_key = (device.to_owned(), key);
	let pressed = {
		let _dispatch = DISPATCH.lock().await;
		let Some((_, pressed)) = KEY_DOWN_TARGETS.remove(&map_key) else {
			return Ok(());
		};
		if FOCUS_SKIPPED.remove(&map_key).is_some() {
			return Ok(());
		}

		let same_slot = match current.as_ref() {
			Some(context) if *context == pressed.context => match get_slot_mut(context, &mut locks).await {
				Ok(Some(instance)) => match pressed.target.as_ref() {
					Some(target) => instance.context == target.parent,
					None => true,
				},
				_ => false,
			},
			_ => false,
		};

		if let Some(target) = pressed.target.as_ref() {
			if target.is_input() {
				// Simulated input always releases the action that pressed it, with
				// the settings captured at press time.
				target.release().await?;
				if !same_slot {
					return Ok(());
				}
			} else if !same_slot {
				// Do not trigger navigation or other release actions on a page the
				// user has already left.
				return Ok(());
			} else {
				// Other actions retain their existing release behavior below.
			}
		} else if !same_slot {
			return Ok(());
		}
		pressed
	};

	let context = pressed.context.clone();
	let slot = get_slot_mut(&context, &mut locks).await?;
	let Some(instance) = slot else { return Ok(()) };
	if instance.action.uuid == crate::simfocus::LINK_ACTION_UUID {
		crate::simfocus::link_key_up(instance.context.clone());
		return Ok(());
	}

	if instance.action.uuid == "opendeck.toggleaction" {
		let Some(target) = pressed.target.as_ref() else { return Ok(()) };
		if !target.is_input() {
			target.release().await?;
		}
		let Some(children) = instance.children.as_ref() else { return Ok(()) };
		if children.is_empty() {
			return Ok(());
		}
		let index = children.iter().position(|child| child.context == target.context).unwrap_or(instance.current_state as usize);
		instance.current_state = ((index + 1) % children.len()) as u16;
	} else if instance.action.uuid != "opendeck.multiaction" {
		if instance.states.len() == 2 && !instance.action.disable_automatic_states {
			instance.current_state = (instance.current_state + 1) % (instance.states.len() as u16);
		}
		if let Some(target) = pressed.target.as_ref() {
			if !target.is_input() {
				let mut release = target.clone();
				release.payload.state = instance.current_state;
				release.release().await?;
			}
		}
	};

	if let Some(app) = crate::APP_HANDLE.get() {
		let _ = update_state(app, instance.context.clone(), &mut locks).await;
	}
	mark_profile_stale(device, &mut locks).await?;

	Ok(())
}

fn is_current((device, key): (&str, u8), id: u64) -> bool {
	KEY_DOWN_TARGETS.get(&(device.to_owned(), key)).is_some_and(|p| p.id == id)
}

fn set_target(map: &DashMap<PressKey, Pressed>, (device, key): (&str, u8), id: u64, target: SavedTarget) -> bool {
	match map.get_mut(&(device.to_owned(), key)) {
		Some(mut p) if p.id == id => {
			p.target = Some(target);
			true
		}
		_ => false,
	}
}

fn take_target(map: &DashMap<PressKey, Pressed>, (device, key): (&str, u8), id: u64) -> Option<SavedTarget> {
	match map.get_mut(&(device.to_owned(), key)) {
		Some(mut p) if p.id == id => p.target.take(),
		_ => None,
	}
}

/// Whether a physical release belongs to a simulated input that is still held.
pub fn has_pending_input(device: &str, key: u8) -> bool {
	KEY_DOWN_TARGETS
		.get(&(device.to_owned(), key))
		.is_some_and(|p| p.target.as_ref().is_some_and(SavedTarget::is_input))
}

async fn release_forced(pressed: Pressed) {
	if let Some(target) = pressed.target {
		if target.is_input() {
			if let Err(error) = target.release().await {
				log::error!("Failed to release held input for {}: {error}", target.context);
			}
		}
	}
}

async fn force_release_one(map: &DashMap<PressKey, Pressed>, key: &PressKey) {
	let _dispatch = DISPATCH.lock().await;
	if let Some((_, pressed)) = map.remove(key) {
		release_forced(pressed).await;
	}
}

/// Cancel presses and release every simulated input they hold. Forced releases
/// never trigger actions that run on release, such as switching pages.
async fn force_release_where(predicate: impl Fn(&Pressed) -> bool) {
	let _dispatch = DISPATCH.lock().await;
	for map in [&*KEY_DOWN_TARGETS, &*DIAL_DOWN_TARGETS] {
		let keys: Vec<PressKey> = map.iter().filter(|e| predicate(e.value())).map(|e| e.key().clone()).collect();
		for key in keys {
			if let Some((_, pressed)) = map.remove(&key) {
				if std::ptr::eq(map, &*DIAL_DOWN_TARGETS) {
					CANCELLED_DIALS.insert(key, ());
				}
				release_forced(pressed).await;
			}
		}
	}
}

pub async fn release_device(device: &str) {
	force_release_where(|p| p.context.device == device).await;
	FOCUS_SKIPPED.retain(|(d, _), _| d != device);
}

pub async fn release_all() {
	force_release_where(|_| true).await;
	FOCUS_SKIPPED.clear();
}

/// An action is about to disappear (page change, edit, removal or disconnect).
pub async fn release_disappearing(instance: &crate::shared::ActionInstance) {
	force_release_where(|p| {
		p.target.as_ref().is_some_and(|t| t.is_input() && (t.context == instance.context || t.parent == instance.context))
			|| (p.target.is_none() && p.context == Context::from(&instance.context))
	})
	.await;
}

pub async fn release_plugin(plugin: &str) {
	force_release_where(|p| p.target.as_ref().is_some_and(|t| t.plugin == plugin)).await;
}

/// Release everything before the process exits or restarts, without hanging.
pub async fn release_all_on_exit() {
	release_all().await;
}

pub(crate) async fn dial_down(device: &str, index: u8, instance: &crate::shared::ActionInstance) -> Result<(), anyhow::Error> {
	let key = (device.to_owned(), index);
	let _dispatch = DISPATCH.lock().await;
	if let Some((_, previous)) = DIAL_DOWN_TARGETS.remove(&key) {
		release_forced(previous).await;
	}
	let saved = SavedTarget::new(instance, instance, true);
	let mut pressed = new_press(Context::from(&instance.context));
	pressed.target = Some(saved.clone());
	DIAL_DOWN_TARGETS.insert(key, pressed);
	let result = send_to_plugin(
		&saved.plugin,
		&KeyEvent {
			event: "dialDown",
			action: saved.action.clone(),
			context: saved.context.clone(),
			device: saved.context.device.clone(),
			payload: saved.payload.clone(),
		},
	)
	.await;
	if let Err(error) = result {
		if let Some((_, pressed)) = DIAL_DOWN_TARGETS.remove(&(device.to_owned(), index)) {
			release_forced(pressed).await;
		}
		return Err(error);
	}
	Ok(())
}

pub(crate) async fn dial_up(device: &str, index: u8) -> Result<bool, anyhow::Error> {
	let _dispatch = DISPATCH.lock().await;
	match DIAL_DOWN_TARGETS.remove(&(device.to_owned(), index)) {
		Some((_, pressed)) => {
			if let Some(target) = pressed.target {
				target.release().await?;
			}
			Ok(true)
		}
		None => Ok(false),
	}
}

pub(crate) async fn cancel_dial(device: &str, index: u8) {
	let key = (device.to_owned(), index);
	force_release_one(&DIAL_DOWN_TARGETS, &key).await;
	CANCELLED_DIALS.remove(&key);
}

pub(crate) fn take_cancelled_dial(device: &str, index: u8) -> bool {
	CANCELLED_DIALS.remove(&(device.to_owned(), index)).is_some()
}

pub async fn cancel_key(device: &str, key: u8) {
	let map_key = (device.to_owned(), key);
	force_release_one(&KEY_DOWN_TARGETS, &map_key).await;
	FOCUS_SKIPPED.remove(&map_key);
}

pub async fn release_profile(device: &str, profile: &str) {
	force_release_where(|p| p.context.device == device && p.context.profile == profile).await;
}

#[cfg(test)]
#[path = "keypad_tests.rs"]
mod tests;
