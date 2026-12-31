use super::*;

fn settings_from(json: &str) -> crate::store::Settings {
	serde_json::from_str(json).unwrap()
}

#[test]
fn timeout_choices_snap() {
	assert_eq!(snap_timeout(0), 0);
	assert_eq!(snap_timeout(1), 1);
	assert_eq!(snap_timeout(2), 1);
	assert_eq!(snap_timeout(3), 5);
	assert_eq!(snap_timeout(7), 5);
	assert_eq!(snap_timeout(8), 10);
	assert_eq!(snap_timeout(20), 30);
	assert_eq!(snap_timeout(45), 60);
	assert_eq!(snap_timeout(500), 60);
	for choice in TIMEOUT_CHOICES {
		assert_eq!(snap_timeout(choice), choice);
	}
}

#[test]
fn fresh_install_defaults_to_ten_minutes_sleep() {
	let settings = crate::store::Settings::default();
	assert_eq!(settings.sleep_timeout_minutes, 10);
	assert_eq!(settings.idle_mode, "sleep");
	assert_eq!(settings.idle_settings_version, IDLE_SETTINGS_VERSION);
	let mut copy = settings_from(&serde_json::to_string(&settings).unwrap());
	assert!(!migrate_idle_settings(&mut copy), "a fresh settings file needs no migration");
	// An empty settings file (every field missing) is treated as an old file and gets the defaults.
	let mut empty = settings_from("{}");
	assert!(migrate_idle_settings(&mut empty));
	assert_eq!(empty.sleep_timeout_minutes, 10);
	assert_eq!(empty.idle_mode, "sleep");
}

#[test]
fn old_settings_file_with_upstream_default_off_gets_ten_minutes() {
	let mut s = settings_from(r#"{"version":"2.16.8","language":"en","brightness":70,"sleep_timeout_minutes":0,"sleep_when_computer_locked":true,"rotation":90,"background":true,"autolaunch":false,"separatewine":false,"developer":false,"disableelgato":true,"autofocus_sim":false}"#);
	assert_eq!(s.idle_settings_version, 0);
	assert!(migrate_idle_settings(&mut s));
	assert_eq!(s.sleep_timeout_minutes, 10);
	assert_eq!(s.idle_mode, "sleep");
	assert_eq!(s.idle_settings_version, 1);
	// Everything else is untouched.
	assert_eq!(s.brightness, 70);
	assert_eq!(s.rotation, 90);
	assert!(s.sleep_when_computer_locked);
	assert!(!s.autolaunch);
	assert!(!s.autofocus_sim);
	assert_eq!(s.version, "2.16.8");
	// Only once.
	assert!(!migrate_idle_settings(&mut s));
	// And it round-trips through the file format.
	let again = settings_from(&serde_json::to_string(&s).unwrap());
	assert_eq!(again.sleep_timeout_minutes, 10);
	assert_eq!(again.idle_settings_version, 1);
}

#[test]
fn old_settings_with_a_typed_timeout_keep_it_snapped() {
	let mut s = settings_from(r#"{"version":"2.16.8","sleep_timeout_minutes":3}"#);
	assert!(migrate_idle_settings(&mut s));
	assert_eq!(s.sleep_timeout_minutes, 5);
	let mut s = settings_from(r#"{"version":"2.16.8","sleep_timeout_minutes":30}"#);
	assert!(migrate_idle_settings(&mut s));
	assert_eq!(s.sleep_timeout_minutes, 30);
}

#[test]
fn migrated_settings_are_not_migrated_again_even_when_off() {
	let mut s = settings_from(r#"{"version":"2.16.9","sleep_timeout_minutes":0,"idle_mode":"screensaver","idle_settings_version":1}"#);
	assert!(!migrate_idle_settings(&mut s));
	assert_eq!(s.sleep_timeout_minutes, 0);
	assert_eq!(s.idle_mode, "screensaver");
}

#[test]
fn unknown_mode_falls_back_to_sleep_without_breaking_settings() {
	let mut s = settings_from(r#"{"version":"2.16.8","brightness":33,"idle_mode":"disco"}"#);
	assert_eq!(s.brightness, 33);
	assert_eq!(IdleMode::parse(&s.idle_mode), IdleMode::Sleep);
	assert!(migrate_idle_settings(&mut s));
	assert_eq!(s.idle_mode, "sleep");
	assert_eq!(IdleMode::parse("Screensaver"), IdleMode::Screensaver);
}

#[test]
fn idle_timer() {
	let t0 = Instant::now();
	assert!(!is_idle(t0, t0 + Duration::from_secs(599), 10));
	assert!(is_idle(t0, t0 + Duration::from_secs(600), 10));
	assert!(!is_idle(t0, t0 + Duration::from_secs(100_000), 0), "Off never idles");
	assert!(is_idle(t0, t0 + Duration::from_secs(60), 1));
	assert!(!is_idle(t0 + Duration::from_secs(5), t0, 1), "clock going backwards is not idle");

	let core = IdleCore::default();
	core.touch("99-A", t0);
	core.touch("99-B", t0 + Duration::from_secs(300));
	assert!(core.due_for_idle(t0 + Duration::from_secs(599), 10).is_empty());
	assert_eq!(core.due_for_idle(t0 + Duration::from_secs(600), 10), vec!["99-A".to_owned()]);
	assert!(core.due_for_idle(t0 + Duration::from_secs(10_000), 0).is_empty());
	core.begin_idle("99-A", IdleState::Sleeping);
	assert_eq!(core.due_for_idle(t0 + Duration::from_secs(900), 10), vec!["99-B".to_owned()], "an idle deck is not slept twice");
	// A key press restarts the timer.
	core.press("99-B", 0, true, t0 + Duration::from_secs(890));
	core.press("99-B", 0, false, t0 + Duration::from_secs(890));
	assert!(core.due_for_idle(t0 + Duration::from_secs(1000), 10).is_empty());
	assert_eq!(core.due_for_idle(t0 + Duration::from_secs(1490), 10), vec!["99-B".to_owned()]);
}

#[test]
fn image_updates_do_not_count_as_activity() {
	// Only touch()/press() move the timer; the image path (replay / yardage tiles) has no hook into IdleCore.
	let t0 = Instant::now();
	let core = IdleCore::default();
	core.touch("99-A", t0);
	let mem = crate::replug::ImageMemory::default();
	for _ in 0..100 {
		mem.remember(
			&crate::shared::Context { device: "99-A".into(), profile: "Golf Home".into(), controller: "Keypad".into(), position: 4 },
			Some("data:image/jpeg;base64,AA"),
		);
	}
	assert_eq!(core.due_for_idle(t0 + Duration::from_secs(600), 10), vec!["99-A".to_owned()]);
}

#[test]
fn first_press_only_wakes_and_both_halves_are_swallowed() {
	let t = Instant::now();
	let core = IdleCore::default();
	core.touch("99-A", t);
	assert!(core.begin_idle("99-A", IdleState::Screensaver).is_some());
	assert_eq!(core.press("99-A", 7, true, t), PressOutcome::Wake(IdleState::Screensaver));
	assert!(!core.is_idle("99-A"));
	assert_eq!(core.press("99-A", 7, false, t), PressOutcome::Swallow);
	// The next press is a normal press.
	assert_eq!(core.press("99-A", 7, true, t), PressOutcome::Pass);
	assert_eq!(core.press("99-A", 7, false, t), PressOutcome::Pass);
}

#[test]
fn other_keys_after_the_wake_press_work_normally() {
	let t = Instant::now();
	let core = IdleCore::default();
	core.begin_idle("99-A", IdleState::Sleeping);
	assert_eq!(core.press("99-A", 1, true, t), PressOutcome::Wake(IdleState::Sleeping));
	// While key 1 is still held, key 2 is pressed: it runs.
	assert_eq!(core.press("99-A", 2, true, t), PressOutcome::Pass);
	assert_eq!(core.press("99-A", 2, false, t), PressOutcome::Pass);
	assert_eq!(core.press("99-A", 1, false, t), PressOutcome::Swallow);
}

#[test]
fn release_while_idle_wakes_without_action() {
	let t = Instant::now();
	let core = IdleCore::default();
	core.begin_idle("99-A", IdleState::Sleeping);
	assert_eq!(core.press("99-A", 3, false, t), PressOutcome::Wake(IdleState::Sleeping));
	assert_eq!(core.press("99-A", 3, true, t), PressOutcome::Pass);
}

#[test]
fn decks_are_independent() {
	let t = Instant::now();
	let core = IdleCore::default();
	core.begin_idle("99-A", IdleState::Sleeping);
	core.begin_idle("99-B", IdleState::Sleeping);
	assert_eq!(core.press("99-A", 0, true, t), PressOutcome::Wake(IdleState::Sleeping));
	assert!(core.is_idle("99-B"));
	assert_eq!(core.press("99-B", 0, true, t), PressOutcome::Wake(IdleState::Sleeping));
}

#[test]
fn unplug_while_idle_forgets_the_deck_and_replug_starts_awake() {
	let t = Instant::now();
	let core = IdleCore::default();
	core.touch("99-A", t);
	let generation = core.begin_idle("99-A", IdleState::Screensaver).unwrap();
	core.press("99-A", 5, true, t); // wake press, release never arrives (unplugged mid-press)
	core.begin_idle("99-A", IdleState::Screensaver);
	core.forget("99-A");
	assert!(!core.is_idle("99-A"));
	assert_ne!(core.idle_state("99-A"), Some((IdleState::Screensaver, generation)), "the old screensaver loop stops");
	// Replug: registered again, timer restarts, and the first press is a normal one.
	core.touch("99-A", t);
	assert_eq!(core.press("99-A", 5, false, t), PressOutcome::Pass);
	assert!(core.due_for_idle(t + Duration::from_secs(60), 10).is_empty());
}

#[test]
fn generations_change_per_idle_period() {
	let core = IdleCore::default();
	let a = core.begin_idle("99-A", IdleState::Screensaver).unwrap();
	assert_eq!(core.begin_idle("99-A", IdleState::Screensaver), None);
	core.end_idle("99-A");
	let b = core.begin_idle("99-A", IdleState::Screensaver).unwrap();
	assert_ne!(a, b);
}

#[test]
fn screensaver_is_dim_and_slow() {
	assert_eq!(screensaver_brightness(100), SCREENSAVER_MAX_BRIGHTNESS);
	assert_eq!(screensaver_brightness(8), 8);
	assert!(SCREENSAVER_STEP >= Duration::from_secs(2), "low frame rate");
}

#[test]
fn screensaver_drift_moves_and_covers_the_grid() {
	for (rows, columns) in [(3u8, 6u8), (3, 5), (2, 4)] {
		let cells = rows as usize * columns as usize;
		let mut drift = Drift::new(rows, columns, 12345);
		let mut visits = vec![0u32; cells];
		let mut previous = drift.frame();
		for _ in 0..3000 {
			drift.step();
			let frame = drift.frame();
			assert_eq!(frame.len(), cells);
			assert_eq!(frame.iter().filter(|t| **t == SaverTile::Logo).count(), 1);
			let changed = frame.iter().zip(previous.iter()).filter(|(a, b)| a != b).count();
			assert!(changed <= 4, "only a few keys change per step ({changed})");
			assert_ne!(frame, previous, "the image never stands still");
			visits[drift.head() as usize] += 1;
			previous = frame;
		}
		let fair = 3000 / cells as u32;
		assert!(visits.iter().all(|v| *v > fair / 4), "every key gets visited: {visits:?}");
		assert!(*visits.iter().max().unwrap() < fair * 3, "no key is favoured: {visits:?}");
	}
}

#[test]
fn screensaver_images_are_dim_jpegs_for_the_deck() {
	for tile in [SaverTile::GlowFaint, SaverTile::GlowSoft, SaverTile::Logo] {
		let uri = tile_image(tile).unwrap();
		assert!(uri.starts_with("data:image/jpeg;base64,"));
	}
	assert!(tile_image(SaverTile::Off).is_none());
	for bytes in [LOGO_JPEG, GLOW_SOFT_JPEG, GLOW_FAINT_JPEG] {
		let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).unwrap();
		assert_eq!((img.width(), img.height()), (96, 96));
		let max = img.to_rgb8().pixels().flat_map(|p| p.0).max().unwrap();
		assert!(max < 200, "tiles are dimmed ({max})");
	}
}

#[test]
fn photo_mode_settings() {
	assert_eq!(IdleMode::parse("photos"), IdleMode::Photos);
	let mut s = settings_from(r#"{"version":"2.16.9","sleep_timeout_minutes":5,"idle_mode":"photos","idle_settings_version":1}"#);
	assert!(!migrate_idle_settings(&mut s));
	assert_eq!(s.idle_mode, "photos");
	assert_eq!(s.idle_photo_seconds, 30, "missing photo time defaults to 30 s");
	assert!(!s.idle_photo_shuffle, "order by default");
	// An older file gets the photo defaults too and nothing else changes.
	let old = settings_from(r#"{"version":"2.16.8","brightness":61,"sleep_timeout_minutes":0}"#);
	assert_eq!((old.idle_photo_seconds, old.idle_photo_shuffle, old.brightness), (30, false, 61));
	let defaults = crate::store::Settings::default();
	assert_eq!((defaults.idle_photo_seconds, defaults.idle_photo_shuffle), (30, false));
}

#[test]
fn wake_from_photos_swallows_the_press() {
	let t = Instant::now();
	let core = IdleCore::default();
	core.begin_idle("99-A", IdleState::Photos);
	assert_eq!(core.press("99-A", 4, true, t), PressOutcome::Wake(IdleState::Photos));
	assert_eq!(core.press("99-A", 4, false, t), PressOutcome::Swallow);
	assert_eq!(core.press("99-A", 4, true, t), PressOutcome::Pass);
}
