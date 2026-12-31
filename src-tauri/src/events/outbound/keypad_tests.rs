use super::*;
use crate::shared::{ActionInstance, DeviceInfo, Profile};
use serde_json::{Value, json};

struct Fixture {
	device: String,
	plugin: String,
	dir: std::path::PathBuf,
}

fn instance(device: &str, profile: &str, position: u8, plugin: &str, uuid: &str, settings: Value) -> ActionInstance {
	serde_json::from_value(json!({
		"action": {"name": uuid, "uuid": uuid, "plugin": plugin, "states": []},
		"context": format!("{device}.{profile}.Keypad.{position}.0"),
		"states": [serde_json::to_value(crate::shared::ActionState::default()).unwrap()],
		"current_state": 0,
		"settings": settings,
		"children": null
	}))
	.unwrap()
}

impl Fixture {
	async fn new(name: &str) -> Self {
		let device = format!("tt-{name}");
		let plugin = format!("test-plugin-{name}");
		let dir = std::env::temp_dir().join(format!("simdeck-held-{}-{name}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		crate::shared::TEST_CONFIG_DIR.with(|d| *d.borrow_mut() = Some(dir.clone()));
		let mut settings = crate::store::Settings::default();
		settings.autofocus_sim = false;
		crate::store::Store::new("settings", &dir, settings).unwrap().save().unwrap();

		crate::shared::DEVICES.insert(
			device.clone(),
			DeviceInfo {
				id: device.clone(),
				plugin: String::new(),
				name: "Test deck".into(),
				rows: 3,
				columns: 6,
				encoders: 1,
				touchpoints: 0,
				infobars: 0,
				r#type: 0,
			},
		);

		let mut keys = vec![None; 18];
		keys[9] = Some(instance(
			&device,
			"GSPro",
			9,
			&plugin,
			crate::simfocus::INPUT_SIMULATION_UUID,
			json!({"down":"[k(RightArrow,p)]","up":"[k(RightArrow,r)]"}),
		));
		keys[16] = Some(instance(
			&device,
			"GSPro",
			16,
			&plugin,
			"com.amansprojects.starterpack.switchprofile",
			json!({"profile":"GSPro 2"}),
		));
		let mut dial = instance(
			&device,
			"GSPro",
			0,
			&plugin,
			crate::simfocus::INPUT_SIMULATION_UUID,
			json!({"down":"[k(RightArrow,p)]","up":"[k(RightArrow,r)]"}),
		);
		dial.context.controller = "Encoder".into();

		let mut other = vec![None; 18];
		other[9] = Some(instance(
			&device,
			"GSPro 2",
			9,
			&plugin,
			crate::simfocus::INPUT_SIMULATION_UUID,
			json!({"down":"[k(uni('a'),c)]","up":""}),
		));

		let profiles = dir.join("profiles");
		crate::store::profiles::insert_test_profile(
			&device,
			Profile { id: "GSPro".into(), keys, sliders: vec![Some(dial)], infobars: vec![], stale: false },
			&profiles,
		)
		.await;
		crate::store::profiles::insert_test_profile(
			&device,
			Profile { id: "GSPro 2".into(), keys: other, sliders: vec![None], infobars: vec![], stale: false },
			&profiles,
		)
		.await;
		crate::store::profiles::DEVICE_STORES
			.write()
			.await
			.set_selected_profile(&device, "GSPro".into())
			.unwrap();
		Self { device, plugin, dir }
	}

	async fn down(&self, key: u8) {
		let locks = acquire_locks_mut().await;
		key_down_locked(&self.device, key, locks).await.unwrap();
	}

	async fn up(&self, key: u8) {
		crate::events::inbound::devices::key_up(crate::events::inbound::PayloadEvent {
			payload: crate::events::inbound::devices::PressPayload {
				device: self.device.clone(),
				position: key,
			},
		})
		.await
		.unwrap();
	}

	async fn events(&self) -> Vec<Value> {
		crate::events::outbound::take_queued_for_test(&self.plugin).await
	}

	async fn finish(self) {
		release_device(&self.device).await;
		crate::shared::DEVICES.remove(&self.device);
		crate::device_sleep::deregister_device(&self.device);
		let _ = self.events().await;
		crate::shared::TEST_CONFIG_DIR.with(|d| *d.borrow_mut() = None);
		let _ = std::fs::remove_dir_all(&self.dir);
	}
}

fn names(events: &[Value]) -> Vec<String> {
	events.iter().map(|e| e["event"].as_str().unwrap().to_owned()).collect()
}

fn assert_original_release(f: &Fixture, event: &Value) {
	assert_eq!(event["event"], "keyUp");
	assert_eq!(event["action"], crate::simfocus::INPUT_SIMULATION_UUID);
	assert_eq!(event["context"], format!("{}.GSPro.Keypad.9.0", f.device));
	assert_eq!(event["payload"]["settings"]["up"], "[k(RightArrow,r)]");
}

#[tokio::test]
async fn profile_switch_releases_original_action_before_disappearing() {
	let f = Fixture::new("switch").await;
	f.down(9).await;
	crate::events::frontend::profiles::set_selected_profile(f.device.clone(), "GSPro 2".into())
		.await
		.unwrap();
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyUp", "willDisappear", "willDisappear", "willDisappear", "willAppear", "titleParametersDidChange"]);
	assert_original_release(&f, &events[1]);

	f.up(9).await;
	assert!(f.events().await.is_empty(), "late physical release must not send a duplicate");
	f.finish().await;
}

#[tokio::test]
async fn release_after_unannounced_profile_change_goes_to_original_action() {
	let f = Fixture::new("fallback").await;
	f.down(9).await;
	crate::store::profiles::DEVICE_STORES
		.write()
		.await
		.set_selected_profile(&f.device, "GSPro 2".into())
		.unwrap();
	f.up(9).await;
	f.up(9).await;
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyUp"]);
	assert_original_release(&f, &events[1]);
	assert!(!has_pending_input(&f.device, 9));
	f.finish().await;
}

#[tokio::test]
async fn overlapping_more_and_aim_right_releases_held_input() {
	let f = Fixture::new("overlap").await;
	// The Sim Deck driver reports changes in key order: pressing Aim Right (9)
	// while holding More (16) produces Aim Right down followed by More up.
	f.down(16).await;
	f.down(9).await;
	f.up(16).await;
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyDown", "keyUp"]);
	assert_eq!(events[2]["action"], "com.amansprojects.starterpack.switchprofile");

	crate::events::frontend::profiles::set_selected_profile(f.device.clone(), "GSPro 2".into())
		.await
		.unwrap();
	let events = f.events().await;
	assert_original_release(&f, &events[0]);
	f.up(9).await;
	assert!(f.events().await.is_empty());

	// A repeated press of the same key releases the earlier press first.
	crate::events::frontend::profiles::set_selected_profile(f.device.clone(), "GSPro".into())
		.await
		.unwrap();
	f.events().await;
	f.down(9).await;
	f.down(9).await;
	f.up(9).await;
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyUp", "keyDown", "keyUp"]);
	assert_original_release(&f, &events[1]);
	assert_original_release(&f, &events[3]);
	f.finish().await;
}

#[tokio::test]
async fn disconnect_releases_held_key_and_dial() {
	let f = Fixture::new("disconnect").await;
	f.down(9).await;
	crate::events::outbound::encoder::dial_press(&f.device, "dialDown", 0).await.unwrap();
	crate::events::inbound::devices::deregister_device(
		"",
		crate::events::inbound::PayloadEvent {
			payload: f.device.clone(),
		},
	)
	.await
	.unwrap();
	let events = f.events().await;
	let releases: Vec<_> = events.iter().filter(|e| e["event"] == "keyUp" || e["event"] == "dialUp").collect();
	assert_eq!(releases.len(), 2);
	let first_disappear = events.iter().position(|e| e["event"] == "willDisappear").unwrap();
	let last_release = events.iter().rposition(|e| e["event"] == "keyUp" || e["event"] == "dialUp").unwrap();
	assert!(last_release < first_disappear);
	assert!(!has_pending_input(&f.device, 9));
	f.finish().await;
}

#[tokio::test]
async fn sleep_releases_held_key_and_filters_do_not_swallow_pending_release() {
	let f = Fixture::new("sleep").await;
	f.down(9).await;
	crate::device_sleep::sleep_device(f.device.clone()).await.unwrap();
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyUp"]);
	assert_original_release(&f, &events[1]);
	f.up(9).await;
	assert!(f.events().await.is_empty());

	// If the deck became idle without clearing the press, the physical release
	// still reaches the original action.
	f.down(9).await;
	crate::device_sleep::mark_idle_for_test(&f.device);
	f.up(9).await;
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyUp"]);
	assert_original_release(&f, &events[1]);

	f.down(9).await;
	crate::device_test::set_capture_for_test(&f.device, true);
	f.up(9).await;
	crate::device_test::set_capture_for_test(&f.device, false);
	let events = f.events().await;
	assert_eq!(names(&events), ["keyDown", "keyUp"]);
	assert_original_release(&f, &events[1]);
	f.finish().await;
}

#[tokio::test]
async fn forced_release_does_not_trigger_navigation() {
	let f = Fixture::new("navigation").await;
	f.down(16).await;
	release_device(&f.device).await;
	f.up(16).await;
	assert_eq!(names(&f.events().await), ["keyDown"]);
	f.finish().await;
}
