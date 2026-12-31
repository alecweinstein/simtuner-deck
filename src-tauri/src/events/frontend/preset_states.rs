//! Applies a sidebar preset (settings + key art taken from a bundled Sim Deck profile) to a new action instance.
//!
//! Kept free of app types so the merge rules can be unit-tested on their own.

/// The instance's states: the action's default states, with the preset's states laid over them index by index.
///
/// The number of states always matches the action's manifest; extra preset states are ignored and missing ones fall
/// back to the action's defaults. With no preset (or an empty one), the defaults are used unchanged.
pub fn merge_states<T: Clone>(defaults: &[T], preset: Option<Vec<T>>) -> Vec<T> {
	let Some(preset) = preset.filter(|states| !states.is_empty()) else {
		return defaults.to_vec();
	};
	let mut preset = preset.into_iter();
	defaults.iter().map(|default| preset.next().unwrap_or_else(|| default.clone())).collect()
}

/// The instance's settings: the preset's settings object, or an empty object when there is none (or it isn't an object).
pub fn initial_settings(preset: Option<serde_json::Value>) -> serde_json::Value {
	match preset {
		Some(value @ serde_json::Value::Object(_)) => value,
		_ => serde_json::Value::Object(serde_json::Map::new()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn no_preset_keeps_defaults() {
		assert_eq!(merge_states(&["a", "b"], None), vec!["a", "b"]);
		assert_eq!(merge_states(&["a", "b"], Some(vec![])), vec!["a", "b"]);
	}

	#[test]
	fn preset_overrides_by_index_and_keeps_state_count() {
		assert_eq!(merge_states(&["a", "b"], Some(vec!["x"])), vec!["x", "b"]);
		assert_eq!(merge_states(&["a"], Some(vec!["x", "y"])), vec!["x"]);
		assert_eq!(merge_states(&["a", "b"], Some(vec!["x", "y"])), vec!["x", "y"]);
	}

	#[test]
	fn settings_must_be_an_object() {
		let empty = serde_json::json!({});
		assert_eq!(initial_settings(None), empty);
		assert_eq!(initial_settings(Some(serde_json::Value::Null)), empty);
		assert_eq!(initial_settings(Some(serde_json::json!([1, 2]))), empty);
		let settings = serde_json::json!({ "down": "[k(ctrl,p),k(uni('m'),c),k(ctrl,r)]" });
		assert_eq!(initial_settings(Some(settings.clone())), settings);
	}
}
