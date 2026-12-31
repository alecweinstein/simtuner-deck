//! Pure helpers for swapping two instances between slots (drag one key onto another occupied key).
//!
//! Kept free of any app state so the moves can be unit tested: given an instance and the slot it is going to, they work
//! out the instance's new contexts, its new image paths and which image directories have to be renamed.

use crate::shared::{ActionContext, ActionInstance, Context};
use std::path::{Path, PathBuf};

/// Directory holding the custom images of one instance (index 0 is the key itself, 1.. are folder/multi-action children).
pub fn images_dir(images_root: &Path, context: &ActionContext) -> PathBuf {
	images_root
		.join(&context.device)
		.join(&context.profile)
		.join(format!("{}.{}.{}", context.controller, context.position, context.index))
}

fn rebase(path: &mut String, old_dir: &Path, new_dir: &Path) {
	let current = Path::new(path.as_str());
	if let Ok(rest) = current.strip_prefix(old_dir) {
		*path = new_dir.join(rest).to_string_lossy().into_owned();
	}
}

fn relocate_one(instance: &mut ActionInstance, images_root: &Path, destination: &Context, index: u16, moves: &mut Vec<(PathBuf, PathBuf)>) {
	let old_dir = images_dir(images_root, &instance.context);
	instance.context = ActionContext::from_context(destination.clone(), index);
	let new_dir = images_dir(images_root, &instance.context);
	for state in instance.states.iter_mut() {
		rebase(&mut state.image, &old_dir, &new_dir);
		if let Some(image_override) = state.image_override.as_mut() {
			rebase(image_override, &old_dir, &new_dir);
		}
	}
	if old_dir != new_dir {
		moves.push((old_dir, new_dir));
	}
}

/// Re-homes `instance` (and its children) at `destination`, keeping action, settings, states and custom images.
/// Returns the relocated instance and the `(old, new)` image directories that have to be renamed to match.
pub fn relocate(instance: &ActionInstance, images_root: &Path, destination: &Context) -> (ActionInstance, Vec<(PathBuf, PathBuf)>) {
	let mut new = instance.clone();
	let mut moves = vec![];
	relocate_one(&mut new, images_root, destination, 0, &mut moves);
	if let Some(children) = new.children.as_mut() {
		for child in children.iter_mut() {
			let index = child.context.index;
			relocate_one(child, images_root, destination, index, &mut moves);
		}
	}
	(new, moves)
}

/// Whether two slots can be swapped: same device, page and controller type, and not the same slot.
pub fn check_swap(source: &Context, destination: &Context) -> bool {
	source.device == destination.device && source.profile == destination.profile && source.controller == destination.controller && source.position != destination.position
}

/// Renames the image directories of a swap without either side overwriting the other: everything moves aside into
/// a staging directory first and is then moved into its final place.
pub fn swap_dirs(images_root: &Path, moves: &[(PathBuf, PathBuf)]) {
	let staging = images_root.join(format!(".swap-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&staging);
	let mut staged = vec![];
	for (n, (old, new)) in moves.iter().enumerate() {
		if old.is_dir() {
			let _ = std::fs::create_dir_all(&staging);
			let tmp = staging.join(n.to_string());
			if std::fs::rename(old, &tmp).is_ok() {
				staged.push((tmp, new.clone()));
			}
		}
	}
	// Anything already sitting at a destination that wasn't swapped in is stale; the swapped-in images win.
	for (_, new) in &staged {
		let _ = std::fs::remove_dir_all(new);
	}
	for (tmp, new) in staged {
		if let Some(parent) = new.parent() {
			let _ = std::fs::create_dir_all(parent);
		}
		let _ = std::fs::rename(&tmp, &new);
	}
	let _ = std::fs::remove_dir_all(&staging);
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared::{Action, ActionState};

	fn ctx(controller: &str, position: u8) -> Context {
		Context {
			device: "dev".into(),
			profile: "prof".into(),
			controller: controller.into(),
			position,
		}
	}

	fn instance(root: &Path, controller: &str, position: u8, name: &str, children: usize) -> ActionInstance {
		let context = ActionContext::from_context(ctx(controller, position), 0);
		let dir = images_dir(root, &context);
		let mut action: Action = serde_json::from_str(r#"{"Name":"n","UUID":"u","States":[],"Icon":"i"}"#).unwrap();
		action.uuid = name.to_owned();
		let state = ActionState {
			image: dir.join("a.png").to_string_lossy().into_owned(),
			image_override: Some(dir.join("b.png").to_string_lossy().into_owned()),
			text: name.to_owned(),
			..Default::default()
		};
		let kids = (0..children)
			.map(|i| {
				let cc = ActionContext::from_context(ctx(controller, position), i as u16 + 1);
				let cdir = images_dir(root, &cc);
				ActionInstance {
					action: action.clone(),
					context: cc,
					states: vec![ActionState {
						image: cdir.join("c.png").to_string_lossy().into_owned(),
						..Default::default()
					}],
					current_state: 0,
					settings: serde_json::json!({}),
					children: None,
				}
			})
			.collect::<Vec<_>>();
		ActionInstance {
			action,
			context,
			states: vec![state],
			current_state: 0,
			settings: serde_json::json!({ "name": name }),
			children: if children > 0 { Some(kids) } else { None },
		}
	}

	#[test]
	fn check_swap_rules() {
		assert!(check_swap(&ctx("Keypad", 1), &ctx("Keypad", 2)));
		assert!(!check_swap(&ctx("Keypad", 1), &ctx("Keypad", 1)), "same slot");
		assert!(!check_swap(&ctx("Keypad", 1), &ctx("Encoder", 1)), "cross controller");
		let mut other = ctx("Keypad", 2);
		other.profile = "other".into();
		assert!(!check_swap(&ctx("Keypad", 1), &other), "other page");
	}

	#[test]
	fn relocate_keeps_settings_and_rewrites_images() {
		let root = Path::new("/img");
		let a = instance(root, "Keypad", 1, "a", 0);
		let (moved, moves) = relocate(&a, root, &ctx("Keypad", 5));
		assert_eq!(moved.context.position, 5);
		assert_eq!(moved.context.index, 0);
		assert_eq!(moved.settings["name"], "a");
		assert_eq!(moved.states[0].text, "a");
		assert_eq!(Path::new(&moved.states[0].image), Path::new("/img/dev/prof/Keypad.5.0/a.png"));
		assert_eq!(Path::new(moved.states[0].image_override.as_ref().unwrap()), Path::new("/img/dev/prof/Keypad.5.0/b.png"));
		assert_eq!(moves, vec![(PathBuf::from("/img/dev/prof/Keypad.1.0"), PathBuf::from("/img/dev/prof/Keypad.5.0"))]);
	}

	#[test]
	fn relocate_moves_children_too() {
		let root = Path::new("/img");
		let folder = instance(root, "Keypad", 2, "folder", 2);
		let (moved, moves) = relocate(&folder, root, &ctx("Keypad", 9));
		let children = moved.children.unwrap();
		assert_eq!(children.len(), 2);
		for (i, child) in children.iter().enumerate() {
			assert_eq!(child.context.position, 9);
			assert_eq!(child.context.index, i as u16 + 1);
			assert_eq!(Path::new(&child.states[0].image), Path::new(&format!("/img/dev/prof/Keypad.9.{}/c.png", i + 1)));
		}
		assert_eq!(moves.len(), 3);
	}

	#[test]
	fn foreign_image_paths_are_left_alone() {
		let root = Path::new("/img");
		let mut a = instance(root, "Keypad", 1, "a", 0);
		a.states[0].image = "opendeck/icon.png".into();
		a.states[0].image_override = None;
		let (moved, _) = relocate(&a, root, &ctx("Keypad", 2));
		assert_eq!(moved.states[0].image, "opendeck/icon.png");
	}

	#[test]
	fn swap_dirs_exchanges_directories_on_disk() {
		let root = std::env::temp_dir().join(format!("simdeck-swap-test-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&root);
		let a = instance(&root, "Keypad", 1, "a", 1);
		let b = instance(&root, "Keypad", 2, "b", 0);
		for (inst, tag) in [(&a, "A"), (&b, "B")] {
			let d = images_dir(&root, &inst.context);
			std::fs::create_dir_all(&d).unwrap();
			std::fs::write(d.join("a.png"), tag).unwrap();
			if let Some(children) = &inst.children {
				for c in children {
					let cd = images_dir(&root, &c.context);
					std::fs::create_dir_all(&cd).unwrap();
					std::fs::write(cd.join("c.png"), format!("{tag}-child")).unwrap();
				}
			}
		}
		let (a2, mut moves) = relocate(&a, &root, &ctx("Keypad", 2));
		let (b2, moves_b) = relocate(&b, &root, &ctx("Keypad", 1));
		moves.extend(moves_b);
		swap_dirs(&root, &moves);
		assert_eq!(std::fs::read_to_string(Path::new(&a2.states[0].image)).unwrap(), "A");
		assert_eq!(std::fs::read_to_string(Path::new(&b2.states[0].image)).unwrap(), "B");
		let child = &a2.children.as_ref().unwrap()[0];
		assert_eq!(std::fs::read_to_string(Path::new(&child.states[0].image)).unwrap(), "A-child");
		// Nothing left behind at the old child location of slot 1 beyond what was swapped in.
		assert!(!root.join("dev/prof/Keypad.1.1").exists());
		assert!(!root.join(format!(".swap-{}", std::process::id())).exists());
		let _ = std::fs::remove_dir_all(&root);
	}

	/// Swap two keys and immediately swap them back, several times over: every round has to land exactly where the
	/// previous one left off (contexts, image paths and the files on disk), so reversing a swap always restores it.
	#[test]
	fn swap_then_reverse_repeatedly_restores_layout() {
		let root = std::env::temp_dir().join(format!("simdeck-swap-reverse-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&root);
		let mut slot1 = instance(&root, "Keypad", 1, "a", 1);
		let mut slot2 = instance(&root, "Keypad", 2, "b", 0);
		for (inst, tag) in [(&slot1, "A"), (&slot2, "B")] {
			let d = images_dir(&root, &inst.context);
			std::fs::create_dir_all(&d).unwrap();
			std::fs::write(d.join("a.png"), tag).unwrap();
			std::fs::write(d.join("b.png"), format!("{tag}-user")).unwrap();
		}
		std::fs::create_dir_all(images_dir(&root, &slot1.children.as_ref().unwrap()[0].context)).unwrap();
		std::fs::write(Path::new(&slot1.children.as_ref().unwrap()[0].states[0].image), "A-child").unwrap();

		let art = |inst: &ActionInstance| std::fs::read_to_string(Path::new(inst.states[0].image_override.as_ref().unwrap())).unwrap();
		for round in 0..6 {
			// Drag whatever is on slot 1 onto slot 2 on even rounds, back from slot 2 onto slot 1 on odd rounds.
			let (src, dst) = if round % 2 == 0 { (&slot1, &slot2) } else { (&slot2, &slot1) };
			let (to_dst, mut moves) = relocate(src, &root, &ctx("Keypad", dst.context.position));
			let (to_src, moves_b) = relocate(dst, &root, &ctx("Keypad", src.context.position));
			moves.extend(moves_b);
			swap_dirs(&root, &moves);
			if round % 2 == 0 {
				(slot2, slot1) = (to_dst, to_src);
			} else {
				(slot1, slot2) = (to_dst, to_src);
			}
			let swapped = round % 2 == 0;
			let (expect1, expect2) = if swapped { ("b", "a") } else { ("a", "b") };
			assert_eq!(slot1.settings["name"], expect1, "round {round}");
			assert_eq!(slot2.settings["name"], expect2, "round {round}");
			assert_eq!(slot1.context.position, 1);
			assert_eq!(slot2.context.position, 2);
			assert_eq!(art(&slot1), format!("{}-user", expect1.to_uppercase()), "round {round}: art behind slot 1");
			assert_eq!(art(&slot2), format!("{}-user", expect2.to_uppercase()), "round {round}: art behind slot 2");
			let folder = if swapped { &slot2 } else { &slot1 };
			assert_eq!(std::fs::read_to_string(Path::new(&folder.children.as_ref().unwrap()[0].states[0].image)).unwrap(), "A-child");
		}
		// Back where it started after an even number of swaps, with nothing left in staging.
		assert!(images_dir(&root, &slot1.context).ends_with("Keypad.1.0"));
		assert!(!root.join(format!(".swap-{}", std::process::id())).exists());
		let _ = std::fs::remove_dir_all(&root);
	}
}
