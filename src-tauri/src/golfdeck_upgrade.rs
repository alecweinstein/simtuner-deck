//! Brings a deck's existing Golf Deck pages up to the bundled pack after a Sim Deck update, without
//! losing what the user changed (Sim Deck 2.16.3).
//!
//! The rule every step follows: a page, or a key slot, is only replaced, removed or overwritten while it
//! is still exactly as a Sim Deck release shipped it. That is decided by fingerprint against
//! `assets/shipped-pages.json` (every page and key slot of every release since 2.14.3, built by
//! `scripts/shipped_pages.py`). A page the user edited is left as it is; new pages are only added when
//! they are new since the pack this deck last had, so a page the user deleted is not put back. Every file
//! that changes is copied to `golfdeck-backups/<device>/<set>/` first.
//!
//! Everything here is plain file work with no Tauri state, so it is unit-tested directly.
//! `golfdeck::seed` decides when to run it and refreshes the loaded pages afterwards.

use crate::golfdeck_seed::{GOLF_HOME, rewrite_device_ids};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Context;
use sha2::{Digest, Sha256};

pub const GOLF_HOME_FILE: &str = "Golf Home.json";
/// Bump when the bundled profile pack changes so devices re-run the sync, and regenerate
/// assets/shipped-pages.json with the new pack as this set (see scripts/shipped_pages.py).
/// 1 was Sim Deck 2.14.3 (7 pages). 2 was 2.14.4 (byte hash, which never matched a resaved file).
/// 3 compares Golf Home semantically and fills the new sim keys.
/// 4 (2.14.6) adds Sim Tuner Replay, the new Sim Tuner keys, the PurePlay
/// Heat Map / Green Grid swap, and adaptive strip tiles on every page.
/// 5 (2.14.7) makes Golf Home's strip Sim Tuner logo / CPU temp / GPU temp.
/// 6 (2.14.8) adds the Golf Home info keys (time, date, weather, launch
/// monitor, today's shots) in bottom-row slots 12–16 that are empty.
/// 7 (2.14.11) replaces the Sim Tuner and Sim Tuner Replay pages with the
/// menu-led Sim Tuner pages (old copies backed up under set7/) and adds the
/// Sim Tuner Play / Simulator / Device sub-pages.
/// 8 (2.14.12) turns Sim Tuner's Play key into Practice Range (Alt+2 + the
/// Sim Tuner Range page), retires the 2.14.11 Sim Tuner Play page (backed up
/// under set8/, replaced by Sim Tuner Range and Sim Tuner Neon Links) and
/// recolours the Infinite Tees Eye Height keys when they are unmodified.
/// 9 (2.14.14) replaces the Range and Neon Links pages (Session key, Range
/// / Neon Links switch keys at 12/13; old copies backed up under set9/).
/// 10 (2.14.15) replaces the Range page to add the Camera Replay key on 4
/// (old copy backed up under set10/); every other page is untouched.
/// 11 (2.14.18) replaces the Range and Neon Links pages: Fullscreen moves to
/// key 9 and the live Face Impact key takes key 10 on both, plus the Camera
/// Replay key on Neon Links (old copies backed up under set11/).
/// 12 (2.14.19) adds the Square Golf page and retires TGC 2019: Golf Home's
/// TGC 2019 key becomes the Square Golf key (unless Square Golf is already
/// on Golf Home) and the TGC 2019 / TGC 2019 2 pages are removed (backed up
/// under set12/).
/// Since 2.16.3 every replace / retire / overwrite above only happens to a page or slot that is still as
/// shipped; edited ones are kept.
/// 13 (2.16.8) updates the Muni Golf page to Muni's current hotkeys (Mulligan is Left Ctrl, Club Up / Down are
/// W / Q, Preview F3, Flyover O, Reset Aim A, the heat map Y) and adds the Muni Golf 2 page (zoom, speed up,
/// putter, next hole, skip flyover, tee shift, move ball, previous / next player, ball / aim view, hide HUD).
/// An unedited Muni Golf page is replaced (old copy backed up under set13/); an edited one is kept.
/// 14 (2.16.10) changes the GSPro Aim Point key (key 10 on the GSPro page) from F3 to J (GSPro Shot Cam), which
/// gives a better aim point. Only that key is updated, and only while it is still the Aim Point key exactly as a
/// release shipped it (F3); a key the user changed or moved is left as it is, even on an otherwise edited GSPro
/// page. The old page is backed up under set14/.
/// 15 adds the ShotForge and ShotForge 2 pages (ShotForge's in-app keyboard shortcuts: aim arrows, R reset aim,
/// Space fast-forward, H heatmap, V flyover, T replay, M mulligan, C concede, =/+ and - mini map zoom, F free-fly,
/// Esc cancel; page 2 has the free-fly movement keys W / S / A / D / E / Q and Shift). Golf Home is unchanged
/// because it has no empty key for a ShotForge tile.
/// 16 (2.16.11) puts ShotForge on Golf Home: the ShotForge key takes the Sim Tuner key's place on the top row
/// (key 3 as shipped) and the Sim Tuner key moves to the ProTee Play key's place (key 7 as shipped), so ProTee
/// Play no longer has a Golf Home tile. The ProTee Play pages stay in the pack. On a Golf Home the user edited,
/// the ShotForge key goes wherever the Sim Tuner key is and the Sim Tuner key goes wherever the ProTee Play key
/// is; a Sim Tuner or ProTee Play key the user removed is not put back. The old page is backed up under set16/.
/// 17 (2.16.12) swaps the Golf Home tile colours of ShotForge and FSX Play: the ShotForge key (key 3 as shipped)
/// becomes blue and the FSX Play key (key 9 as shipped) becomes red. Only a key that still shows the icon
/// 2.16.11 shipped for it gets the new icon; a key the user gave its own icon, or removed, is left as it is.
/// The old page is backed up under set17/.
/// 18 (2.16.14) updates the ShotForge pages to ShotForge's current hotkeys and puts Club Up, Club Down and
/// Putter on the first page; Flyover, Heatmap and Concede move to ShotForge 2, which also gets Green Grid.
/// Only keys still as shipped at their original positions change. The old pages are backed up under set18/.
/// 19 (2.16.15) changes the Muni Golf Mulligan key from Left Ctrl (or Ctrl+N from the first unreleased 2.16.15 build) to Ctrl+M and shows a big M like the other
/// mulligan keys. Only a Mulligan key still as shipped changes; a key the user edited or removed is left alone.
/// The old page is backed up under set19/.
pub const PROFILE_SET: u32 = 19;
/// GSPro Aim Point key slot, and the F3 binding it had before set 14.
const SET14_GSPRO_AIM_SLOT: usize = 10;
const SET14_GSPRO_AIM_OLD_DOWN: &str = "[k(F3,c)]";
/// Pages set 13 replaces outright (after a backup), when unedited.
const SET13_REPLACED: &[&str] = &["Muni Golf"];
/// Pages set 12 removes (after a backup), when unedited.
const SET12_RETIRED: &[&str] = &["TGC 2019", "TGC 2019 2"];
/// The sim set 12 retires from Golf Home, and the sim that takes its key.
const SET12_OLD_SIM: &str = "TGC 2019";
const SET12_NEW_SIM: &str = "Square Golf";
/// Set 16: the Golf Home keys that ShotForge and Sim Tuner move between.
const SET16_SHOTFORGE: &str = "ShotForge";
const SET16_SIM_TUNER: &str = "Sim Tuner";
const SET16_PROTEE: &str = "ProTee Play";
/// Pages set 11 replaces outright (after a backup), when unedited.
const SET11_REPLACED: &[&str] = &["Sim Tuner Range", "Sim Tuner Neon Links"];
/// Pages set 10 replaces outright (after a backup), when unedited.
const SET10_REPLACED: &[&str] = &["Sim Tuner Range"];
/// Pages set 9 replaces outright (after a backup), when unedited.
const SET9_REPLACED: &[&str] = &["Sim Tuner Range", "Sim Tuner Neon Links"];
/// 2.14.11 pages that set 8 removes (after a backup), when unedited.
const SET8_RETIRED: &[&str] = &["Sim Tuner Play"];
/// Infinite Tees Eye Height keys (Alt+1..4).
const SET8_IT_EYE_SLOTS: [usize; 4] = [12, 13, 14, 15];
/// The orange Eye Height key images every pack up to 2.14.11 shipped.
/// Loaded at runtime from the private artwork files (see `artwork`), not compiled in.
#[cfg(test)]
const IT_EYE_OLD_IMAGES: &str = include_str!("../assets/it-eye-height-orange.json");
/// Pages set 7 replaces outright (after a backup), when unedited.
const SET7_REPLACED: &[&str] = &["Sim Tuner", "Sim Tuner Replay"];
/// Golf Home slots set 6 fills, only when empty.
const SET6_GOLF_HOME_SLOTS: [usize; 5] = [12, 13, 14, 15, 16];
/// Pages whose strip slots set 5 replaces with the bundled tiles.
const SET5_STRIP_PROFILES: &[&str] = &[GOLF_HOME];
const STRIP_UUID_PREFIX: &str = "com.simtuner.golfdeck.strip.";
const STRIP_POSITIONS: [usize; 3] = [5, 11, 17];
/// Main-grid keys that set 4 fills in or swaps. A slot is only replaced when it
/// is empty or still holds the binding 2.14.5 shipped (listed below), so keys
/// the user reassigned are kept.
const SET4_KEYS: &[(&str, &[usize])] = &[
	("Sim Tuner", &[2, 3, 4, 10, 12, 13, 14, 15]),
	("PurePlay", &[14]),
	("PurePlay 2", &[0]),
];
/// (profile, position, Simulate Input "down") that 2.14.5 shipped and set 4 replaces.
const SET4_OLD_BINDINGS: &[(&str, usize, &str)] = &[("PurePlay", 14, "[k(uni('g'),c)]"), ("PurePlay 2", 0, "[k(uni('y'),c)]")];
/// Unmodified Golf Home shipped in Sim Deck 2.14.3, before OpenDeck re-saves it.
/// Loaded at runtime from the private artwork files (see `artwork`), not compiled in.
#[cfg(test)]
pub const GOLF_HOME_V1: &str = include_str!("../assets/golf-home-2.14.3.json");
const SWITCH_PROFILE_UUID: &str = "com.amansprojects.starterpack.switchprofile";
/// Profile names that were already on Golf Home in 2.14.3. Newer switch keys are the ones we merge in.
const V1_HOME_PROFILES: &[&str] = &["GSPro", "PurePlay", "Muni Golf", "Sim Tuner"];
const SHIPPED_PAGES: &str = include_str!("../assets/shipped-pages.json");

// ---------------------------------------------------------------------------------------------------
// Fingerprints: what "still as shipped" means.
// ---------------------------------------------------------------------------------------------------

/// Fields of a key state the user can change in the editor (besides image_override / text_override),
/// with OpenDeck's defaults for a missing field. `image` and `text` are left out on purpose: plugins
/// rewrite those at runtime (live tiles), so they say nothing about the user.
const STATE_FIELDS: &[(&str, &str)] = &[
	("image_scale", "100"),
	("background_colour", "\"#000000\""),
	("show", "true"),
	("colour", "\"#FFFFFF\""),
	("stroke_colour", "\"#000000\""),
	("alignment", "\"middle\""),
	("family", "\"Liberation Sans\""),
	("style", "\"Regular\""),
	("size", "16"),
	("stroke_size", "3"),
	("underline", "false"),
];

fn short_hash(bytes: &[u8]) -> String {
	let digest = Sha256::digest(bytes);
	digest.iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// Compact JSON with object keys sorted (matches Python's json.dumps(sort_keys=True, separators=(",", ":"),
/// ensure_ascii=False) for the values pages hold).
fn canonical(value: &serde_json::Value) -> String {
	fn write(value: &serde_json::Value, out: &mut String) {
		match value {
			serde_json::Value::Object(map) => {
				let mut keys: Vec<&String> = map.keys().collect();
				keys.sort();
				out.push('{');
				for (i, key) in keys.iter().enumerate() {
					if i > 0 {
						out.push(',');
					}
					out.push_str(&serde_json::to_string(key).unwrap_or_default());
					out.push(':');
					write(&map[*key], out);
				}
				out.push('}');
			}
			serde_json::Value::Array(items) => {
				out.push('[');
				for (i, item) in items.iter().enumerate() {
					if i > 0 {
						out.push(',');
					}
					write(item, out);
				}
				out.push(']');
			}
			other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
		}
	}
	let mut out = String::new();
	write(value, &mut out);
	out
}

/// Keys on a Golf Deck (3 x 6). OpenDeck trims trailing empty slots, so a shorter array means empty slots.
const DECK_KEYS: usize = 18;

fn looks_like_device_id(value: &str) -> bool {
	let Some((ns, rest)) = value.split_once('-') else {
		return false;
	};
	ns.len() == 2 && ns.chars().all(|c| c.is_ascii_hexdigit()) && !rest.is_empty() && !value.contains("--") && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Device ids in settings are rewritten for each deck (rewrite_device_ids), so they are not an edit:
/// a `device` setting holding a device id (or null) is left out and a full context loses its device.
fn without_device(value: &serde_json::Value) -> serde_json::Value {
	match value {
		serde_json::Value::Object(map) => serde_json::Value::Object(
			map.iter()
				// Filled in per deck (or by the Switch Profile editor): not an edit.
				.filter(|(key, item)| !(key.as_str() == "device" && (item.is_null() || item.as_str().is_some_and(looks_like_device_id))))
				.map(|(key, item)| {
					let item = match (key.as_str(), item) {
						("context", serde_json::Value::String(text)) => {
							let parts: Vec<&str> = text.split('.').collect();
							if parts.len() == 5 && looks_like_device_id(parts[0]) {
								serde_json::Value::String(format!("<device>.{}", parts[1..].join(".")))
							} else {
								item.clone()
							}
						}
						_ => without_device(item),
					};
					(key.clone(), item)
				})
				.collect(),
		),
		serde_json::Value::Array(items) => serde_json::Value::Array(items.iter().map(without_device).collect()),
		other => other.clone(),
	}
}

/// `Keypad.1.0` from either a portable (`Keypad.1.0`) or a live (`device.profile.Keypad.1.0`) context.
fn disk_context(slot: &serde_json::Value) -> Option<String> {
	let context = slot.get("context")?.as_str()?;
	let parts: Vec<&str> = context.split('.').collect();
	(parts.len() >= 3).then(|| parts[parts.len() - 3..].join("."))
}

/// An image the user (or the pack) set. A data URL and the file OpenDeck writes it to on save
/// (`images/<device>/<page>/<context>/0-user.png`) give the same key.
fn image_key(image: Option<&str>, slot: &serde_json::Value, images: Option<&Path>) -> String {
	use base64::Engine;
	let Some(image) = image else {
		return "none".to_owned();
	};
	if image.starts_with("data:") && image.contains('/') && image.contains(',') {
		if let Some((_, data)) = image.split_once(";base64,") {
			return match base64::engine::general_purpose::STANDARD.decode(data) {
				Ok(bytes) => format!("img:{}", short_hash(&bytes)),
				Err(_) => format!("str:{}", short_hash(image.as_bytes())),
			};
		}
		return format!("img:{}", short_hash(image.split_once(',').map(|(_, data)| data).unwrap_or("").as_bytes()));
	}
	if image.chars().next().is_some_and(|c| c.is_ascii_digit()) {
		if let (Some(images), Some(context)) = (images, disk_context(slot))
			&& let Ok(bytes) = fs::read(images.join(context).join(image))
		{
			return format!("img:{}", short_hash(&bytes));
		}
		return format!("missing:{image}");
	}
	format!("str:{}", short_hash(image.replace('\\', "/").as_bytes()))
}

fn state_key(state: &serde_json::Value, slot: &serde_json::Value, images: Option<&Path>) -> String {
	let text = match state.get("text_override") {
		Some(serde_json::Value::String(text)) if !text.is_empty() => serde_json::Value::String(text.clone()),
		_ => serde_json::Value::Null,
	};
	let mut parts = vec![
		format!("i={}", image_key(state.get("image_override").and_then(|v| v.as_str()), slot, images)),
		format!("t={}", canonical(&text)),
	];
	for (field, default) in STATE_FIELDS {
		let value = match state.get(*field) {
			None => (*default).to_owned(),
			Some(serde_json::Value::String(text)) if matches!(*field, "size" | "stroke_size") => text.trim().parse::<u64>().map(|n| n.to_string()).unwrap_or_else(|_| canonical(&serde_json::Value::String(text.clone()))),
			Some(value) => canonical(value),
		};
		parts.push(format!("{field}={value}"));
	}
	parts.join(";")
}

/// Fingerprint of one key slot: its action, settings, children and look. "-" for an empty slot.
pub fn slot_fingerprint(slot: &serde_json::Value, images: Option<&Path>) -> String {
	let uuid = slot.get("action").and_then(|action| action.get("uuid")).and_then(|uuid| uuid.as_str()).unwrap_or("").trim();
	if uuid.is_empty() {
		return "-".to_owned();
	}
	let children = match slot.get("children").and_then(|children| children.as_array()) {
		Some(children) => format!("[{}]", children.iter().map(|child| slot_fingerprint(child, images)).collect::<Vec<_>>().join(",")),
		None => "null".to_owned(),
	};
	let states = slot
		.get("states")
		.and_then(|states| states.as_array())
		.map(|states| states.iter().map(|state| state_key(state, slot, images)).collect::<Vec<_>>().join("/"))
		.unwrap_or_default();
	let settings = canonical(&without_device(slot.get("settings").unwrap_or(&serde_json::Value::Null)));
	short_hash(format!("u={uuid}\ns={settings}\nc={children}\nst={states}").as_bytes())
}

fn field_fingerprints(page: &serde_json::Value, field: &str, images: Option<&Path>) -> Vec<String> {
	let Some(slots) = page.get(field).and_then(|slots| slots.as_array()) else {
		return Vec::new();
	};
	let mut out: Vec<String> = slots.iter().map(|slot| slot_fingerprint(slot, images)).collect();
	while out.last().is_some_and(|fp| fp == "-") {
		out.pop();
	}
	out
}

/// Fingerprint of a whole page (keys, sliders, infobars).
pub fn page_fingerprint(page: &serde_json::Value, images: Option<&Path>) -> String {
	let text = ["keys", "sliders", "infobars"].iter().map(|field| field_fingerprints(page, field, images).join(",")).collect::<Vec<_>>().join("|");
	short_hash(text.as_bytes())
}

/// Every page and key slot the shipped packs contained (assets/shipped-pages.json).
#[derive(Default, Debug)]
pub struct ShippedIndex {
	introduced: HashMap<String, u32>,
	pages: HashMap<String, HashSet<String>>,
	slots: HashMap<String, HashMap<usize, HashSet<String>>>,
}

static BUNDLED_INDEX: LazyLock<ShippedIndex> = LazyLock::new(|| {
	ShippedIndex::parse(SHIPPED_PAGES).unwrap_or_else(|error| {
		// An unreadable index means nothing counts as unedited: nothing is replaced or removed.
		log::error!("shipped-pages.json unreadable ({error:#}); existing pages will not be replaced");
		ShippedIndex::default()
	})
});

impl ShippedIndex {
	pub fn bundled() -> &'static ShippedIndex {
		&BUNDLED_INDEX
	}

	pub fn parse(text: &str) -> Result<Self, anyhow::Error> {
		let root: serde_json::Value = serde_json::from_str(text)?;
		let mut index = ShippedIndex::default();
		for (name, set) in root.get("introduced").and_then(|v| v.as_object()).context("no introduced")? {
			index.introduced.insert(name.clone(), set.as_u64().unwrap_or(0) as u32);
		}
		for (name, fps) in root.get("pages").and_then(|v| v.as_object()).context("no pages")? {
			let set = fps.as_object().map(|fps| fps.keys().cloned().collect()).unwrap_or_default();
			index.pages.insert(name.clone(), set);
		}
		for (name, by_index) in root.get("slots").and_then(|v| v.as_object()).context("no slots")? {
			let mut slots = HashMap::new();
			for (position, fps) in by_index.as_object().into_iter().flatten() {
				if let Ok(position) = position.parse::<usize>() {
					slots.insert(position, fps.as_object().map(|fps| fps.keys().cloned().collect()).unwrap_or_default());
				}
			}
			index.slots.insert(name.clone(), slots);
		}
		Ok(index)
	}

	/// Records a page as shipped in `set` (tests, and anything that wants to extend the index).
	pub fn add_page(&mut self, name: &str, set: u32, page: &serde_json::Value) {
		let introduced = self.introduced.entry(name.to_owned()).or_insert(set);
		*introduced = (*introduced).min(set);
		self.pages.entry(name.to_owned()).or_default().insert(page_fingerprint(page, None));
		let slots = self.slots.entry(name.to_owned()).or_default();
		let keys = page.get("keys").and_then(|keys| keys.as_array()).cloned().unwrap_or_default();
		for position in 0..keys.len().max(DECK_KEYS) {
			let fingerprint = keys.get(position).map(|slot| slot_fingerprint(slot, None)).unwrap_or_else(|| "-".to_owned());
			slots.entry(position).or_default().insert(fingerprint);
		}
	}

	pub fn introduced(&self, name: &str) -> Option<u32> {
		self.introduced.get(name).copied()
	}

	pub fn has_page_fingerprint(&self, name: &str, fingerprint: &str) -> bool {
		self.pages.get(name).is_some_and(|fps| fps.contains(fingerprint))
	}

	pub fn has_slot_fingerprint(&self, name: &str, position: usize, fingerprint: &str) -> bool {
		self.slots.get(name).and_then(|slots| slots.get(&position)).is_some_and(|fps| fps.contains(fingerprint))
	}
}

/// What a merge step knows about the page it is changing.
pub struct PageCtx<'a> {
	pub profile: &'a str,
	pub shipped: &'a ShippedIndex,
	/// `images/<device>/<page>`, where OpenDeck keeps the page's key images.
	pub images: Option<PathBuf>,
	/// Pages this run would have removed but kept because the user edited them.
	pub kept: &'a [String],
	/// Edited pages a step left alone (for the log / report).
	pub notes: RefCell<Vec<String>>,
	/// The page was as shipped when this run started; changes made by earlier steps of the same run
	/// do not make it the user's.
	pub pristine: bool,
}

impl<'a> PageCtx<'a> {
	pub fn new(profile: &'a str, shipped: &'a ShippedIndex, images: Option<PathBuf>, kept: &'a [String]) -> Self {
		Self { profile, shipped, images, kept, notes: RefCell::new(Vec::new()), pristine: false }
	}

	/// The page is exactly as some release shipped it (the user never edited it).
	pub fn page_is_shipped(&self, page: &serde_json::Value) -> bool {
		self.pristine || self.shipped.has_page_fingerprint(self.profile, &page_fingerprint(page, self.images.as_deref()))
	}

	/// The slot is exactly as some release shipped this page's slot at `position` (empty included).
	pub fn slot_is_shipped(&self, position: usize, slot: &serde_json::Value) -> bool {
		self.shipped.has_slot_fingerprint(self.profile, position, &slot_fingerprint(slot, self.images.as_deref()))
	}
}

// ---------------------------------------------------------------------------------------------------
// The upgrade run.
// ---------------------------------------------------------------------------------------------------

pub struct Upgrade<'a> {
	/// `profiles/<device>`.
	pub dest: &'a Path,
	/// The bundled pack (resources/golfdeck-profiles).
	pub bundled: &'a Path,
	pub device_id: &'a str,
	/// `golfdeck-backups/<device>`.
	pub backups: &'a Path,
	/// `images/<device>`.
	pub images: Option<&'a Path>,
	/// Profile set this deck last had applied (golfdeck-seed.json), 0 when unknown (then every missing
	/// bundled page is added, as before 2.16.3).
	pub applied: u32,
	pub shipped: &'a ShippedIndex,
}

#[derive(Debug, Default)]
pub struct UpgradeReport {
	/// Pages added because they are new since the deck's last pack.
	pub added: Vec<String>,
	/// Pages missing from the deck that were not new (the user removed them): not added back.
	pub not_readded: Vec<String>,
	pub golf_home: &'static str,
	/// Pages changed in place (each backed up first).
	pub updated: Vec<String>,
	/// Unedited pages the pack retired (each backed up first).
	pub retired: Vec<String>,
	/// Edited pages a step would have replaced or retired, left exactly as they were.
	pub kept: Vec<String>,
}

impl<'a> Upgrade<'a> {
	fn page_images(&self, profile: &str) -> Option<PathBuf> {
		self.images.map(|images| images.join(profile))
	}
}

type MergeFn = fn(&mut serde_json::Value, &serde_json::Value, &PageCtx) -> Vec<usize>;

/// Runs every profile-set step after the deck's applied set on an existing (healthy) page folder.
pub fn upgrade_pages(u: &Upgrade) -> Result<UpgradeReport, anyhow::Error> {
	let applied = u.applied;
	let mut report = UpgradeReport::default();
	let sync = sync_missing_profiles(u)?;
	report.added = sync.added;
	report.not_readded = sync.not_readded;
	report.golf_home = sync.golf_home;
	report.kept.extend(sync.kept);

	let pristine = pristine_pages(u);
	let mut kept: Vec<String> = Vec::new();
	let run = |label: &str, merge: MergeFn, kept: &[String], report: &mut UpgradeReport| -> Result<(), anyhow::Error> {
		let (updated, notes) = apply_profile_updates(u, label, merge, kept, &pristine)?;
		for name in updated {
			if !report.updated.contains(&name) {
				report.updated.push(name);
			}
		}
		for name in notes {
			if !report.kept.contains(&name) {
				report.kept.push(name);
			}
		}
		Ok(())
	};
	if applied < 4 {
		run("set4", merge_set4, &kept, &mut report)?;
	}
	if applied < 5 {
		run("set5", merge_set5, &kept, &mut report)?;
	}
	if applied < 6 {
		run("set6", merge_set6, &kept, &mut report)?;
	}
	if applied < 7 {
		run("set7", merge_set7, &kept, &mut report)?;
	}
	if applied < 8 {
		let (removed, left) = retire_pages(u, "set8", SET8_RETIRED, &pristine)?;
		report.retired.extend(removed);
		kept.extend(left);
		run("set8", merge_set8, &kept, &mut report)?;
	}
	if applied < 9 {
		run("set9", merge_set9, &kept, &mut report)?;
	}
	if applied < 10 {
		run("set10", merge_set10, &kept, &mut report)?;
	}
	if applied < 11 {
		run("set11", merge_set11, &kept, &mut report)?;
	}
	if applied < 12 {
		let (removed, left) = retire_pages(u, "set12", SET12_RETIRED, &pristine)?;
		report.retired.extend(removed);
		kept.extend(left);
		run("set12", merge_set12, &kept, &mut report)?;
	}
	if applied < 13 {
		run("set13", merge_set13, &kept, &mut report)?;
	}
	if applied < 14 {
		run("set14", merge_set14, &kept, &mut report)?;
	}
	if applied < 16 {
		run("set16", merge_set16, &kept, &mut report)?;
	}
	if applied < 17 {
		run("set17", merge_set17, &kept, &mut report)?;
	}
	if applied < 18 {
		upgrade_set18(u, &mut report)?;
	}
	if applied < 19 {
		run("set19", merge_set19, &kept, &mut report)?;
	}
	for name in kept {
		if !report.kept.contains(&name) {
			report.kept.push(name);
		}
	}
	report.updated.sort();
	report.kept.sort();
	report.retired.sort();
	Ok(report)
}

/// Pages on the deck that are exactly as a release shipped them, before any step of this run.
fn pristine_pages(u: &Upgrade) -> HashSet<String> {
	let mut out = HashSet::new();
	let Ok(entries) = fs::read_dir(u.dest) else { return out };
	for entry in entries.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let Some(page) = name.strip_suffix(".json") else { continue };
		let Some(value) = fs::read(entry.path()).ok().and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok()) else { continue };
		if PageCtx::new(page, u.shipped, u.page_images(page), &[]).page_is_shipped(&value) {
			out.insert(page.to_owned());
		}
	}
	out
}

pub struct SyncReport {
	pub added: Vec<String>,
	pub not_readded: Vec<String>,
	pub golf_home: &'static str,
	pub kept: Vec<String>,
}

/// Adds bundled pages that are new since the deck's last pack and reconciles Golf Home. A page the deck
/// already had in that pack but no longer has was removed by the user and stays removed. Existing pages
/// are never overwritten here.
pub fn sync_missing_profiles(u: &Upgrade) -> Result<SyncReport, anyhow::Error> {
	fs::create_dir_all(u.dest)?;
	// 0 (unknown: Sim Deck 2.14.3 wrote no seed state, or the state was lost) adds every missing page.
	let applied = u.applied;
	let mut report = SyncReport { added: Vec::new(), not_readded: Vec::new(), golf_home: "unchanged", kept: Vec::new() };
	for entry in fs::read_dir(u.bundled).with_context(|| format!("reading {}", u.bundled.display()))?.flatten() {
		let name = entry.file_name();
		let name_str = name.to_string_lossy();
		if !name_str.ends_with(".json") || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
			continue;
		}
		let prepared = prepare_profile_bytes(&fs::read(entry.path())?, u.device_id, &name_str);
		let target = u.dest.join(&name);
		if name_str == GOLF_HOME_FILE {
			report.golf_home = reconcile_golf_home(&target, &prepared, u, &mut report)?;
			continue;
		}
		if target.exists() {
			continue;
		}
		let page = &name_str[..name_str.len() - 5];
		// A page with no entry is newer than the index: treat it as new.
		if u.shipped.introduced(page).is_some_and(|set| set <= applied) {
			log::info!("{page} is missing for {} but was already in its pack (set {applied}); not adding it back", u.device_id);
			report.not_readded.push(name_str.into_owned());
			continue;
		}
		fs::write(&target, prepared)?;
		report.added.push(name_str.into_owned());
	}
	report.added.sort();
	report.not_readded.sort();
	Ok(report)
}

fn reconcile_golf_home(target: &Path, bundled_bytes: &[u8], u: &Upgrade, report: &mut SyncReport) -> Result<&'static str, anyhow::Error> {
	if !target.exists() {
		fs::write(target, bundled_bytes)?;
		report.added.push(GOLF_HOME_FILE.to_owned());
		return Ok("added");
	}

	let existing = fs::read(target)?;
	let Ok(on_disk) = serde_json::from_slice::<serde_json::Value>(&existing) else {
		log::warn!("Golf Home for {} is not JSON; leaving it in place", u.device_id);
		return Ok("kept");
	};
	let Ok(bundled) = serde_json::from_slice::<serde_json::Value>(bundled_bytes) else {
		log::warn!("Bundled Golf Home is not JSON; leaving the on-disk copy in place");
		return Ok("kept");
	};
	// Missing artwork only disables the "still the unedited 2.14.3 page" replacement below;
	// the merge of new sim keys still runs.
	let v1 = artwork::golf_home_v1();

	if golf_home_matches(&on_disk, &bundled) {
		return Ok("unchanged");
	}
	let ctx = PageCtx::new(GOLF_HOME, u.shipped, u.page_images(GOLF_HOME), &[]);
	if v1.as_ref().is_some_and(|v1| golf_home_matches(&on_disk, v1)) && ctx.page_is_shipped(&on_disk) {
		backup_file(u, "golf-home", GOLF_HOME_FILE, &existing)?;
		fs::write(target, bundled_bytes)?;
		log::info!("Replaced Golf Home for {} with the bundled layout; it was still the unedited Sim Deck 2.14.3 page", u.device_id);
		return Ok("replaced");
	}

	let mut merged = on_disk;
	let positions = merge_new_sim_keys(&mut merged, &bundled, u.shipped, u.applied);
	if positions.is_empty() {
		log::info!("Kept user-edited Golf Home for {}; no new sim keys to add", u.device_id);
		return Ok("kept");
	}
	backup_file(u, "golf-home", GOLF_HOME_FILE, &existing)?;
	rewrite_device_ids(&mut merged, u.device_id);
	fs::write(target, serde_json::to_vec_pretty(&merged)?)?;
	log::info!("Kept user-edited Golf Home for {} and added keys for new sims at positions {positions:?}", u.device_id);
	Ok("merged")
}

fn backup_file(u: &Upgrade, label: &str, name: &str, bytes: &[u8]) -> Result<(), anyhow::Error> {
	let backup_dir = u.backups.join(label);
	fs::create_dir_all(&backup_dir)?;
	fs::write(backup_dir.join(name), bytes)?;
	Ok(())
}

/// Runs `merge` on every installed page that has a bundled counterpart; a page that changes is backed
/// up to golfdeck-backups/<device>/<label>/ first. Returns (changed pages, edited pages left alone).
fn apply_profile_updates(u: &Upgrade, label: &str, merge: MergeFn, kept: &[String], pristine: &HashSet<String>) -> Result<(Vec<String>, Vec<String>), anyhow::Error> {
	let mut changed = Vec::new();
	let mut notes = Vec::new();
	for entry in fs::read_dir(u.bundled).with_context(|| format!("reading {}", u.bundled.display()))?.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let Some(profile) = name.strip_suffix(".json") else { continue };
		let target = u.dest.join(&name);
		if !target.exists() {
			continue;
		}
		let Ok(bundled_value) = serde_json::from_slice::<serde_json::Value>(&prepare_profile_bytes(&fs::read(entry.path())?, u.device_id, &name)) else {
			continue;
		};
		let original = fs::read(&target)?;
		let Ok(mut user) = serde_json::from_slice::<serde_json::Value>(&original) else {
			log::warn!("{name} for {} is not JSON; leaving it in place", u.device_id);
			continue;
		};
		let mut ctx = PageCtx::new(profile, u.shipped, u.page_images(profile), kept);
		ctx.pristine = pristine.contains(profile);
		let positions = merge(&mut user, &bundled_value, &ctx);
		notes.extend(ctx.notes.into_inner());
		if positions.is_empty() {
			continue;
		}
		backup_file(u, label, &name, &original)?;
		rewrite_device_ids(&mut user, u.device_id);
		fs::write(&target, serde_json::to_vec_pretty(&user)?)?;
		log::info!("Updated {profile} for {} at positions {positions:?} ({label})", u.device_id);
		changed.push(profile.to_owned());
	}
	changed.sort();
	Ok((changed, notes))
}

/// Removes retired pack pages that are still as shipped, keeping a copy under
/// golfdeck-backups/<device>/<label>/. An edited copy is the user's page now and stays.
/// Returns (removed, kept).
fn retire_pages(u: &Upgrade, label: &str, pages: &[&str], pristine: &HashSet<String>) -> Result<(Vec<String>, Vec<String>), anyhow::Error> {
	let mut removed = Vec::new();
	let mut kept = Vec::new();
	for page in pages {
		let target = u.dest.join(format!("{page}.json"));
		if !target.is_file() {
			continue;
		}
		let bytes = fs::read(&target)?;
		let unedited = pristine.contains(*page)
			|| serde_json::from_slice::<serde_json::Value>(&bytes)
			.ok()
			.is_some_and(|value| PageCtx::new(page, u.shipped, u.page_images(page), &[]).page_is_shipped(&value));
		if !unedited {
			log::info!("Kept {page} for {}: it was edited, so it is the user's page now ({label} would have retired it)", u.device_id);
			kept.push((*page).to_owned());
			continue;
		}
		backup_file(u, label, &format!("{page}.json"), &bytes)?;
		fs::remove_file(&target)?;
		log::info!("Retired {page} for {} (backup in {})", u.device_id, u.backups.join(label).display());
		removed.push((*page).to_owned());
	}
	Ok((removed, kept))
}

// ---------------------------------------------------------------------------------------------------
// Profile-set steps.
// ---------------------------------------------------------------------------------------------------

fn slot_uuid(slot: &serde_json::Value) -> &str {
	slot.get("action").and_then(|action| action.get("uuid")).and_then(|uuid| uuid.as_str()).unwrap_or("")
}

fn is_strip_slot(slot: &serde_json::Value) -> bool {
	slot_uuid(slot).starts_with(STRIP_UUID_PREFIX)
}

/// Set 4: update existing pages in place, slot by slot, keeping user edits.
/// - Strip positions 5/11/17 take the bundled strip tile when the user slot is
///   empty or a Golf Deck strip tile, and still as shipped.
/// - SET4_KEYS slots take the bundled key when empty or still the 2.14.5 binding, and still as shipped.
/// - Elsewhere a broken lowercase-alt binding is repaired (the rest of the slot is kept when edited).
pub fn merge_set4(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	let profile = ctx.profile;
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	if !user.get("keys").is_some_and(|keys| keys.is_array()) {
		user["keys"] = serde_json::json!([]);
	}
	let user_keys = user.get_mut("keys").and_then(|keys| keys.as_array_mut()).unwrap();
	while user_keys.len() < bundled_keys.len() {
		user_keys.push(serde_json::Value::Null);
	}
	let key_slots = SET4_KEYS.iter().find(|(name, _)| *name == profile).map(|(_, slots)| *slots).unwrap_or(&[]);
	let mut positions = Vec::new();
	for (index, bundled_slot) in bundled_keys.iter().enumerate() {
		if is_empty_slot(bundled_slot) {
			continue;
		}
		let current = &user_keys[index];
		let as_shipped = ctx.slot_is_shipped(index, current);
		let replace = if STRIP_POSITIONS.contains(&index) {
			is_strip_slot(bundled_slot) && (is_empty_slot(current) || is_strip_slot(current)) && current != bundled_slot && as_shipped
		} else if key_slots.contains(&index) {
			let old = SET4_OLD_BINDINGS
				.iter()
				.any(|(name, pos, down)| *name == profile && *pos == index && slot_signature(current).is_some_and(|sig| sig.down == *down));
			(is_empty_slot(current) || old) && current != bundled_slot && as_shipped
		} else if alt_fixed(current, bundled_slot) {
			if as_shipped {
				true
			} else {
				fix_alt_binding(&mut user_keys[index]);
				positions.push(index);
				false
			}
		} else {
			false
		};
		if replace {
			user_keys[index] = bundled_slot.clone();
			positions.push(index);
		}
	}
	positions.sort();
	positions
}

/// Rewrites only the broken `k(alt,` bindings in a slot's settings, leaving the rest of the slot alone.
fn fix_alt_binding(slot: &mut serde_json::Value) {
	for field in ["down", "up"] {
		if let Some(serde_json::Value::String(text)) = slot.get_mut("settings").and_then(|settings| settings.get_mut(field)) {
			*text = text.replace("k(alt,", "k(Alt,");
		}
	}
}

/// Set 5: Golf Home's strip (5/11/17) becomes the Sim Tuner logo, live CPU
/// temp and live GPU temp. A slot is replaced when it is empty or a Golf Deck
/// strip tile still as shipped; anything the user put there is kept.
pub fn merge_set5(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	if !SET5_STRIP_PROFILES.contains(&ctx.profile) {
		return Vec::new();
	}
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	for index in STRIP_POSITIONS {
		let Some(bundled_slot) = bundled_keys.get(index) else { continue };
		if !is_strip_slot(bundled_slot) {
			continue;
		}
		while user_keys.len() <= index {
			user_keys.push(serde_json::Value::Null);
		}
		let current = &user_keys[index];
		if (is_empty_slot(current) || is_strip_slot(current)) && current != bundled_slot && ctx.slot_is_shipped(index, current) {
			user_keys[index] = bundled_slot.clone();
			positions.push(index);
		}
	}
	positions
}

/// Set 6: Golf Home slots 12–16 take the bundled info keys, but only where the
/// slot is empty as it was shipped, so anything the user placed there is kept.
pub fn merge_set6(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	if ctx.profile != GOLF_HOME {
		return Vec::new();
	}
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	for index in SET6_GOLF_HOME_SLOTS {
		let Some(bundled_slot) = bundled_keys.get(index) else { continue };
		if is_empty_slot(bundled_slot) {
			continue;
		}
		while user_keys.len() <= index {
			user_keys.push(serde_json::Value::Null);
		}
		if is_empty_slot(&user_keys[index]) && ctx.slot_is_shipped(index, &serde_json::Value::Null) {
			user_keys[index] = bundled_slot.clone();
			positions.push(index);
		}
	}
	positions
}

/// Set 7: the old Sim Tuner / Sim Tuner Replay layouts are replaced whole when unedited.
pub fn merge_set7(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	replace_page(user, bundled, ctx, SET7_REPLACED)
}

/// Set 9: the Range and Neon Links pages take the 2.14.14 layout when unedited.
pub fn merge_set9(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	replace_page(user, bundled, ctx, SET9_REPLACED)
}

/// Set 10: the Range page takes the 2.14.15 layout (Camera Replay on key 4) when unedited.
pub fn merge_set10(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	replace_page(user, bundled, ctx, SET10_REPLACED)
}

/// Set 11: Range and Neon Links take the 2.14.18 layout when unedited.
pub fn merge_set11(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	replace_page(user, bundled, ctx, SET11_REPLACED)
}

/// Set 13: the Muni Golf page takes the 2.16.8 layout (Muni's current hotkeys) when unedited.
pub fn merge_set13(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	replace_page(user, bundled, ctx, SET13_REPLACED)
}

/// Set 14: the GSPro Aim Point key (slot 10) that still sends F3 exactly as shipped sends J (Shot Cam).
pub fn merge_set14(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	let mut positions = Vec::new();
	if ctx.profile != "GSPro" {
		return positions;
	}
	let Some(new) = bundled.get("keys").and_then(|keys| keys.as_array()).and_then(|keys| keys.get(SET14_GSPRO_AIM_SLOT)) else {
		return positions;
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return positions;
	};
	let Some(old) = user_keys.get(SET14_GSPRO_AIM_SLOT) else {
		return positions;
	};
	let is_label = |slot: &serde_json::Value| {
		slot.get("states").and_then(|states| states.as_array()).is_some_and(|states| {
			states.iter().any(|state| {
				["text_override", "text"].iter().any(|field| state.get(*field).and_then(|text| text.as_str()).is_some_and(|text| text.trim().eq_ignore_ascii_case("Aim Point")))
			})
		})
	};
	let old_down = setting_text(&old.get("settings").cloned().unwrap_or(serde_json::Value::Null), "down");
	if slot_uuid(old) == "com.amansprojects.starterpack.inputsimulation"
		&& old_down == SET14_GSPRO_AIM_OLD_DOWN
		&& is_label(old)
		&& slot_signature(old) != slot_signature(new)
		&& ctx.slot_is_shipped(SET14_GSPRO_AIM_SLOT, old)
	{
		user_keys[SET14_GSPRO_AIM_SLOT] = new.clone();
		positions.push(SET14_GSPRO_AIM_SLOT);
	}
	positions
}

/// Set 19: the Muni Golf Mulligan key that still sends Left Ctrl or the interim Ctrl+N exactly as shipped sends Ctrl+M and shows M.
/// The key keeps its position, including when the user moved it elsewhere on the Muni Golf page.
const SET19_INTERIM_DOWN: &str = "[k(Control,p),k(uni('n'),c),k(Control,r)]";

pub fn merge_set19(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	merge_set19_matching(user, bundled, ctx, &["[k(LControl,c)]", SET19_INTERIM_DOWN])
}

fn merge_set19_matching(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx, previous: &[&str]) -> Vec<usize> {
	let mut positions = Vec::new();
	if ctx.profile != "Muni Golf" {
		return positions;
	}
	let Some(new) = bundled.get("keys").and_then(|keys| keys.as_array()).and_then(|keys| keys.first()).filter(|key| !key.is_null()) else {
		return positions;
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return positions;
	};
	for (position, old) in user_keys.iter_mut().enumerate() {
		let is_mulligan = old.get("states").and_then(|states| states.as_array()).is_some_and(|states| {
			states.iter().any(|state| {
				["text_override", "text"].iter().any(|field| state.get(*field).and_then(|text| text.as_str()).is_some_and(|text| text.trim().eq_ignore_ascii_case("Mulligan")))
			})
		});
		let old_down = setting_text(&old.get("settings").cloned().unwrap_or(serde_json::Value::Null), "down");
		if slot_uuid(old) == "com.amansprojects.starterpack.inputsimulation"
			&& previous.contains(&old_down.as_str())
			&& is_mulligan
			&& ctx.slot_is_shipped(0, old)
		{
			*old = with_context_of(new.clone(), old);
			positions.push(position);
		}
	}
	positions
}

fn merge_set19_interim(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	merge_set19_matching(user, bundled, ctx, &[SET19_INTERIM_DOWN])
}

/// The first, unreleased 2.16.15 build sent Ctrl+N and also recorded profile set 19. Correct that build's
/// unchanged Muni Golf Mulligan key once, keeping profile set 19. The marker is written for every other
/// deck too, so a user who later chooses Ctrl+N keeps that choice.
pub fn correct_set19_interim(u: &Upgrade, migrate: bool) -> Result<Vec<String>, anyhow::Error> {
	let dir = u.backups.join("set19-ctrl-m");
	let marker = dir.join("done");
	if marker.exists() {
		return Ok(Vec::new());
	}
	let mut updated = Vec::new();
	if migrate && u.dest.join("Muni Golf.json").exists() {
		let pristine = HashSet::new();
		updated = apply_profile_updates(u, "set19-ctrl-m", merge_set19_interim, &[], &pristine)?.0;
	}
	fs::create_dir_all(&dir)?;
	fs::write(&marker, b"Muni Golf Mulligan correction to Ctrl+M applied\n")?;
	Ok(updated)
}

/// Set 12: on Golf Home, the Switch Profile key for TGC 2019 becomes the
/// bundled Square Golf key, unless Square Golf is already on the page or the
/// user's edited TGC 2019 page was kept (the key still leads to it).
pub fn merge_set12(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	if ctx.profile != GOLF_HOME || ctx.kept.iter().any(|page| page == SET12_OLD_SIM) {
		return Vec::new();
	}
	let switches_to = |slot: &serde_json::Value, sim: &str| slot_signature(slot).is_some_and(|sig| sig.uuid == SWITCH_PROFILE_UUID && sig.profile == sim);
	let Some(new) = bundled
		.get("keys")
		.and_then(|keys| keys.as_array())
		.and_then(|keys| keys.iter().find(|slot| switches_to(slot, SET12_NEW_SIM)))
	else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	if user_keys.iter().any(|slot| switches_to(slot, SET12_NEW_SIM)) {
		return Vec::new();
	}
	let Some(index) = user_keys.iter().position(|slot| switches_to(slot, SET12_OLD_SIM)) else {
		return Vec::new();
	};
	user_keys[index] = new.clone();
	vec![index]
}

/// Set 16: on Golf Home, the ShotForge key takes the Sim Tuner key's place and the Sim Tuner key moves to the
/// ProTee Play key's place (which drops the ProTee Play tile; the ProTee Play pages stay installed). The user's
/// own Sim Tuner key is moved as it is, so a restyled Sim Tuner key keeps its look. When the user removed the
/// Sim Tuner key, the ProTee Play key becomes the ShotForge key; when the user removed the ProTee Play key, the
/// Sim Tuner key stays where it is. A Golf Home that already has a ShotForge key is left alone.
/// A bundled key copied onto the page takes the `context` of the key it replaces.
fn with_context_of(mut slot: serde_json::Value, replaced: &serde_json::Value) -> serde_json::Value {
	if let (Some(map), Some(context)) = (slot.as_object_mut(), replaced.get("context")) {
		map.insert("context".to_owned(), context.clone());
	}
	slot
}

pub fn merge_set16(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	if ctx.profile != GOLF_HOME {
		return Vec::new();
	}
	let switches_to = |slot: &serde_json::Value, sim: &str| slot_signature(slot).is_some_and(|sig| sig.uuid == SWITCH_PROFILE_UUID && sig.profile == sim);
	let Some(shotforge) = bundled
		.get("keys")
		.and_then(|keys| keys.as_array())
		.and_then(|keys| keys.iter().find(|slot| switches_to(slot, SET16_SHOTFORGE)))
	else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	if user_keys.iter().any(|slot| switches_to(slot, SET16_SHOTFORGE)) {
		return Vec::new();
	}
	let sim_tuner = user_keys.iter().position(|slot| switches_to(slot, SET16_SIM_TUNER));
	let protee = user_keys.iter().position(|slot| switches_to(slot, SET16_PROTEE));
	match (sim_tuner, protee) {
		(Some(st), Some(pt)) => {
			let moved = with_context_of(user_keys[st].clone(), &user_keys[pt]);
			user_keys[st] = with_context_of(shotforge.clone(), &user_keys[st]);
			user_keys[pt] = moved;
			let mut positions = vec![st, pt];
			positions.sort();
			positions
		}
		(None, Some(pt)) => {
			user_keys[pt] = with_context_of(shotforge.clone(), &user_keys[pt]);
			vec![pt]
		}
		_ => Vec::new(),
	}
}

/// The Golf Home icons 2.16.11 shipped: ShotForge in red, FSX Play in blue.
/// Loaded at runtime from the private artwork files (see `artwork`), not compiled in.
#[cfg(test)]
const SET17_OLD_SHOTFORGE_ICON: &[u8] = include_bytes!("../assets/mode-shotforge-2.16.11.png");
#[cfg(test)]
const SET17_OLD_FSX_ICON: &[u8] = include_bytes!("../assets/mode-fsx-2.16.11.png");

/// The bytes of the icon a key shows: a data URL, or the file OpenDeck saved it to
/// (`images/<device>/<page>/<context>/...`).
fn slot_image_bytes(slot: &serde_json::Value, images: Option<&Path>) -> Option<Vec<u8>> {
	use base64::Engine;
	let state = slot.get("states")?.as_array()?.first()?;
	let image = state.get("image_override").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).or_else(|| state.get("image").and_then(|v| v.as_str()))?;
	if image.starts_with("data:") {
		let (_, data) = image.split_once(";base64,")?;
		return base64::engine::general_purpose::STANDARD.decode(data).ok();
	}
	if image.chars().next().is_some_and(|c| c.is_ascii_digit()) {
		let context = disk_context(slot)?;
		return fs::read(images?.join(context).join(image)).ok();
	}
	None
}

/// Set 17: on Golf Home, a ShotForge key still showing the red 2.16.11 icon gets the blue icon, and an
/// FSX Play key still showing the blue 2.16.11 icon gets the red icon, wherever those keys are. Only the
/// icon changes; a key with its own icon is left as it is.
fn recolour_set17_key(slot: &mut serde_json::Value, bundled_keys: &[serde_json::Value], images: Option<&Path>, sim: &str, old_icon: &[u8]) -> bool {
	let switches_to = slot_signature(slot).is_some_and(|sig| sig.uuid == SWITCH_PROFILE_UUID && sig.profile == sim);
	if !switches_to || slot_image_bytes(slot, images).as_deref() != Some(old_icon) {
		return false;
	}
	let Some(new_state) = bundled_keys
		.iter()
		.find(|key| slot_signature(key).is_some_and(|sig| sig.uuid == SWITCH_PROFILE_UUID && sig.profile == sim))
		.and_then(|key| key.get("states"))
		.and_then(|states| states.as_array())
		.and_then(|states| states.first())
	else {
		return false;
	};
	let Some(state) = slot.get_mut("states").and_then(|states| states.as_array_mut()).and_then(|states| states.first_mut()) else {
		return false;
	};
	let mut changed = false;
	for field in ["image", "image_override"] {
		if let Some(value) = new_state.get(field)
			&& state.get(field).is_some()
		{
			state[field] = value.clone();
			changed = true;
		}
	}
	changed
}

pub fn merge_set17(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	if ctx.profile != GOLF_HOME {
		return Vec::new();
	}
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	for (index, slot) in user_keys.iter_mut().enumerate() {
		let images = ctx.images.as_deref();
		// Without the 2.16.11 icon files, an old icon cannot be recognised, so the key is left as it is.
		if artwork::set17_old_shotforge_icon().is_some_and(|icon| recolour_set17_key(slot, bundled_keys, images, SET16_SHOTFORGE, &icon))
			|| artwork::set17_old_fsx_icon().is_some_and(|icon| recolour_set17_key(slot, bundled_keys, images, "FSX Play", &icon))
		{
			positions.push(index);
		}
	}
	positions
}

/// Set 18: ShotForge's December 30, 2026 hotkeys. Only the original keys at their original positions change.
/// (source slot on ShotForge, destination slot on ShotForge 2, original fingerprint)
const SET18_MOVED: &[(usize, usize, &str)] = &[
	(3, 8, "953f8445a4f00263"),  // Flyover V -> O; Club Up takes its place
	(4, 12, "aa17bc157da8f0e1"), // Heatmap H -> Y; Club Down takes its place
	(9, 13, "4186f54a15f70711"), // Concede C -> X; Putter takes its place
];

fn upgrade_set18(u: &Upgrade, report: &mut UpgradeReport) -> Result<(), anyhow::Error> {
	use serde_json::Value;
	// 0: ShotForge, 1: ShotForge 2.
	let names = ["ShotForge", "ShotForge 2"];
	let mut originals: Vec<Vec<u8>> = Vec::new();
	let mut pages: Vec<Option<Value>> = Vec::new();
	let mut bundles: Vec<Option<Value>> = Vec::new();
	let contexts: Vec<PageCtx> = names.iter().map(|name| PageCtx::new(name, u.shipped, u.page_images(name), &[])).collect();
	for name in names {
		let file = format!("{name}.json");
		let target = u.dest.join(&file);
		let bytes = if target.exists() { fs::read(&target)? } else { Vec::new() };
		let page = serde_json::from_slice::<Value>(&bytes).ok().filter(|p| p.get("keys").is_some_and(Value::is_array));
		pages.push(page);
		originals.push(bytes);
		bundles.push(fs::read(u.bundled.join(&file)).ok().and_then(|b| {
			serde_json::from_slice::<Value>(&prepare_profile_bytes(&b, u.device_id, &file)).ok()
		}));
	}
	fn slot(page: &Option<Value>, i: usize) -> Option<&Value> {
		page.as_ref()?.get("keys")?.as_array()?.get(i)
	}
	fn empty(page: &Option<Value>, i: usize) -> bool {
		page.is_some() && slot(page, i).is_none_or(Value::is_null)
	}
	fn put(page: &mut Option<Value>, i: usize, value: Value) {
		let keys = page.as_mut().unwrap()["keys"].as_array_mut().unwrap();
		while keys.len() <= i {
			keys.push(Value::Null);
		}
		let value = with_context_of(value, &keys[i]);
		keys[i] = value;
	}
	let matches = |p: usize, page: &Option<Value>, i: usize, fingerprint: &str| {
		slot(page, i).is_some_and(|key| {
			!is_empty_slot(key)
				&& slot_fingerprint(key, contexts[p].images.as_deref()) == fingerprint
				&& contexts[p].slot_is_shipped(i, key)
		})
	};
	let mut updated = pages.clone();
	let mut changed = [false, false];

	// Corrections that keep the key where it is.
	for (p, i, fp) in [
		(0, 0, "816f963faaa9b4cd"),
		(0, 2, "30e23c616aabf0e7"),
		(0, 7, "a4f023379ed73b6d"),
		(0, 15, "0353dafeddf2d59e"),
		(1, 9, "0353dafeddf2d59e"),
	] {
		if matches(p, &pages[p], i, fp)
			&& let Some(new) = slot(&bundles[p], i).filter(|v| !v.is_null())
		{
			put(&mut updated[p], i, new.clone());
			changed[p] = true;
		}
	}

	for &(from, to, fp) in SET18_MOVED {
		if !matches(0, &pages[0], from, fp) {
			// Customised, removed or moved by the user: keep the slot as it is and do not recreate the key.
			continue;
		}
		let (Some(club), Some(moved)) = (slot(&bundles[0], from).filter(|v| !v.is_null()), slot(&bundles[1], to).filter(|v| !v.is_null())) else {
			continue;
		};
		let destination_empty = empty(&pages[1], to) && contexts[1].shipped.has_slot_fingerprint("ShotForge 2", to, "-");
		// An interrupted earlier run may already have written the second page.
		let already_moved = slot(&pages[1], to).is_some_and(|key| {
			slot_fingerprint(key, contexts[1].images.as_deref()) == slot_fingerprint(moved, None)
		});
		if destination_empty || already_moved {
			if destination_empty {
				put(&mut updated[1], to, moved.clone());
				changed[1] = true;
			}
			put(&mut updated[0], from, club.clone());
		} else {
			// The second page was deleted or its slot is taken: keep the action here and correct its binding.
			updated[0].as_mut().unwrap()["keys"][from]["settings"]["down"] = moved["settings"]["down"].clone();
		}
		changed[0] = true;
	}

	// Green Grid goes into a slot that shipped empty and is still empty.
	if empty(&pages[1], 14)
		&& contexts[1].shipped.has_slot_fingerprint("ShotForge 2", 14, "-")
		&& let Some(new) = slot(&bundles[1], 14).filter(|v| !v.is_null())
	{
		put(&mut updated[1], 14, new.clone());
		changed[1] = true;
	}

	// Back up both pages before writing either, and write the destinations before the sources.
	for p in [1, 0] {
		if changed[p] {
			backup_file(u, "set18", &format!("{}.json", names[p]), &originals[p])?;
		}
	}
	for p in [1, 0] {
		if changed[p] {
			let page = updated[p].as_mut().unwrap();
			rewrite_device_ids(page, u.device_id);
			fs::write(u.dest.join(format!("{}.json", names[p])), serde_json::to_vec_pretty(page)?)?;
			if !report.updated.iter().any(|name| name == names[p]) {
				report.updated.push(names[p].to_owned());
			}
			log::info!("Updated {} for {} (set18)", names[p], u.device_id);
		}
	}
	Ok(())
}

/// Replaces a listed page with the bundled one when it is still exactly as a release shipped it.
/// An edited page is kept as it is. Returns the bundled page's non-empty positions (or [0]) when it changed.
fn replace_page(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx, pages: &[&str]) -> Vec<usize> {
	if !pages.contains(&ctx.profile) || golf_home_matches(user, bundled) {
		return Vec::new();
	}
	if !ctx.page_is_shipped(user) {
		log::info!("Kept the edited {} page; the new pack layout was not applied over it", ctx.profile);
		ctx.notes.borrow_mut().push(ctx.profile.to_owned());
		return Vec::new();
	}
	*user = bundled.clone();
	let mut positions: Vec<usize> = bundled
		.get("keys")
		.and_then(|keys| keys.as_array())
		.map(|keys| keys.iter().enumerate().filter(|(_, slot)| !is_empty_slot(slot)).map(|(i, _)| i).collect())
		.unwrap_or_default();
	if positions.is_empty() {
		positions.push(0);
	}
	positions
}

/// Set 8 slot updates:
/// - Sim Tuner key 1: the 2.14.11 Play key (Alt+3 → Sim Tuner Play) or an
///   empty slot, still as shipped, becomes Play → Practice Range, unless the
///   user's edited Sim Tuner Play page was kept.
/// - Infinite Tees 12–15: an Eye Height key still exactly as the pack shipped
///   it (same binding and the old orange image) takes the new pink key.
pub fn merge_set8(user: &mut serde_json::Value, bundled: &serde_json::Value, ctx: &PageCtx) -> Vec<usize> {
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	let Some(user_keys) = user.get_mut("keys").and_then(|keys| keys.as_array_mut()) else {
		return Vec::new();
	};
	let mut positions = Vec::new();
	match ctx.profile {
		"Sim Tuner" => {
			if ctx.kept.iter().any(|page| page == "Sim Tuner Play") {
				return positions;
			}
			let Some(new) = bundled_keys.get(1) else { return positions };
			while user_keys.len() <= 1 {
				user_keys.push(serde_json::Value::Null);
			}
			let old = &user_keys[1];
			let settings = old.get("settings").cloned().unwrap_or(serde_json::Value::Null);
			let was_play = slot_uuid(old) == "com.simtuner.golfdeck.strip.st.key"
				&& setting_text(&settings, "keys") == "alt+3"
				&& setting_text(&settings, "profile") == "Sim Tuner Play";
			if (was_play || is_empty_slot(old)) && slot_signature(old) != slot_signature(new) && ctx.slot_is_shipped(1, old) {
				user_keys[1] = new.clone();
				positions.push(1);
			}
		}
		"Infinite Tees" => {
			// Without the old Eye Height images, pack keys are not recognised and are left as they are.
			let old_images: Vec<String> = artwork::it_eye_old_images();
			for index in SET8_IT_EYE_SLOTS {
				let (Some(new), Some(old)) = (bundled_keys.get(index), user_keys.get(index)) else { continue };
				if is_it_eye_pack_key(old, new, &old_images) && ctx.slot_is_shipped(index, old) {
					user_keys[index] = new.clone();
					positions.push(index);
				}
			}
		}
		_ => {}
	}
	positions
}

/// True when slot is the pack's Eye Height key: same action and binding as
/// the bundled key (or the 2.14.5 lowercase-alt binding) and an image the
/// pack shipped (no image of the user's own). merge_set8 also requires the
/// whole slot to be as shipped (no title or colour of the user's own).
fn is_it_eye_pack_key(slot: &serde_json::Value, bundled: &serde_json::Value, old_images: &[String]) -> bool {
	let (Some(cur), Some(new)) = (slot_signature(slot), slot_signature(bundled)) else {
		return false;
	};
	let same_binding = cur == new || alt_fixed(slot, bundled);
	if !same_binding {
		return false;
	}
	let Some(states) = slot.get("states").and_then(|states| states.as_array()) else {
		return false;
	};
	!states.is_empty()
		&& states.iter().all(|state| {
			["image", "image_override"].iter().all(|field| match state.get(*field).and_then(|v| v.as_str()) {
				None => true,
				Some(uri) => old_images.iter().any(|old| old == uri),
			})
		})
}

/// 2.14.3–2.14.5 shipped Alt combos as `k(alt,…)`, which enigo rejects (the
/// variant is `Alt`). True when a slot is exactly that broken binding.
fn alt_fixed(current: &serde_json::Value, bundled: &serde_json::Value) -> bool {
	let (Some(cur), Some(new)) = (slot_signature(current), slot_signature(bundled)) else {
		return false;
	};
	cur.uuid == new.uuid && cur.down.contains("k(alt,") && cur.down.replace("k(alt,", "k(Alt,") == new.down && cur.up.replace("k(alt,", "k(Alt,") == new.up
}

#[derive(Debug, PartialEq, Eq)]
struct SlotSig {
	uuid: String,
	profile: String,
	down: String,
	up: String,
	/// st.key shortcut (strip plugin 1.5.0).
	keys: String,
	children: usize,
}

pub fn golf_home_matches(left: &serde_json::Value, right: &serde_json::Value) -> bool {
	slot_signatures(left, "keys") == slot_signatures(right, "keys")
		&& slot_signatures(left, "sliders") == slot_signatures(right, "sliders")
		&& slot_signatures(left, "infobars") == slot_signatures(right, "infobars")
}

fn slot_signatures(profile: &serde_json::Value, field: &str) -> Vec<Option<SlotSig>> {
	let Some(slots) = profile.get(field).and_then(|value| value.as_array()) else {
		return Vec::new();
	};
	let mut signatures: Vec<Option<SlotSig>> = slots.iter().map(slot_signature).collect();
	while signatures.last().is_some_and(|slot| slot.is_none()) {
		signatures.pop();
	}
	signatures
}

fn slot_signature(slot: &serde_json::Value) -> Option<SlotSig> {
	let uuid = slot.get("action").and_then(|action| action.get("uuid")).and_then(|uuid| uuid.as_str()).unwrap_or("").trim();
	if uuid.is_empty() {
		return None;
	}
	let settings = slot.get("settings").cloned().unwrap_or(serde_json::Value::Null);
	Some(SlotSig {
		uuid: uuid.to_owned(),
		profile: setting_text(&settings, "profile"),
		down: setting_text(&settings, "down"),
		up: setting_text(&settings, "up"),
		keys: setting_text(&settings, "keys"),
		children: slot.get("children").and_then(|children| children.as_array()).map(|children| children.len()).unwrap_or(0),
	})
}

fn setting_text(settings: &serde_json::Value, key: &str) -> String {
	match settings.get(key) {
		Some(serde_json::Value::String(text)) => text.trim().to_owned(),
		Some(serde_json::Value::Null) | None => String::new(),
		Some(other) => other.to_string(),
	}
}

fn is_empty_slot(slot: &serde_json::Value) -> bool {
	slot_signature(slot).is_none()
}

fn is_new_sim_switch(slot: &serde_json::Value) -> bool {
	let Some(sig) = slot_signature(slot) else {
		return false;
	};
	sig.uuid == SWITCH_PROFILE_UUID && !sig.profile.is_empty() && !V1_HOME_PROFILES.contains(&sig.profile.as_str())
}

/// Copies bundled Switch Profile keys into slots the user left empty, only for sims whose page is new
/// since the deck's last pack (`applied`) and that have no key on the page yet. A sim key the user
/// removed from an earlier pack is not put back.
fn merge_new_sim_keys(user: &mut serde_json::Value, bundled: &serde_json::Value, shipped: &ShippedIndex, applied: u32) -> Vec<usize> {
	let Some(bundled_keys) = bundled.get("keys").and_then(|keys| keys.as_array()) else {
		return Vec::new();
	};
	if !user.get("keys").is_some_and(|keys| keys.is_array()) {
		user["keys"] = serde_json::json!([]);
	}
	let user_keys = user.get_mut("keys").and_then(|keys| keys.as_array_mut()).unwrap();
	while user_keys.len() < bundled_keys.len() {
		user_keys.push(serde_json::Value::Null);
	}
	let mut positions = Vec::new();
	for (index, bundled_slot) in bundled_keys.iter().enumerate() {
		if !is_empty_slot(&user_keys[index]) || !is_new_sim_switch(bundled_slot) {
			continue;
		}
		let Some(sig) = slot_signature(bundled_slot) else { continue };
		if shipped.introduced(&sig.profile).is_some_and(|set| set <= applied) {
			continue;
		}
		if user_keys.iter().any(|slot| slot_signature(slot).is_some_and(|have| have.uuid == SWITCH_PROFILE_UUID && have.profile == sig.profile)) {
			continue;
		}
		user_keys[index] = bundled_slot.clone();
		positions.push(index);
	}
	positions
}

pub fn prepare_profile_bytes(bytes: &[u8], device_id: &str, name: &str) -> Vec<u8> {
	match serde_json::from_slice::<serde_json::Value>(bytes) {
		Ok(mut value) => {
			if rewrite_device_ids(&mut value, device_id) {
				serde_json::to_vec_pretty(&value).unwrap_or_else(|_| bytes.to_vec())
			} else {
				bytes.to_vec()
			}
		}
		Err(error) => {
			log::warn!("Bundled profile {name} is not JSON ({error}); copying bytes unchanged");
			bytes.to_vec()
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const BUNDLED_GOLF_HOME: &str = include_str!("../../simtuner/profiles/Golf Home.json");

	/// The bundled pack (the harness that runs these tests outside the app sets SIMDECK_PROFILES).
	fn pack_dir() -> PathBuf {
		std::env::var_os("SIMDECK_PROFILES").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../simtuner/profiles"))
	}

	fn index_of(pages: &[(&str, &serde_json::Value)]) -> ShippedIndex {
		let mut index = ShippedIndex::default();
		for (name, page) in pages {
			index.add_page(name, 1, page);
		}
		index
	}

	fn ctx<'a>(profile: &'a str, shipped: &'a ShippedIndex, kept: &'a [String]) -> PageCtx<'a> {
		PageCtx::new(profile, shipped, None, kept)
	}

	fn temp(name: &str) -> PathBuf {
		let root = std::env::temp_dir().join(format!("simdeck-upgrade-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&root);
		fs::create_dir_all(&root).unwrap();
		root
	}

	fn input(down: &str) -> serde_json::Value {
		serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"}, "settings": {"down": down, "up": ""}})
	}

	fn st_key(keys: &str, profile: &str) -> serde_json::Value {
		serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}})
	}

	fn keyed(keys: Vec<serde_json::Value>) -> serde_json::Value {
		serde_json::json!({ "keys": keys, "sliders": [], "infobars": [] })
	}

	fn custom_image(slot: &serde_json::Value, image: &str) -> serde_json::Value {
		let mut slot = slot.clone();
		slot["states"] = serde_json::json!([{ "image_override": image }]);
		slot
	}

	// --- fingerprints -----------------------------------------------------------------------------

	#[test]
	fn shipped_index_matches_the_bundled_pages() {
		let index = ShippedIndex::bundled();
		let dir = pack_dir();
		let mut seen = 0;
		for entry in fs::read_dir(&dir).unwrap().flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			let Some(page) = name.strip_suffix(".json") else { continue };
			let value: serde_json::Value = serde_json::from_slice(&fs::read(entry.path()).unwrap()).unwrap();
			assert!(index.introduced(page).is_some(), "{page} has no entry: run scripts/shipped_pages.py");
			assert!(index.has_page_fingerprint(page, &page_fingerprint(&value, None)), "{page} changed: bump PROFILE_SET and run scripts/shipped_pages.py");
			seen += 1;
		}
		assert!(seen >= 20);
		// The 2.14.3 Golf Home is in the index too.
		let v1: serde_json::Value = serde_json::from_str(GOLF_HOME_V1).unwrap();
		assert!(index.has_page_fingerprint(GOLF_HOME, &page_fingerprint(&v1, None)));
	}

	#[test]
	fn fingerprint_survives_opendeck_resave_and_device_ids_but_not_edits() {
		let home: serde_json::Value = serde_json::from_str(BUNDLED_GOLF_HOME).unwrap();
		let fp = page_fingerprint(&home, None);
		// OpenDeck re-saves: device ids in contexts, image data URLs moved to files, nulls written out.
		let root = temp("resave");
		let images = root.join("images").join("99-X").join(GOLF_HOME);
		let mut resaved = home.clone();
		rewrite_device_ids(&mut resaved, "99-X");
		for (index, slot) in resaved["keys"].as_array_mut().unwrap().iter_mut().enumerate() {
			let Some(states) = slot.get_mut("states").and_then(|s| s.as_array_mut()) else { continue };
			for (state_index, state) in states.iter_mut().enumerate() {
				if let Some(data) = state.get("image_override").and_then(|v| v.as_str()).map(str::to_owned) {
					use base64::Engine;
					let bytes = base64::engine::general_purpose::STANDARD.decode(data.split_once(";base64,").unwrap().1).unwrap();
					let dir = images.join(format!("Keypad.{index}.0"));
					fs::create_dir_all(&dir).unwrap();
					let file = format!("{state_index}-user.png");
					fs::write(dir.join(&file), bytes).unwrap();
					state["image_override"] = serde_json::json!(file);
				} else {
					state["image_override"] = serde_json::Value::Null;
				}
				if state.get("text_override").and_then(|v| v.as_str()).is_none_or(str::is_empty) {
					state["text_override"] = serde_json::Value::Null;
				}
			}
		}
		assert_eq!(page_fingerprint(&resaved, Some(&images)), fp);
		// Without the image files the page can't be shown to be unedited.
		assert_ne!(page_fingerprint(&resaved, Some(&root.join("nowhere"))), fp);

		// Any user edit changes it: a title, a picture, a colour, a binding, a moved key, a cleared key.
		let first = home["keys"].as_array().unwrap().iter().position(|slot| !is_empty_slot(slot)).unwrap();
		let edits: Vec<Box<dyn Fn(&mut serde_json::Value)>> = vec![
			Box::new(move |p| p["keys"][first]["states"][0]["text_override"] = serde_json::json!("Mine")),
			Box::new(move |p| p["keys"][first]["states"][0]["image_override"] = serde_json::json!("data:image/png;base64,AAAA")),
			Box::new(move |p| p["keys"][first]["states"][0]["colour"] = serde_json::json!("#FF0000")),
			Box::new(move |p| p["keys"][first]["settings"]["profile"] = serde_json::json!("Elsewhere")),
			Box::new(move |p| p["keys"][first] = serde_json::Value::Null),
			Box::new(move |p| {
				let keys = p["keys"].as_array_mut().unwrap();
				keys.swap(first, 17);
			}),
		];
		for (i, edit) in edits.iter().enumerate() {
			let mut page = home.clone();
			edit(&mut page);
			assert_ne!(page_fingerprint(&page, None), fp, "edit {i}");
		}
		let _ = fs::remove_dir_all(&root);
	}

	// --- profile-set steps ------------------------------------------------------------------------

	#[test]
	fn set4_fills_strip_and_new_keys_but_keeps_user_edits() {
		let strip = |uuid: &str, img: &str| serde_json::json!({"action": {"uuid": uuid}, "settings": {}, "states": [{"image": img}]});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[5] = strip("com.simtuner.golfdeck.strip.auto.club", "new");
		bundled_keys[11] = strip("com.simtuner.golfdeck.strip.auto.distance", "new");
		bundled_keys[14] = input("[k(uni('y'),c)]");
		let bundled = serde_json::json!({ "keys": bundled_keys });

		// The 2.14.5 page as shipped: baked strip tile on 5, nothing on 11, Green Grid on 14.
		let mut shipped_keys = vec![serde_json::Value::Null; 18];
		shipped_keys[5] = strip("com.simtuner.golfdeck.strip.club", "baked-override");
		shipped_keys[14] = input("[k(uni('g'),c)]");
		let shipped_page = serde_json::json!({ "keys": shipped_keys.clone() });
		let index = index_of(&[("PurePlay", &shipped_page)]);

		let mut user_keys = shipped_keys.clone();
		user_keys[11] = input("[k(uni('x'),c)]"); // user put a real key on the strip: keep it
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set4(&mut user, &bundled, &ctx("PurePlay", &index, &[])), vec![5, 14]);
		assert_eq!(user["keys"][5]["action"]["uuid"], "com.simtuner.golfdeck.strip.auto.club");
		assert_eq!(user["keys"][11]["settings"]["down"], "[k(uni('x'),c)]");
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('y'),c)]");

		// A user-reassigned key 14 is kept, and so is a strip tile the user picked a picture for.
		let mut user_keys = shipped_keys.clone();
		user_keys[14] = input("[k(uni('q'),c)]");
		user_keys[5] = custom_image(&shipped_keys[5], "data:image/png;base64,AAAA");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set4(&mut user, &bundled, &ctx("PurePlay", &index, &[])), vec![11]);
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('q'),c)]");
		assert_eq!(user["keys"][5]["states"][0]["image_override"], "data:image/png;base64,AAAA");
		// The Green Grid key with the user's own picture is the user's key now.
		let mut user_keys = shipped_keys.clone();
		user_keys[14] = custom_image(&shipped_keys[14], "data:image/png;base64,BBBB");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set4(&mut user, &bundled, &ctx("PurePlay", &index, &[])), vec![5, 11]);
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('g'),c)]");

		// Broken lowercase alt bindings are repaired anywhere: a shipped slot takes the bundled key, an
		// edited one keeps its look and only gets the binding fixed.
		let mut bundled_alt = bundled.clone();
		bundled_alt["keys"][2] = input("[k(Alt,p),k(uni('h'),c),k(Alt,r)]");
		let shipped_alt = serde_json::json!({ "keys": [null, null, input("[k(alt,p),k(uni('h'),c),k(alt,r)]")] });
		let index = index_of(&[("FSX Play 2", &shipped_alt)]);
		let mut user = shipped_alt.clone();
		assert_eq!(merge_set4(&mut user, &bundled_alt, &ctx("FSX Play 2", &index, &[])), vec![2, 5, 11]);
		assert_eq!(user["keys"][2], bundled_alt["keys"][2]);
		let mut user = shipped_alt.clone();
		user["keys"][2] = custom_image(&user["keys"][2], "data:mine");
		assert_eq!(merge_set4(&mut user, &bundled_alt, &ctx("FSX Play 2", &index, &[])), vec![2, 5, 11]);
		assert_eq!(user["keys"][2]["settings"]["down"], "[k(Alt,p),k(uni('h'),c),k(Alt,r)]");
		assert_eq!(user["keys"][2]["states"][0]["image_override"], "data:mine");
		// Unlisted profiles only get strip tiles, and only where the shipped page had them empty.
		let index = index_of(&[("Muni Golf", &serde_json::json!({ "keys": [] }))]);
		let mut user = serde_json::json!({ "keys": [] });
		assert_eq!(merge_set4(&mut user, &bundled, &ctx("Muni Golf", &index, &[])), vec![5, 11]);
	}

	#[test]
	fn set5_puts_logo_and_temps_on_golf_home_only() {
		let strip = |uuid: &str| serde_json::json!({"action": {"uuid": uuid}, "settings": {}, "states": [{"image": "x"}]});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[5] = strip("com.simtuner.golfdeck.strip.logo");
		bundled_keys[11] = strip("com.simtuner.golfdeck.strip.cputemp");
		bundled_keys[17] = strip("com.simtuner.golfdeck.strip.gputemp");
		bundled_keys[0] = input("[k(uni('z'),c)]");
		let bundled = serde_json::json!({ "keys": bundled_keys });

		// 2.14.6 Golf Home as shipped: adaptive tiles on 5/11/17.
		let mut shipped_keys = vec![serde_json::Value::Null; 18];
		shipped_keys[5] = strip("com.simtuner.golfdeck.strip.auto.club");
		shipped_keys[11] = strip("com.simtuner.golfdeck.strip.auto.distance");
		shipped_keys[17] = strip("com.simtuner.golfdeck.strip.auto.speed");
		let index = index_of(&[(GOLF_HOME, &serde_json::json!({ "keys": shipped_keys.clone() })), (GOLF_HOME, &serde_json::json!({ "keys": [] }))]);

		// The user put their own key on 17, chose a different strip tile for 11 and edited key 0.
		let mut user_keys = shipped_keys.clone();
		user_keys[0] = input("[k(uni('q'),c)]");
		user_keys[11] = strip("com.simtuner.golfdeck.strip.gputemp");
		user_keys[17] = input("[k(uni('x'),c)]");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set5(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])), vec![5]);
		assert_eq!(user["keys"][5]["action"]["uuid"], "com.simtuner.golfdeck.strip.logo");
		assert_eq!(user["keys"][11]["action"]["uuid"], "com.simtuner.golfdeck.strip.gputemp", "user's tile kept");
		assert_eq!(user["keys"][17]["settings"]["down"], "[k(uni('x'),c)]");
		assert_eq!(user["keys"][0]["settings"]["down"], "[k(uni('q'),c)]");
		// Second run is a no-op; short key arrays (shipped empty) are padded and filled.
		assert!(merge_set5(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])).is_empty());
		let mut user = serde_json::json!({ "keys": [] });
		assert_eq!(merge_set5(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])), vec![5, 11, 17]);
		// Other pages keep their adaptive tiles.
		let mut user = serde_json::json!({ "keys": [] });
		assert!(merge_set5(&mut user, &bundled, &ctx("Muni Golf", &index, &[])).is_empty());
	}

	#[test]
	fn set6_fills_only_slots_that_were_shipped_empty() {
		let info = |uuid: &str| serde_json::json!({"action": {"uuid": uuid}, "settings": {}, "states": [{"image": "x"}]});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		for (i, k) in ["time", "date", "weather", "device", "today"].iter().enumerate() {
			bundled_keys[12 + i] = info(&format!("com.simtuner.golfdeck.strip.info.{k}"));
		}
		bundled_keys[0] = input("[k(uni('z'),c)]");
		let bundled = serde_json::json!({ "keys": bundled_keys });
		let index = index_of(&[(GOLF_HOME, &serde_json::json!({ "keys": [] }))]);

		// Alec put a key on 14; 0 is empty but outside 12–16.
		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[14] = input("[k(uni('x'),c)]");
		let mut user = serde_json::json!({ "keys": user_keys });
		assert_eq!(merge_set6(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])), vec![12, 13, 15, 16]);
		assert_eq!(user["keys"][12]["action"]["uuid"], "com.simtuner.golfdeck.strip.info.time");
		assert_eq!(user["keys"][14]["settings"]["down"], "[k(uni('x'),c)]");
		assert!(user["keys"][0].is_null());
		assert!(merge_set6(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])).is_empty());
		// A short key array (OpenDeck trims trailing nulls) is padded.
		let mut user = serde_json::json!({ "keys": [null, null] });
		assert_eq!(merge_set6(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])), vec![12, 13, 14, 15, 16]);
		// A slot no release shipped empty was cleared by the user: it stays empty.
		let mut full = vec![serde_json::Value::Null; 18];
		full[13] = input("[k(uni('m'),c)]");
		let index = index_of(&[(GOLF_HOME, &serde_json::json!({ "keys": full }))]);
		let mut user = serde_json::json!({ "keys": [] });
		assert_eq!(merge_set6(&mut user, &bundled, &ctx(GOLF_HOME, &index, &[])), vec![12, 14, 15, 16]);
		// Other pages are untouched.
		let mut user = serde_json::json!({ "keys": [] });
		assert!(merge_set6(&mut user, &bundled, &ctx("Muni Golf", &index, &[])).is_empty());
	}

	#[test]
	fn whole_page_replacements_only_touch_unedited_pages() {
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[2] = st_key("alt+5", "Sim Tuner Replay");
		bundled_keys[6] = st_key("alt+8", "");
		let bundled = keyed(bundled_keys);
		let old = keyed(vec![input("[k(uni('m'),c)]"), serde_json::Value::Null, input("[k(uni('n'),c)]")]);
		let steps: [(MergeFn, &[&str]); 5] = [(merge_set7, SET7_REPLACED), (merge_set9, SET9_REPLACED), (merge_set10, SET10_REPLACED), (merge_set11, SET11_REPLACED), (merge_set13, SET13_REPLACED)];
		for (merge, pages) in steps {
			for page in pages {
				let index = index_of(&[(page, &old)]);
				let mut user = old.clone();
				assert_eq!(merge(&mut user, &bundled, &ctx(page, &index, &[])), vec![2, 6], "{page}");
				assert_eq!(user, bundled);
				// Already new: no change, no backup.
				assert!(merge(&mut user, &bundled, &ctx(page, &index, &[])).is_empty());

				// Edited (one key rebound, or just a new title): kept exactly.
				for edit in 0..2 {
					let mut edited = old.clone();
					if edit == 0 {
						edited["keys"][0]["settings"]["down"] = serde_json::json!("[k(uni('q'),c)]");
					} else {
						edited["keys"][0]["states"] = serde_json::json!([{ "text_override": "My key" }]);
					}
					let mut user = edited.clone();
					let c = ctx(page, &index, &[]);
					assert!(merge(&mut user, &bundled, &c).is_empty(), "{page} edit {edit}");
					assert_eq!(user, edited);
					assert_eq!(c.notes.into_inner(), vec![page.to_string()]);
				}
			}
			for page in ["Golf Home", "GSPro", "Muni Golf"].into_iter().filter(|page| !pages.contains(page)) {
				let index = index_of(&[(page, &old)]);
				let mut user = old.clone();
				assert!(merge(&mut user, &bundled, &ctx(page, &index, &[])).is_empty(), "{page}");
				assert_eq!(user, old);
			}
		}
	}

	#[test]
	fn set8_updates_sim_tuner_play_key_and_pack_eye_keys_only() {
		let st = |keys: &str, profile: &str| serde_json::json!({"action": {"uuid": "com.simtuner.golfdeck.strip.st.key"}, "settings": {"keys": keys, "profile": profile}, "states": [{"image": "x"}]});
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		bundled_keys[1] = st("alt+2", "Sim Tuner Range");
		let bundled = serde_json::json!({ "keys": bundled_keys });
		let shipped = serde_json::json!({ "keys": [null, st("alt+3", "Sim Tuner Play")] });
		let index = index_of(&[("Sim Tuner", &shipped)]);
		let mut user = shipped.clone();
		assert_eq!(merge_set8(&mut user, &bundled, &ctx("Sim Tuner", &index, &[])), vec![1]);
		assert_eq!(user["keys"][1]["settings"]["profile"], "Sim Tuner Range");
		assert!(merge_set8(&mut user, &bundled, &ctx("Sim Tuner", &index, &[])).is_empty());
		// A key the user put there is kept.
		let mut user = serde_json::json!({ "keys": [null, st("alt+4", "")] });
		assert!(merge_set8(&mut user, &bundled, &ctx("Sim Tuner", &index, &[])).is_empty());
		// The user's edited Sim Tuner Play page was kept: its key stays so the page is still reachable.
		let kept = vec!["Sim Tuner Play".to_owned()];
		let mut user = shipped.clone();
		assert!(merge_set8(&mut user, &bundled, &ctx("Sim Tuner", &index, &kept)).is_empty());

		let old_images: Vec<String> = serde_json::from_str(IT_EYE_OLD_IMAGES).unwrap();
		assert_eq!(old_images.len(), 4);
		let eye = |n: usize, image: &str, lower: bool| {
			let alt = if lower { "alt" } else { "Alt" };
			serde_json::json!({"action": {"uuid": "com.amansprojects.starterpack.inputsimulation"},
				"settings": {"down": format!("[k({alt},p),k(uni('{n}'),c),k({alt},r)]"), "up": ""},
				"states": [{"image": image, "image_override": image}]})
		};
		let mut bundled_keys = vec![serde_json::Value::Null; 18];
		for i in 0..4 {
			bundled_keys[12 + i] = eye(i + 1, "data:new-pink", false);
		}
		let bundled = serde_json::json!({ "keys": bundled_keys });
		let mut user_keys = vec![serde_json::Value::Null; 18];
		user_keys[12] = eye(1, &old_images[0], false); // pack key → updated
		user_keys[13] = eye(2, &old_images[1], true); // 2.14.5 binding → updated
		user_keys[14] = eye(3, "data:my-own-icon", false); // custom icon → kept
		let mut rebound = eye(4, &old_images[3], false);
		rebound["settings"]["down"] = serde_json::json!("[k(uni('e'),c)]"); // rebound → kept
		user_keys[15] = rebound;
		let mut titled = eye(4, &old_images[3], false);
		titled["states"][0]["text_override"] = serde_json::json!("Eye 4"); // own title → kept
		user_keys[16] = titled.clone();
		// The pack shipped 12–16 with the orange keys (both bindings).
		let mut shipped_keys = vec![serde_json::Value::Null; 18];
		for i in 0..5 {
			shipped_keys[12 + i] = eye((i % 4) + 1, &old_images[i % 4], false);
		}
		let mut shipped_lower = shipped_keys.clone();
		shipped_lower[13] = eye(2, &old_images[1], true);
		let index = index_of(&[("Infinite Tees", &serde_json::json!({ "keys": shipped_keys })), ("Infinite Tees", &serde_json::json!({ "keys": shipped_lower }))]);
		let mut user = serde_json::json!({ "keys": user_keys });
		let none = ShippedIndex::default();
		assert!(merge_set8(&mut user.clone(), &bundled, &ctx("Infinite Tees", &none, &[])).is_empty(), "nothing counts as shipped without the index");
		assert_eq!(merge_set8(&mut user, &bundled, &ctx("Infinite Tees", &index, &[])), vec![12, 13]);
		assert_eq!(user["keys"][12]["states"][0]["image"], "data:new-pink");
		assert_eq!(user["keys"][14]["states"][0]["image"], "data:my-own-icon");
		assert_eq!(user["keys"][15]["settings"]["down"], "[k(uni('e'),c)]");
		assert_eq!(user["keys"][16]["states"][0]["text_override"], "Eye 4", "own title kept");
		assert!(merge_set8(&mut user, &bundled, &ctx("Infinite Tees", &index, &[])).is_empty());
		let mut other = user.clone();
		assert!(merge_set8(&mut other, &bundled, &ctx("GSPro", &none, &[])).is_empty());
	}

	#[test]
	fn set12_swaps_tgc_for_square_golf_on_golf_home_only() {
		let switch = |profile: &str| serde_json::json!({"action": {"uuid": SWITCH_PROFILE_UUID}, "settings": {"profile": profile}, "states": [{"image": format!("data:{profile}")}]});
		let mut old_keys = vec![serde_json::Value::Null; 18];
		old_keys[0] = switch("GSPro");
		old_keys[6] = switch("TGC 2019");
		old_keys[9] = switch("Custom Page");
		let old = keyed(old_keys);
		let mut new_keys = vec![serde_json::Value::Null; 18];
		new_keys[0] = switch("GSPro");
		new_keys[6] = switch("Square Golf");
		let bundled = keyed(new_keys);
		let none = ShippedIndex::default();

		let mut user = old.clone();
		assert_eq!(merge_set12(&mut user, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![6]);
		assert_eq!(user["keys"][6], bundled["keys"][6]);
		assert_eq!(user["keys"][9]["settings"]["profile"], "Custom Page", "user keys kept");
		assert!(merge_set12(&mut user, &bundled, &ctx(GOLF_HOME, &none, &[])).is_empty());

		// The user moved TGC 2019 to key 3: Square Golf takes key 3.
		let mut moved = old.clone();
		moved["keys"][3] = moved["keys"][6].take();
		assert_eq!(merge_set12(&mut moved, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![3]);
		assert_eq!(moved["keys"][3]["settings"]["profile"], "Square Golf");

		// Square Golf already merged elsewhere: TGC key left alone.
		let mut merged = old.clone();
		merged["keys"][12] = switch("Square Golf");
		assert!(merge_set12(&mut merged, &bundled, &ctx(GOLF_HOME, &none, &[])).is_empty());

		// The user's edited TGC 2019 page was kept: its key stays.
		let kept = vec!["TGC 2019".to_owned()];
		let mut user = old.clone();
		assert!(merge_set12(&mut user, &bundled, &ctx(GOLF_HOME, &none, &kept)).is_empty());
		assert_eq!(user, old);

		// No TGC key (user removed it): nothing to do. Other pages: untouched.
		let mut removed = old.clone();
		removed["keys"][6] = serde_json::Value::Null;
		assert!(merge_set12(&mut removed, &bundled, &ctx(GOLF_HOME, &none, &[])).is_empty());
		for page in ["GSPro", "Sim Tuner", "TGC 2019"] {
			let mut user = old.clone();
			assert!(merge_set12(&mut user, &bundled, &ctx(page, &none, &[])).is_empty(), "{page}");
			assert_eq!(user, old);
		}
		assert_eq!(PROFILE_SET, 19);
	}


	/// Set 16 (2.16.11): Golf Home gets ShotForge on the top row where Sim Tuner was, and Sim Tuner moves to
	/// where the ProTee Play key was.
	#[test]
	fn set16_puts_shotforge_on_the_top_row_and_moves_sim_tuner_to_the_protee_key() {
		let bundled: serde_json::Value = serde_json::from_str(BUNDLED_GOLF_HOME).unwrap();
		let profile = |page: &serde_json::Value, i: usize| page["keys"][i]["settings"]["profile"].as_str().unwrap_or("").to_owned();
		let layout: Vec<String> = (0..11).map(|i| profile(&bundled, i)).collect();
		assert_eq!(layout, ["GSPro", "PurePlay", "Muni Golf", "ShotForge", "Awesome Golf", "", "Square Golf", "Sim Tuner", "Creative Golf", "FSX Play", "Infinite Tees"]);
		assert!(!bundled.to_string().contains("ProTee"), "no ProTee Play tile on Golf Home");

		let switch = |profile: &str, context: &str| serde_json::json!({"action": {"uuid": SWITCH_PROFILE_UUID}, "settings": {"profile": profile}, "states": [{"image": format!("data:{profile}")}], "context": context});
		let mut old_keys = vec![serde_json::Value::Null; 18];
		for (i, p) in [(0, "GSPro"), (1, "PurePlay"), (2, "Muni Golf"), (3, "Sim Tuner"), (4, "Awesome Golf"), (6, "Square Golf"), (7, "ProTee Play"), (8, "Creative Golf"), (9, "FSX Play"), (10, "Infinite Tees")] {
			old_keys[i] = switch(p, &format!("Keypad.{i}.0"));
		}
		let old = keyed(old_keys);
		let none = ShippedIndex::default();

		// Default 2.16.10 layout: ShotForge on key 3, Sim Tuner on key 7, contexts follow the slot.
		let mut user = old.clone();
		assert_eq!(merge_set16(&mut user, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![3, 7]);
		assert_eq!(profile(&user, 3), "ShotForge");
		assert_eq!(user["keys"][3]["states"], bundled["keys"][3]["states"]);
		assert_eq!(user["keys"][3]["context"], "Keypad.3.0");
		assert_eq!(user["keys"][7]["settings"]["profile"], "Sim Tuner");
		assert_eq!(user["keys"][7]["states"], old["keys"][3]["states"], "the user's own Sim Tuner key moves");
		assert_eq!(user["keys"][7]["context"], "Keypad.7.0");
		for i in (0..18).filter(|i| *i != 3 && *i != 7) {
			assert_eq!(user["keys"][i], old["keys"][i], "key {i}");
		}
		assert!(merge_set16(&mut user, &bundled, &ctx(GOLF_HOME, &none, &[])).is_empty(), "idempotent");

		// Rearranged Golf Home: ShotForge goes where the Sim Tuner key is, Sim Tuner where the ProTee Play key is.
		let mut moved = old.clone();
		moved["keys"].as_array_mut().unwrap().swap(3, 9);
		moved["keys"].as_array_mut().unwrap().swap(7, 1);
		assert_eq!(merge_set16(&mut moved, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![1, 9]);
		assert_eq!(profile(&moved, 9), "ShotForge");
		assert_eq!(profile(&moved, 1), "Sim Tuner");

		// Restyled Sim Tuner key keeps its look when it moves.
		let mut styled = old.clone();
		styled["keys"][3]["states"][0]["image"] = serde_json::json!("data:mine");
		assert_eq!(merge_set16(&mut styled, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![3, 7]);
		assert_eq!(styled["keys"][7]["states"][0]["image"], "data:mine");

		// Sim Tuner key removed: the ProTee Play key becomes ShotForge, Sim Tuner is not put back.
		let mut no_st = old.clone();
		no_st["keys"][3] = serde_json::Value::Null;
		assert_eq!(merge_set16(&mut no_st, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![7]);
		assert_eq!(profile(&no_st, 7), "ShotForge");
		assert!(no_st["keys"][3].is_null());

		// ProTee Play key removed: nothing moves, Sim Tuner stays.
		let mut no_pt = old.clone();
		no_pt["keys"][7] = serde_json::Value::Null;
		let no_pt_before = no_pt.clone();
		assert!(merge_set16(&mut no_pt, &bundled, &ctx(GOLF_HOME, &none, &[])).is_empty());
		assert_eq!(no_pt, no_pt_before);

		// Other pages are untouched.
		for page in ["GSPro", "Sim Tuner", "ProTee Play", "ShotForge"] {
			let mut user = old.clone();
			assert!(merge_set16(&mut user, &bundled, &ctx(page, &none, &[])).is_empty(), "{page}");
			assert_eq!(user, old);
		}

		// Whole run from set 14 (2.16.10) on an unedited deck: Golf Home becomes the bundled layout, backed up.
		let deck = Deck::new("set16");
		for entry in fs::read_dir(pack_dir()).unwrap().flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			if !name.ends_with(".json") {
				continue;
			}
			fs::copy(entry.path(), deck.bundled.join(&name)).unwrap();
			if !name.starts_with("ShotForge") {
				fs::copy(entry.path(), deck.dest.join(&name)).unwrap();
			}
		}
		let mut home = bundled.clone();
		home["keys"][7] = switch("ProTee Play", "Keypad.7.0");
		home["keys"][3] = bundled["keys"][7].clone();
		home["keys"][3]["context"] = serde_json::json!("Keypad.3.0");
		fs::write(deck.dest.join(GOLF_HOME_FILE), serde_json::to_vec_pretty(&home).unwrap()).unwrap();
		let report = upgrade_pages(&deck.upgrade(14, ShippedIndex::bundled())).unwrap();
		assert!(report.updated.contains(&GOLF_HOME.to_owned()), "{report:?}");
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join(GOLF_HOME_FILE)).unwrap()).unwrap();
		assert_eq!(profile(&saved, 3), "ShotForge");
		assert_eq!(profile(&saved, 7), "Sim Tuner");
		assert!(deck.backups.join("set16").join(GOLF_HOME_FILE).is_file());
		assert!(deck.dest.join("ProTee Play.json").is_file() && deck.dest.join("ProTee Play 2.json").is_file());
	}


	/// Set 17 (2.16.12): Golf Home's ShotForge key turns blue and its FSX Play key turns red, only where the key
	/// still shows the 2.16.11 icon.
	#[test]
	fn set17_recolours_shotforge_blue_and_fsx_red_only_with_the_old_icons() {
		use base64::Engine;
		let bundled: serde_json::Value = serde_json::from_str(BUNDLED_GOLF_HOME).unwrap();
		let uri = |bytes: &[u8]| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
		let image = |page: &serde_json::Value, i: usize| page["keys"][i]["states"][0]["image"].as_str().unwrap().to_owned();
		assert_eq!(bundled["keys"][3]["settings"]["profile"], "ShotForge");
		assert_eq!(bundled["keys"][9]["settings"]["profile"], "FSX Play");
		assert_eq!(image(&bundled, 3), uri(&fs::read("../simtuner/icons/95x95/mode_shotforge.png").unwrap()));
		assert_eq!(image(&bundled, 9), uri(&fs::read("../simtuner/icons/95x95/mode_fsx.png").unwrap()));
		assert_ne!(image(&bundled, 3), uri(SET17_OLD_SHOTFORGE_ICON));
		assert_ne!(image(&bundled, 9), uri(SET17_OLD_FSX_ICON));

		// The 2.16.11 Golf Home.
		let mut old = bundled.clone();
		for (i, icon) in [(3, SET17_OLD_SHOTFORGE_ICON), (9, SET17_OLD_FSX_ICON)] {
			old["keys"][i]["states"][0]["image"] = serde_json::json!(uri(icon));
			old["keys"][i]["states"][0]["image_override"] = serde_json::json!(uri(icon));
		}
		let none = ShippedIndex::default();
		let mut user = old.clone();
		assert_eq!(merge_set17(&mut user, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![3, 9]);
		assert!(golf_home_matches(&user, &bundled));
		assert_eq!(user["keys"][3]["states"][0]["image_override"], bundled["keys"][3]["states"][0]["image_override"]);
		assert_eq!(user["keys"][9]["states"][0]["image_override"], bundled["keys"][9]["states"][0]["image_override"]);
		assert!(merge_set17(&mut user, &bundled, &ctx(GOLF_HOME, &none, &[])).is_empty(), "idempotent");

		// Moved keys are recoloured wherever they are.
		let mut moved = old.clone();
		moved["keys"].as_array_mut().unwrap().swap(3, 8);
		assert_eq!(merge_set17(&mut moved, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![8, 9]);
		assert_eq!(image(&moved, 8), image(&bundled, 3));

		// A key the user gave its own icon keeps it; the other key still changes.
		let mut custom = old.clone();
		custom["keys"][3]["states"][0]["image"] = serde_json::json!("data:image/png;base64,bWluZQ==");
		custom["keys"][3]["states"][0]["image_override"] = serde_json::json!("data:image/png;base64,bWluZQ==");
		assert_eq!(merge_set17(&mut custom, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![9]);
		assert_eq!(image(&custom, 3), "data:image/png;base64,bWluZQ==");

		// A removed key is not put back.
		let mut removed = old.clone();
		removed["keys"][9] = serde_json::Value::Null;
		assert_eq!(merge_set17(&mut removed, &bundled, &ctx(GOLF_HOME, &none, &[])), vec![3]);
		assert!(removed["keys"][9].is_null());

		// Other pages are untouched.
		for page in ["FSX Play", "ShotForge", "GSPro"] {
			let mut user = old.clone();
			assert!(merge_set17(&mut user, &bundled, &ctx(page, &none, &[])).is_empty(), "{page}");
			assert_eq!(user, old);
		}

		// Whole run from set 16 (2.16.11): Golf Home recoloured and backed up under set17/.
		let deck = Deck::new("set17");
		for entry in fs::read_dir(pack_dir()).unwrap().flatten() {
			let name = entry.file_name();
			if name.to_string_lossy().ends_with(".json") {
				fs::copy(entry.path(), deck.bundled.join(&name)).unwrap();
				fs::copy(entry.path(), deck.dest.join(&name)).unwrap();
			}
		}
		fs::write(deck.dest.join(GOLF_HOME_FILE), serde_json::to_vec_pretty(&old).unwrap()).unwrap();
		let report = upgrade_pages(&deck.upgrade(16, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.updated, vec![GOLF_HOME.to_owned()], "{report:?}");
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join(GOLF_HOME_FILE)).unwrap()).unwrap();
		assert!(golf_home_matches(&saved, &bundled));
		assert!(deck.backups.join("set17").join(GOLF_HOME_FILE).is_file());
	}

	// --- whole runs on a page folder ----------------------------------------------------------------

	struct Deck {
		root: PathBuf,
		dest: PathBuf,
		bundled: PathBuf,
		backups: PathBuf,
	}

	impl Deck {
		fn new(name: &str) -> Self {
			let root = temp(name);
			let deck = Deck { dest: root.join("profiles/99-TEST"), bundled: root.join("bundled"), backups: root.join("golfdeck-backups/99-TEST"), root };
			fs::create_dir_all(&deck.dest).unwrap();
			fs::create_dir_all(&deck.bundled).unwrap();
			deck
		}

		fn upgrade<'a>(&'a self, applied: u32, shipped: &'a ShippedIndex) -> Upgrade<'a> {
			Upgrade { dest: &self.dest, bundled: &self.bundled, device_id: "99-TEST", backups: &self.backups, images: None, applied, shipped }
		}
	}

	impl Drop for Deck {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.root);
		}
	}

	#[test]
	fn retired_pages_go_only_when_unedited() {
		let deck = Deck::new("retire");
		let tgc = keyed(vec![input("[k(uni('t'),c)]")]);
		let tgc2 = keyed(vec![input("[k(uni('u'),c)]"), input("[k(uni('s'),c)]")]);
		let index = index_of(&[("TGC 2019", &tgc), ("TGC 2019 2", &tgc2)]);
		fs::write(deck.dest.join("TGC 2019.json"), serde_json::to_vec(&tgc).unwrap()).unwrap();
		let mut edited = tgc2.clone();
		edited["keys"][1] = input("[k(uni('v'),c)]");
		fs::write(deck.dest.join("TGC 2019 2.json"), serde_json::to_vec(&edited).unwrap()).unwrap();
		fs::write(deck.dest.join("GSPro.json"), br#"{"page":"gspro"}"#).unwrap();
		let (removed, kept) = retire_pages(&deck.upgrade(11, &index), "set12", SET12_RETIRED, &HashSet::new()).unwrap();
		assert_eq!(removed, vec!["TGC 2019".to_owned()]);
		assert_eq!(kept, vec!["TGC 2019 2".to_owned()]);
		assert!(!deck.dest.join("TGC 2019.json").exists());
		assert_eq!(serde_json::from_slice::<serde_json::Value>(&fs::read(deck.dest.join("TGC 2019 2.json")).unwrap()).unwrap(), edited);
		assert_eq!(fs::read(deck.dest.join("GSPro.json")).unwrap(), br#"{"page":"gspro"}"#);
		assert_eq!(serde_json::from_slice::<serde_json::Value>(&fs::read(deck.backups.join("set12/TGC 2019.json")).unwrap()).unwrap(), tgc);
		assert!(!deck.backups.join("set12/TGC 2019 2.json").exists());
	}

	fn resaved_v1_golf_home() -> serde_json::Value {
		let mut home: serde_json::Value = serde_json::from_str(GOLF_HOME_V1).unwrap();
		rewrite_device_ids(&mut home, "99-355499441494-153E");
		home["keys"][0]["settings"]["device"] = serde_json::json!("99-355499441494-153E");
		home
	}

	#[test]
	fn unedited_v1_golf_home_is_replaced() {
		let deck = Deck::new("v1");
		let v2 = br#"{"keys":[{"action":{"uuid":"com.amansprojects.starterpack.switchprofile"},"settings":{"profile":"Awesome Golf"}}]}"#;
		fs::write(deck.bundled.join("Golf Home.json"), v2).unwrap();
		fs::write(deck.bundled.join("Awesome Golf.json"), br#"{"page":"awesome"}"#).unwrap();
		let home = resaved_v1_golf_home();
		fs::write(deck.dest.join("Golf Home.json"), serde_json::to_vec_pretty(&home).unwrap()).unwrap();
		fs::write(deck.dest.join("GSPro.json"), br#"{"page":"kept"}"#).unwrap();

		let report = sync_missing_profiles(&deck.upgrade(0, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.golf_home, "replaced");
		assert_eq!(fs::read(deck.dest.join("Golf Home.json")).unwrap(), v2);
		assert_eq!(fs::read(deck.dest.join("Awesome Golf.json")).unwrap(), br#"{"page":"awesome"}"#);
		assert_eq!(fs::read(deck.dest.join("GSPro.json")).unwrap(), br#"{"page":"kept"}"#);
		assert!(deck.backups.join("golf-home/Golf Home.json").is_file());

		// The same page with one key restyled is the user's: kept, and only new sim keys go into empty slots.
		let mut styled = home.clone();
		styled["keys"][0]["states"][0]["colour"] = serde_json::json!("#00FF00");
		fs::write(deck.dest.join("Golf Home.json"), serde_json::to_vec_pretty(&styled).unwrap()).unwrap();
		let report = sync_missing_profiles(&deck.upgrade(0, ShippedIndex::bundled())).unwrap();
		assert_ne!(report.golf_home, "replaced");
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join("Golf Home.json")).unwrap()).unwrap();
		assert_eq!(saved["keys"][0]["states"][0]["colour"], "#00FF00");
	}

	#[test]
	fn edited_golf_home_is_kept_and_gains_keys_only_for_new_sims() {
		let deck = Deck::new("merge");
		let mut edited = resaved_v1_golf_home();
		edited["keys"][0]["settings"]["profile"] = serde_json::json!("Custom Page");
		let v2: serde_json::Value = serde_json::from_str(BUNDLED_GOLF_HOME).unwrap();
		fs::write(deck.bundled.join("Golf Home.json"), serde_json::to_vec(&v2).unwrap()).unwrap();
		fs::write(deck.bundled.join("Infinite Tees.json"), br#"{"page":"tees"}"#).unwrap();

		// From 2.14.3 (no seed state): every sim since then is new.
		fs::write(deck.dest.join("Golf Home.json"), serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
		let report = sync_missing_profiles(&deck.upgrade(0, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.golf_home, "merged");
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join("Golf Home.json")).unwrap()).unwrap();
		assert_eq!(saved["keys"][0]["settings"]["profile"], "Custom Page");
		assert_eq!(saved["keys"][4]["settings"]["profile"], "Awesome Golf");
		assert_eq!(saved["keys"][6]["settings"]["profile"], "Square Golf");
		assert_eq!(saved["keys"][10]["settings"]["profile"], "Infinite Tees");
		assert!(saved["keys"][5].is_null());
		assert!(deck.dest.join("Infinite Tees.json").is_file());

		// From set 11: only Square Golf (set 12) is new. Awesome Golf / Infinite Tees keys the user
		// removed stay removed, and Infinite Tees (deleted by the user) is not added back.
		fs::remove_file(deck.dest.join("Infinite Tees.json")).unwrap();
		fs::write(deck.dest.join("Golf Home.json"), serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
		let report = sync_missing_profiles(&deck.upgrade(11, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.golf_home, "merged");
		assert_eq!(report.not_readded, vec!["Infinite Tees.json".to_owned()]);
		assert!(!deck.dest.join("Infinite Tees.json").exists());
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join("Golf Home.json")).unwrap()).unwrap();
		assert_eq!(saved["keys"][6]["settings"]["profile"], "Square Golf");
		assert!(saved["keys"][4].is_null() || saved["keys"][4]["settings"]["profile"] != "Awesome Golf");
		assert!(saved["keys"][10].is_null() || saved["keys"][10]["settings"]["profile"] != "Infinite Tees");
		assert!(deck.backups.join("golf-home/Golf Home.json").is_file());
	}

	#[test]
	fn sync_adds_only_pages_new_since_the_decks_pack_and_never_overwrites() {
		let deck = Deck::new("sync");
		fs::write(deck.bundled.join("Golf Home.json"), br#"{"keys":["new-home"]}"#).unwrap();
		fs::write(deck.bundled.join("Square Golf.json"), br#"{"keys":["square"]}"#).unwrap();
		fs::write(deck.bundled.join("GSPro.json"), br#"{"keys":["gspro-new"]}"#).unwrap();
		fs::write(deck.bundled.join("GSPro 2.json"), br#"{"keys":["gspro2-new"]}"#).unwrap();
		fs::write(deck.bundled.join("Brand New Sim.json"), br#"{"keys":["brand-new"]}"#).unwrap();
		fs::write(deck.dest.join("Golf Home.json"), br#"{"keys":[{"action":{"uuid":"custom.action"},"settings":{"profile":"Nope"}}]}"#).unwrap();
		fs::write(deck.dest.join("GSPro.json"), br#"{"keys":["user-gspro"]}"#).unwrap();
		// GSPro 2 (in the pack since set 1) was deleted by the user.

		let report = sync_missing_profiles(&deck.upgrade(8, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.added, vec!["Brand New Sim.json".to_owned(), "Square Golf.json".to_owned()]);
		assert_eq!(report.not_readded, vec!["GSPro 2.json".to_owned()]);
		assert_eq!(report.golf_home, "kept");
		assert_eq!(fs::read(deck.dest.join("Golf Home.json")).unwrap(), br#"{"keys":[{"action":{"uuid":"custom.action"},"settings":{"profile":"Nope"}}]}"#);
		assert_eq!(fs::read(deck.dest.join("GSPro.json")).unwrap(), br#"{"keys":["user-gspro"]}"#);
		assert!(!deck.dest.join("GSPro 2.json").exists());

		// Unknown history (0) adds every missing page, as before.
		let report = sync_missing_profiles(&deck.upgrade(0, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.added, vec!["GSPro 2.json".to_owned()]);
		assert_eq!(fs::read(deck.dest.join("GSPro.json")).unwrap(), br#"{"keys":["user-gspro"]}"#);
	}

	#[test]
	fn sync_leaves_golf_home_when_it_already_matches_the_bundle() {
		let deck = Deck::new("same");
		let home = br#"{"page":"golf-home-v2"}"#;
		fs::write(deck.bundled.join("Golf Home.json"), home).unwrap();
		fs::write(deck.dest.join("Golf Home.json"), home).unwrap();
		fs::write(deck.bundled.join("Infinite Tees.json"), br#"{"page":"tees"}"#).unwrap();
		let report = sync_missing_profiles(&deck.upgrade(0, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.golf_home, "unchanged");
		assert_eq!(report.added, vec!["Infinite Tees.json".to_owned()]);
		assert_eq!(fs::read(deck.dest.join("Golf Home.json")).unwrap(), home);
	}

	/// A deck on the set-14 pack (2.16.10), with a customised GSPro page and a rearranged Golf Home, gets the
	/// ShotForge pages from set 15, and set 16 moves ShotForge onto Golf Home.
	#[test]
	fn set15_adds_the_shotforge_pages_and_leaves_every_other_page_alone() {
		let deck = Deck::new("set15");
		for entry in fs::read_dir(pack_dir()).unwrap().flatten() {
			fs::copy(entry.path(), deck.bundled.join(entry.file_name())).unwrap();
			let name = entry.file_name().to_string_lossy().into_owned();
			if !name.starts_with("ShotForge") {
				fs::copy(entry.path(), deck.dest.join(&name)).unwrap();
			}
		}
		let read = |name: &str| serde_json::from_slice::<serde_json::Value>(&fs::read(deck.dest.join(name)).unwrap()).unwrap();
		let mut gspro = read("GSPro.json");
		gspro["keys"][0]["settings"]["down"] = serde_json::json!("[k(uni('x'),c)]");
		fs::write(deck.dest.join("GSPro.json"), serde_json::to_vec_pretty(&gspro).unwrap()).unwrap();
		// The deck's Golf Home as 2.16.10 shipped it: Sim Tuner on key 3, ProTee Play on key 7.
		let mut home = read("Golf Home.json");
		let old_sim_tuner = home["keys"][7].clone();
		let mut protee = home["keys"][8].clone();
		protee["settings"]["profile"] = serde_json::json!("ProTee Play");
		protee["context"] = serde_json::json!("Keypad.7.0");
		home["keys"][7] = protee;
		home["keys"][3] = old_sim_tuner;
		home["keys"][3]["context"] = serde_json::json!("Keypad.3.0");
		home["keys"].as_array_mut().unwrap().swap(0, 2);
		fs::write(deck.dest.join("Golf Home.json"), serde_json::to_vec_pretty(&home).unwrap()).unwrap();
		let mut before: HashMap<String, Vec<u8>> = HashMap::new();
		for entry in fs::read_dir(&deck.dest).unwrap().flatten() {
			before.insert(entry.file_name().to_string_lossy().into_owned(), fs::read(entry.path()).unwrap());
		}

		let report = upgrade_pages(&deck.upgrade(14, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.added, vec!["ShotForge 2.json".to_owned(), "ShotForge.json".to_owned()], "{report:?}");
		assert_eq!(report.updated, vec![GOLF_HOME.to_owned()], "{report:?}");
		assert!(report.retired.is_empty(), "{report:?}");
		for (name, bytes) in &before {
			if name == GOLF_HOME_FILE {
				continue;
			}
			assert_eq!(&fs::read(deck.dest.join(name)).unwrap(), bytes, "{name} changed");
		}
		// Set 16: the rearranged Golf Home keeps its arrangement, except the Sim Tuner key (key 3) becomes the
		// ShotForge key and the Sim Tuner key moves to the ProTee Play key (key 7).
		let home_before: serde_json::Value = serde_json::from_slice(&before[GOLF_HOME_FILE]).unwrap();
		let home_after = read(GOLF_HOME_FILE);
		assert_eq!(home_after["keys"][3]["settings"]["profile"], "ShotForge");
		assert_eq!(home_after["keys"][7]["settings"]["profile"], "Sim Tuner");
		assert_eq!(home_after["keys"][7], {
			let mut moved = home_before["keys"][3].clone();
			moved["context"] = home_before["keys"][7]["context"].clone();
			moved
		});
		for i in (0..18).filter(|i| *i != 3 && *i != 7) {
			assert_eq!(home_after["keys"][i], home_before["keys"][i], "Golf Home key {i}");
		}
		for name in ["ShotForge.json", "ShotForge 2.json"] {
			assert!(deck.dest.join(name).exists(), "{name} missing");
		}

		// Once on set 15, a ShotForge page the user deleted is not put back.
		fs::remove_file(deck.dest.join("ShotForge 2.json")).unwrap();
		let report = sync_missing_profiles(&deck.upgrade(15, ShippedIndex::bundled())).unwrap();
		assert!(report.added.is_empty());
		assert_eq!(report.not_readded, vec!["ShotForge 2.json".to_owned()]);
	}

	/// A deck last on the set-8 pack (2.14.12) where the user customised pages, upgraded to the current
	/// pack (sets 9–12 run): every edit survives, the deleted page stays deleted, only Square Golf is added.
	#[test]
	fn upgrade_from_set_8_keeps_every_customised_page() {
		let deck = Deck::new("e2e");
		let source = pack_dir();
		for entry in fs::read_dir(&source).unwrap().flatten() {
			fs::copy(entry.path(), deck.bundled.join(entry.file_name())).unwrap();
			if entry.file_name() != "Square Golf.json" {
				fs::copy(entry.path(), deck.dest.join(entry.file_name())).unwrap();
			}
		}
		let read = |name: &str| serde_json::from_slice::<serde_json::Value>(&fs::read(deck.dest.join(name)).unwrap()).unwrap();
		let write = |name: &str, value: &serde_json::Value| fs::write(deck.dest.join(name), serde_json::to_vec_pretty(value).unwrap()).unwrap();
		// Customise: rebind a Range key, retitle a Neon Links key, move Golf Home keys, delete GSPro 2,
		// keep an edited TGC 2019 page, add a page of the user's own.
		let mut range = read("Sim Tuner Range.json");
		range["keys"][0]["settings"]["keys"] = serde_json::json!("ctrl+q");
		write("Sim Tuner Range.json", &range);
		let mut neon = read("Sim Tuner Neon Links.json");
		let slot = neon["keys"].as_array().unwrap().iter().position(|slot| !is_empty_slot(slot)).unwrap();
		neon["keys"][slot]["states"][0]["text_override"] = serde_json::json!("Mine");
		write("Sim Tuner Neon Links.json", &neon);
		let mut home = read("Golf Home.json");
		home["keys"].as_array_mut().unwrap().swap(0, 1);
		let square = home["keys"].as_array().unwrap().iter().position(|slot| slot_signature(slot).is_some_and(|sig| sig.profile == SET12_NEW_SIM)).unwrap();
		home["keys"][square] = serde_json::Value::Null;
		write("Golf Home.json", &home);
		fs::remove_file(deck.dest.join("GSPro 2.json")).unwrap();
		let tgc = keyed(vec![input("[k(uni('t'),c)]"), input("[k(uni('w'),c)]")]);
		write("TGC 2019.json", &tgc);
		write("My Page.json", &keyed(vec![input("[k(uni('z'),c)]")]));
		let mut before: HashMap<String, Vec<u8>> = HashMap::new();
		for entry in fs::read_dir(&deck.dest).unwrap().flatten() {
			before.insert(entry.file_name().to_string_lossy().into_owned(), fs::read(entry.path()).unwrap());
		}

		let report = upgrade_pages(&deck.upgrade(8, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.added, vec!["Square Golf.json".to_owned()]);
		assert_eq!(report.not_readded, vec!["GSPro 2.json".to_owned()]);
		assert!(report.retired.is_empty(), "{report:?}");
		assert!(report.kept.contains(&"TGC 2019".to_owned()), "{report:?}");
		assert!(report.kept.contains(&"Sim Tuner Range".to_owned()), "{report:?}");
		assert!(!deck.dest.join("GSPro 2.json").exists());
		for (name, bytes) in &before {
			if name == "Golf Home.json" {
				continue;
			}
			assert_eq!(&fs::read(deck.dest.join(name)).unwrap(), bytes, "{name} changed");
		}
		// Golf Home: the user's arrangement is kept; the changes are the new Square Golf key in an empty slot and,
		// from set 16, the ShotForge key where Sim Tuner was, with Sim Tuner moved to the ProTee Play key.
		let after = read("Golf Home.json");
		let before_home: serde_json::Value = serde_json::from_slice(&before["Golf Home.json"]).unwrap();
		let keys_after = after["keys"].as_array().unwrap();
		for (i, slot) in before_home["keys"].as_array().unwrap().iter().enumerate() {
			if !is_empty_slot(slot) && i != 3 && i != 7 {
				assert_eq!(slot_signature(&keys_after[i]), slot_signature(slot), "Golf Home key {i}");
			}
		}
		assert_eq!(keys_after[3]["settings"]["profile"], "ShotForge");
		assert_eq!(keys_after[7]["settings"]["profile"], "Sim Tuner");
		assert!(keys_after.iter().any(|slot| slot_signature(slot).is_some_and(|sig| sig.profile == SET12_NEW_SIM)));
	}

	#[test]
	fn set14_gspro_aim_point_sends_j_unless_the_user_changed_that_key() {
		let bundled: serde_json::Value = serde_json::from_str(include_str!("../../simtuner/profiles/GSPro.json")).unwrap();
		assert_eq!(bundled["keys"][10]["settings"]["down"], "[k(uni('j'),c)]");
		let mut old = bundled.clone();
		old["keys"][10]["settings"]["down"] = serde_json::json!("[k(F3,c)]");
		let index = ShippedIndex::bundled();

		// Unedited GSPro page from an earlier release: key 10 becomes J, nothing else changes.
		let mut user = old.clone();
		assert_eq!(merge_set14(&mut user, &bundled, &ctx("GSPro", &index, &[])), vec![10]);
		assert_eq!(user, bundled);

		// Edited elsewhere on the page, Aim Point key untouched: only key 10 changes.
		let mut edited = old.clone();
		edited["keys"][0]["settings"]["down"] = serde_json::json!("[k(uni('z'),c)]");
		let mut user = edited.clone();
		assert_eq!(merge_set14(&mut user, &bundled, &ctx("GSPro", &index, &[])), vec![10]);
		let mut expected = edited.clone();
		expected["keys"][10] = bundled["keys"][10].clone();
		assert_eq!(user, expected);

		// The user rebound the Aim Point key: kept.
		let mut rebound = old.clone();
		rebound["keys"][10]["settings"]["down"] = serde_json::json!("[k(uni('q'),c)]");
		let mut user = rebound.clone();
		assert!(merge_set14(&mut user, &bundled, &ctx("GSPro", &index, &[])).is_empty());
		assert_eq!(user, rebound);

		// The user restyled the Aim Point key: kept.
		let mut styled = old.clone();
		styled["keys"][10]["states"][0]["colour"] = serde_json::json!("#00FF00");
		let mut user = styled.clone();
		assert!(merge_set14(&mut user, &bundled, &ctx("GSPro", &index, &[])).is_empty());
		assert_eq!(user, styled);

		// Already J: no-op. Other pages: untouched.
		let mut user = bundled.clone();
		assert!(merge_set14(&mut user, &bundled, &ctx("GSPro", &index, &[])).is_empty());
		for page in ["PurePlay", "Infinite Tees", "GSPro 2"] {
			let mut user = old.clone();
			assert!(merge_set14(&mut user, &bundled, &ctx(page, &index, &[])).is_empty(), "{page}");
			assert_eq!(user, old);
		}

		// Whole run from set 13: GSPro updated and backed up under set14/.
		let deck = Deck::new("set14");
		for entry in fs::read_dir(pack_dir()).unwrap().flatten() {
			let name = entry.file_name();
			if name.to_string_lossy().ends_with(".json") {
				fs::copy(entry.path(), deck.bundled.join(&name)).unwrap();
				fs::copy(entry.path(), deck.dest.join(&name)).unwrap();
			}
		}
		fs::write(deck.dest.join("GSPro.json"), serde_json::to_vec_pretty(&old).unwrap()).unwrap();
		let report = upgrade_pages(&deck.upgrade(13, &index)).unwrap();
		assert_eq!(report.updated, vec!["GSPro".to_owned()]);
		let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join("GSPro.json")).unwrap()).unwrap();
		assert_eq!(saved["keys"][10]["settings"]["down"], "[k(uni('j'),c)]");
		assert!(deck.backups.join("set14/GSPro.json").is_file());
		let report = upgrade_pages(&deck.upgrade(14, &index)).unwrap();
		assert!(report.updated.is_empty());
	}

	// --- set 19: Muni Golf mulligan -------------------------------------------------------------

	fn set19_pages() -> (serde_json::Value, serde_json::Value) {
		let new: serde_json::Value = serde_json::from_str(include_str!("../../simtuner/profiles/Muni Golf.json")).unwrap();
		let mut old = new.clone();
		old["keys"][0]["settings"]["down"] = serde_json::json!("[k(LControl,c)]");
		old["keys"][0]["states"][0]["image"] = serde_json::json!("data:image/png;base64,b2xk");
		old["keys"][0]["states"][0]["image_override"] = serde_json::json!("data:image/png;base64,b2xk");
		(old, new)
	}

	#[test]
	fn set19_muni_mulligan_sends_ctrl_m_and_shows_the_standard_m() {
		let (_, new) = set19_pages();
		let shotforge: serde_json::Value = serde_json::from_str(include_str!("../../simtuner/profiles/ShotForge.json")).unwrap();
		let key = &new["keys"][0];
		assert_eq!(key["settings"]["down"], "[k(Control,p),k(uni('m'),c),k(Control,r)]");
		assert_eq!(key["settings"]["up"], "");
		assert!(key["states"] == shotforge["keys"][0]["states"], "Muni Mulligan icon should match the standard M mulligan icon");
		let raw: serde_json::Value = serde_json::from_str(SHIPPED_PAGES).unwrap();
		assert_eq!(raw["pages"]["Muni Golf"][page_fingerprint(&new, None)], 19);
		assert_eq!(raw["slots"]["Muni Golf"]["0"]["5024f6cb26c22f26"], 13);
	}

	#[test]
	fn set19_updates_unedited_muni_mulligan_and_keeps_user_changes() {
		use base64::Engine;
		let (old, new) = set19_pages();
		let index = index_of(&[("Muni Golf", &old), ("Muni Golf", &new)]);

		let deck = Deck::new("set19-plain");
		fs::copy(pack_dir().join("Muni Golf.json"), deck.bundled.join("Muni Golf.json")).unwrap();
		fs::copy(pack_dir().join("Muni Golf 2.json"), deck.bundled.join("Muni Golf 2.json")).unwrap();
		fs::copy(pack_dir().join("Muni Golf 2.json"), deck.dest.join("Muni Golf 2.json")).unwrap();
		fs::write(deck.dest.join("Muni Golf.json"), serde_json::to_vec_pretty(&old).unwrap()).unwrap();
		let before = fs::read(deck.dest.join("Muni Golf.json")).unwrap();
		let report = upgrade_pages(&deck.upgrade(18, &index)).unwrap();
		assert_eq!(report.updated, vec!["Muni Golf".to_owned()]);
		let read = |deck: &Deck| -> serde_json::Value { serde_json::from_slice(&fs::read(deck.dest.join("Muni Golf.json")).unwrap()).unwrap() };
		assert!(read(&deck) == new, "unedited Muni Golf page should become the new bundled page");
		assert_eq!(fs::read(deck.backups.join("set19/Muni Golf.json")).unwrap(), before);

		// Runs once: if the user later sets the old binding again, a deck on set 19 keeps it.
		fs::write(deck.dest.join("Muni Golf.json"), serde_json::to_vec_pretty(&old).unwrap()).unwrap();
		assert!(upgrade_pages(&deck.upgrade(19, &index)).unwrap().updated.is_empty());
		assert!(read(&deck) == old);
		let mut already = new.clone();
		assert!(merge_set19(&mut already, &new, &ctx("Muni Golf", &index, &[])).is_empty());

		// Other edits on the page stay; only the Mulligan key changes.
		let mut user = old.clone();
		user["keys"][1]["settings"]["down"] = serde_json::json!("[k(uni('z'),c)]");
		let mut expected = user.clone();
		expected["keys"][0] = new["keys"][0].clone();
		assert_eq!(merge_set19(&mut user, &new, &ctx("Muni Golf", &index, &[])), vec![0]);
		assert!(user == expected);

		// The user changed the Mulligan binding or its look: kept.
		let mut rebound = old.clone();
		rebound["keys"][0]["settings"]["down"] = serde_json::json!("[k(uni('q'),c)]");
		let mut styled = old.clone();
		styled["keys"][0]["states"][0]["colour"] = serde_json::json!("#00FF00");
		let mut custom_icon = old.clone();
		custom_icon["keys"][0]["states"][0]["image_override"] = serde_json::json!("data:image/png;base64,bWluZQ==");
		let mut removed = old.clone();
		removed["keys"][0] = serde_json::Value::Null;
		for original in [rebound, styled, custom_icon, removed] {
			let mut user = original.clone();
			assert!(merge_set19(&mut user, &new, &ctx("Muni Golf", &index, &[])).is_empty());
			assert!(user == original);
		}
		let mut other = old.clone();
		assert!(merge_set19(&mut other, &new, &ctx("Muni Golf 2", &index, &[])).is_empty());
		assert!(other == old);

		// Moved by the user to another slot: updated in place.
		let mut moved = old.clone();
		moved["keys"].as_array_mut().unwrap().swap(0, 1);
		moved["keys"][1]["context"] = serde_json::json!("Keypad.1.0");
		assert_eq!(merge_set19(&mut moved, &new, &ctx("Muni Golf", &index, &[])), vec![1]);
		assert!(moved["keys"][0] == old["keys"][1]);
		assert_eq!(moved["keys"][1]["settings"], new["keys"][0]["settings"]);
		assert_eq!(moved["keys"][1]["context"], "Keypad.1.0");

		// Re-saved by the app with the icon on disk and a live context.
		let mut resaved = old.clone();
		let images = deck.root.join("images/99-TEST");
		let dir = images.join("Muni Golf").join("Keypad.0.0");
		fs::create_dir_all(&dir).unwrap();
		fs::write(dir.join("0-user.png"), base64::engine::general_purpose::STANDARD.decode("b2xk").unwrap()).unwrap();
		resaved["keys"][0]["states"][0]["image_override"] = serde_json::json!("0-user.png");
		resaved["keys"][0]["context"] = serde_json::json!("99-TEST.Muni Golf.Keypad.0.0");
		fs::write(deck.dest.join("Muni Golf.json"), serde_json::to_vec_pretty(&resaved).unwrap()).unwrap();
		let mut upgrade = deck.upgrade(18, &index);
		upgrade.images = Some(&images);
		assert_eq!(upgrade_pages(&upgrade).unwrap().updated, vec!["Muni Golf".to_owned()]);
		let saved = read(&deck);
		assert!(saved["keys"][0]["states"] == new["keys"][0]["states"]);
		assert_eq!(saved["keys"][0]["settings"], new["keys"][0]["settings"]);
		assert_eq!(saved["keys"][0]["context"], "99-TEST.Muni Golf.Keypad.0.0");

		// A deleted Muni Golf page is not restored.
		fs::remove_file(deck.dest.join("Muni Golf.json")).unwrap();
		upgrade_pages(&deck.upgrade(18, &index)).unwrap();
		assert!(!deck.dest.join("Muni Golf.json").exists());
	}

	#[test]
	fn set19_updates_interim_ctrl_n_muni_mulligan_to_ctrl_m() {
		let (old, new) = set19_pages();
		let mut interim = new.clone();
		interim["keys"][0]["settings"]["down"] = serde_json::json!("[k(Control,p),k(uni('n'),c),k(Control,r)]");
		let shipped = ShippedIndex::bundled();
		assert!(ctx("Muni Golf", shipped, &[]).slot_is_shipped(0, &new["keys"][0]));
		let mut actual_old_check = interim.clone();
		assert_eq!(merge_set19(&mut actual_old_check, &new, &ctx("Muni Golf", shipped, &[])), vec![0]);
		assert!(actual_old_check == new);

		let index = index_of(&[("Muni Golf", &old), ("Muni Golf", &interim), ("Muni Golf", &new)]);
		let deck = Deck::new("set19-interim");
		fs::copy(pack_dir().join("Muni Golf.json"), deck.bundled.join("Muni Golf.json")).unwrap();
		let write = |page: &serde_json::Value| fs::write(deck.dest.join("Muni Golf.json"), serde_json::to_vec_pretty(page).unwrap()).unwrap();
		let read = || -> serde_json::Value { serde_json::from_slice(&fs::read(deck.dest.join("Muni Golf.json")).unwrap()).unwrap() };

		// Upgrading from an earlier set with the interim key.
		write(&interim);
		assert_eq!(upgrade_pages(&deck.upgrade(18, &index)).unwrap().updated, vec!["Muni Golf".to_owned()]);
		assert!(read() == new);

		// The interim build already recorded set 19: corrected once, with a backup.
		write(&interim);
		let before = fs::read(deck.dest.join("Muni Golf.json")).unwrap();
		assert_eq!(correct_set19_interim(&deck.upgrade(19, &index), true).unwrap(), vec!["Muni Golf".to_owned()]);
		assert!(read() == new);
		assert_eq!(fs::read(deck.backups.join("set19-ctrl-m/Muni Golf.json")).unwrap(), before);
		write(&interim);
		assert!(correct_set19_interim(&deck.upgrade(19, &index), true).unwrap().is_empty());
		assert!(read() == interim);

		// Customised interim keys stay as the user left them.
		let mut styled = interim.clone();
		styled["keys"][0]["states"][0]["colour"] = serde_json::json!("#00FF00");
		let mut custom_icon = interim.clone();
		custom_icon["keys"][0]["states"][0]["image_override"] = serde_json::json!("data:image/png;base64,bWluZQ==");
		for original in [styled, custom_icon, old] {
			let deck = Deck::new("set19-interim-custom");
			fs::copy(pack_dir().join("Muni Golf.json"), deck.bundled.join("Muni Golf.json")).unwrap();
			fs::write(deck.dest.join("Muni Golf.json"), serde_json::to_vec_pretty(&original).unwrap()).unwrap();
			assert!(correct_set19_interim(&deck.upgrade(19, &index), true).unwrap().is_empty());
			let saved: serde_json::Value = serde_json::from_slice(&fs::read(deck.dest.join("Muni Golf.json")).unwrap()).unwrap();
			assert!(saved == original);
		}

		// Moved interim key is corrected in place; a deleted page is not restored.
		let mut moved = interim.clone();
		moved["keys"].as_array_mut().unwrap().swap(0, 1);
		assert_eq!(merge_set19(&mut moved, &new, &ctx("Muni Golf", &index, &[])), vec![1]);
		assert_eq!(moved["keys"][1]["settings"]["down"], "[k(Control,p),k(uni('m'),c),k(Control,r)]");
		let empty = Deck::new("set19-interim-deleted");
		fs::copy(pack_dir().join("Muni Golf.json"), empty.bundled.join("Muni Golf.json")).unwrap();
		assert!(correct_set19_interim(&empty.upgrade(19, &index), true).unwrap().is_empty());
		assert!(!empty.dest.join("Muni Golf.json").exists());
	}

	// --- set 18: ShotForge hotkeys --------------------------------------------------------------

	fn set18_new() -> [serde_json::Value; 2] {
		[
			serde_json::from_str(include_str!("../../simtuner/profiles/ShotForge.json")).unwrap(),
			serde_json::from_str(include_str!("../../simtuner/profiles/ShotForge 2.json")).unwrap(),
		]
	}

	/// The two ShotForge pages exactly as Sim Deck 2.16.13 shipped them (verified against the set-15 fingerprint).
	fn set18_old() -> [serde_json::Value; 2] {
		let [mut first, mut second] = set18_new();
		for (from, to) in [(3, 8), (4, 12), (9, 13)] {
			first["keys"][from] = second["keys"][to].take();
			first["keys"][from]["context"] = serde_json::json!(format!("Keypad.{from}.0"));
		}
		second["keys"][14] = serde_json::Value::Null;
		for (i, c) in [(0, 'm'), (2, 't'), (3, 'v'), (4, 'h'), (7, 'r'), (9, 'c'), (15, 'f')] {
			first["keys"][i]["settings"]["down"] = serde_json::json!(format!("[k(uni('{c}'),c)]"));
		}
		second["keys"][9]["settings"]["down"] = serde_json::json!("[k(uni('f'),c)]");
		for (name, page) in ["ShotForge", "ShotForge 2"].iter().zip([&first, &second]) {
			let raw: serde_json::Value = serde_json::from_str(SHIPPED_PAGES).unwrap();
			assert_eq!(raw["pages"][*name][page_fingerprint(page, None)], 15, "{name}");
		}
		[first, second]
	}

	fn set18_deck(name: &str, pages: &[serde_json::Value; 2]) -> Deck {
		let deck = Deck::new(name);
		for entry in fs::read_dir(pack_dir()).unwrap().flatten() {
			let name = entry.file_name();
			if name.to_string_lossy().ends_with(".json") {
				fs::copy(entry.path(), deck.bundled.join(&name)).unwrap();
				fs::copy(entry.path(), deck.dest.join(&name)).unwrap();
			}
		}
		for (i, name) in ["ShotForge", "ShotForge 2"].iter().enumerate() {
			fs::write(deck.dest.join(format!("{name}.json")), serde_json::to_vec_pretty(&pages[i]).unwrap()).unwrap();
		}
		deck
	}

	fn set18_read(deck: &Deck, name: &str) -> serde_json::Value {
		serde_json::from_slice(&fs::read(deck.dest.join(format!("{name}.json"))).unwrap()).unwrap()
	}

	fn set18_snapshot(deck: &Deck) -> std::collections::BTreeMap<String, Vec<u8>> {
		fs::read_dir(&deck.dest).unwrap().flatten()
			.map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).unwrap()))
			.collect()
	}

	#[test]
	fn set18_upgrades_unedited_shotforge_pages_from_2_16_13() {
		let old = set18_old();
		let new = set18_new();
		let deck = set18_deck("set18-plain", &old);
		let before = set18_snapshot(&deck);
		let report = upgrade_pages(&deck.upgrade(17, ShippedIndex::bundled())).unwrap();
		assert_eq!(report.updated, vec!["ShotForge".to_owned(), "ShotForge 2".to_owned()]);
		assert!(report.added.is_empty());
		for (i, name) in ["ShotForge", "ShotForge 2"].iter().enumerate() {
			assert_eq!(set18_read(&deck, name), new[i]);
			assert_eq!(fs::read(deck.backups.join(format!("set18/{name}.json"))).unwrap(), before[&format!("{name}.json")]);
		}
		let after = set18_snapshot(&deck);
		for (name, bytes) in &before {
			if !name.starts_with("ShotForge") {
				assert_eq!(&after[name], bytes, "{name} changed");
			}
		}
		// Running the migration again changes nothing.
		let report = upgrade_pages(&deck.upgrade(18, ShippedIndex::bundled())).unwrap();
		assert!(report.updated.is_empty());
		let report = upgrade_pages(&deck.upgrade(17, ShippedIndex::bundled())).unwrap();
		assert!(report.updated.is_empty());
		assert_eq!(set18_snapshot(&deck), after);
	}

	#[test]
	fn set18_keeps_customised_moved_and_removed_shotforge_keys() {
		let new = set18_new();
		let mut old = set18_old();
		// Rebound Mulligan, restyled Replay, and removed Flyover.
		old[0]["keys"][0]["settings"]["down"] = serde_json::json!("[k(uni('z'),c)]");
		old[0]["keys"][2]["states"][0]["colour"] = serde_json::json!("#00FF00");
		old[0]["keys"][3] = serde_json::Value::Null;
		// Heatmap moved to an empty slot on page 2.
		let mut heatmap = old[0]["keys"][4].take();
		heatmap["context"] = serde_json::json!("Keypad.14.0");
		old[1]["keys"][14] = heatmap;
		// Concede swapped with Reset Aim.
		old[0]["keys"].as_array_mut().unwrap().swap(7, 9);
		// Second-page Free-Fly removed.
		old[1]["keys"][9] = serde_json::Value::Null;

		let deck = set18_deck("set18-custom", &old);
		upgrade_pages(&deck.upgrade(17, ShippedIndex::bundled())).unwrap();
		let first = set18_read(&deck, "ShotForge");
		let second = set18_read(&deck, "ShotForge 2");
		for i in [0, 2, 3, 4, 7, 9] {
			assert_eq!(first["keys"][i], old[0]["keys"][i], "first page {i}");
		}
		assert_eq!(first["keys"][15], new[0]["keys"][15]);
		assert_eq!(second, old[1]);
	}

	#[test]
	fn set18_partial_customisation_still_updates_untouched_keys() {
		let new = set18_new();
		let mut old = set18_old();
		old[0]["keys"][0]["settings"]["down"] = serde_json::json!("[k(uni('z'),c)]");
		let custom = input("[k(uni('z'),c)]");
		old[1]["keys"][8] = custom.clone(); // blocks moving Flyover
		let deck = set18_deck("set18-partial", &old);
		upgrade_pages(&deck.upgrade(17, ShippedIndex::bundled())).unwrap();
		let first = set18_read(&deck, "ShotForge");
		let second = set18_read(&deck, "ShotForge 2");
		assert_eq!(first["keys"][0], old[0]["keys"][0]);
		assert_eq!(first["keys"][3]["settings"]["down"], "[k(uni('o'),c)]");
		assert_eq!(first["keys"][3]["states"], old[0]["keys"][3]["states"]);
		assert_eq!(second["keys"][8], custom);
		for i in [2, 4, 7, 9, 15] {
			assert_eq!(first["keys"][i], new[0]["keys"][i], "{i}");
		}
		for i in [9, 12, 13, 14] {
			assert_eq!(second["keys"][i], new[1]["keys"][i], "{i}");
		}
	}

	#[test]
	fn set18_does_not_restore_deleted_pages_or_rerun_after_user_edits() {
		let old = set18_old();
		let deck = set18_deck("set18-no-second", &old);
		fs::remove_file(deck.dest.join("ShotForge 2.json")).unwrap();
		let report = upgrade_pages(&deck.upgrade(17, ShippedIndex::bundled())).unwrap();
		assert!(!deck.dest.join("ShotForge 2.json").exists());
		assert!(report.not_readded.contains(&"ShotForge 2.json".to_owned()));
		let first = set18_read(&deck, "ShotForge");
		for (i, down) in [(3, "[k(uni('o'),c)]"), (4, "[k(uni('y'),c)]"), (9, "[k(uni('x'),c)]")] {
			assert_eq!(first["keys"][i]["settings"]["down"], down);
		}

		let deck = set18_deck("set18-no-first", &old);
		fs::remove_file(deck.dest.join("ShotForge.json")).unwrap();
		upgrade_pages(&deck.upgrade(17, ShippedIndex::bundled())).unwrap();
		assert!(!deck.dest.join("ShotForge.json").exists());
		let second = set18_read(&deck, "ShotForge 2");
		for i in [8, 12, 13] {
			assert!(second["keys"][i].is_null());
		}
		assert_eq!(second["keys"][9], set18_new()[1]["keys"][9]);
		assert_eq!(second["keys"][14], set18_new()[1]["keys"][14]);

		// Once on set 18, anything the user restores or changes by hand is left alone.
		let deck = set18_deck("set18-done", &old);
		let before = set18_snapshot(&deck);
		upgrade_pages(&deck.upgrade(18, ShippedIndex::bundled())).unwrap();
		assert_eq!(set18_snapshot(&deck), before);
	}

	#[test]
	fn set18_upgrades_resaved_pages_with_saved_images_and_live_contexts() {
		use base64::Engine;
		let mut old = set18_old();
		let deck = set18_deck("set18-resaved", &old);
		let images = deck.root.join("images/99-TEST");
		for (p, name) in ["ShotForge", "ShotForge 2"].iter().enumerate() {
			for (i, key) in old[p]["keys"].as_array_mut().unwrap().iter_mut().enumerate() {
				if key.is_null() { continue; }
				key["context"] = serde_json::json!(format!("99-TEST.{name}.Keypad.{i}.0"));
				if !key["states"][0]["image_override"].is_string() { continue; }
				let data = key["states"][0]["image_override"].as_str().unwrap().split_once(";base64,").unwrap().1.to_owned();
				let dir = images.join(name).join(format!("Keypad.{i}.0"));
				fs::create_dir_all(&dir).unwrap();
				fs::write(dir.join("0-user.png"), base64::engine::general_purpose::STANDARD.decode(data).unwrap()).unwrap();
				key["states"][0]["image_override"] = serde_json::json!("0-user.png");
				key["context"] = serde_json::json!(format!("99-TEST.{name}.Keypad.{i}.0"));
			}
			fs::write(deck.dest.join(format!("{name}.json")), serde_json::to_vec_pretty(&old[p]).unwrap()).unwrap();
		}
		let mut upgrade = deck.upgrade(17, ShippedIndex::bundled());
		upgrade.images = Some(&images);
		let report = upgrade_pages(&upgrade).unwrap();
		assert_eq!(report.updated, vec!["ShotForge".to_owned(), "ShotForge 2".to_owned()]);
		let new = set18_new();
		for (p, name) in ["ShotForge", "ShotForge 2"].iter().enumerate() {
			let page = set18_read(&deck, name);
			assert_eq!(page_fingerprint(&page, Some(&images.join(name))), page_fingerprint(&new[p], None), "{name}");
		}
		let first = set18_read(&deck, "ShotForge");
		assert_eq!(first["keys"][0]["context"], "99-TEST.ShotForge.Keypad.0.0");
		assert_eq!(first["keys"][6], old[0]["keys"][6]);
	}

	#[test]
	fn set18_clean_install_gets_the_new_shotforge_pages() {
		let deck = Deck::new("set18-clean");
		let staged = deck.root.join("staged");
		crate::golfdeck_seed::copy_bundled_into(&pack_dir(), &staged, "99-TEST").unwrap();
		let new = set18_new();
		for (i, name) in ["ShotForge", "ShotForge 2"].iter().enumerate() {
			let page: serde_json::Value = serde_json::from_slice(&fs::read(staged.join(format!("{name}.json"))).unwrap()).unwrap();
			assert_eq!(page, new[i]);
		}
	}
}


/// Private profile artwork that used to be compiled into sim-deck.exe.
///
/// Since 2.16.15 these files ship as separate data files in the installer's private resources
/// (`simdeck-artwork/`, next to `golfdeck-profiles/`), copied from the private pack folder
/// `simtuner/artwork/`. They are not part of the public source. When a file is missing or
/// unreadable, the feature that needs it is skipped and the rest of Sim Deck keeps working:
/// the Actions library shows no sim presets, and the upgrade steps that recognise the old
/// Golf Home, Eye Height images or 2.16.11 mode icons leave those keys as they are.
pub mod artwork {
	use std::path::PathBuf;

	pub const SIM_PRESETS: &str = "sim-presets.json";
	const GOLF_HOME_V1_FILE: &str = "golf-home-2.14.3.json";
	const IT_EYE_FILE: &str = "it-eye-height-orange.json";
	const SET17_SHOTFORGE_FILE: &str = "mode-shotforge-2.16.11.png";
	const SET17_FSX_FILE: &str = "mode-fsx-2.16.11.png";

	fn candidate_dirs() -> Vec<PathBuf> {
		let mut dirs = Vec::new();
		if let Some(dir) = std::env::var_os("SIMDECK_ARTWORK") {
			dirs.push(PathBuf::from(dir));
		}
		if let Some(app) = crate::APP_HANDLE.get() {
			if let Ok(dir) = tauri::Manager::path(app).resolve("simdeck-artwork", tauri::path::BaseDirectory::Resource) {
				dirs.push(dir);
			}
		}
		// Development and tests on the build machine: the private pack folder in the source tree.
		dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../simtuner/artwork"));
		dirs
	}

	/// Bytes of one artwork file, or None when no candidate folder has it.
	pub fn read(name: &str) -> Option<Vec<u8>> {
		for dir in candidate_dirs() {
			let path = dir.join(name);
			match std::fs::read(&path) {
				Ok(bytes) => return Some(bytes),
				Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
				Err(error) => log::warn!("Sim Deck artwork {} could not be read: {error}", path.display()),
			}
		}
		None
	}

	pub fn golf_home_v1() -> Option<serde_json::Value> {
		let bytes = read(GOLF_HOME_V1_FILE).or_else(|| {
			log::info!("Sim Deck artwork {GOLF_HOME_V1_FILE} is not installed; the 2.14.3 Golf Home replacement is skipped");
			None
		})?;
		match serde_json::from_slice(&bytes) {
			Ok(value) => Some(value),
			Err(error) => {
				log::warn!("Sim Deck artwork {GOLF_HOME_V1_FILE} is not JSON ({error}); the 2.14.3 Golf Home replacement is skipped");
				None
			}
		}
	}

	pub fn it_eye_old_images() -> Vec<String> {
		read(IT_EYE_FILE).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
	}

	pub fn set17_old_shotforge_icon() -> Option<Vec<u8>> {
		read(SET17_SHOTFORGE_FILE)
	}

	pub fn set17_old_fsx_icon() -> Option<Vec<u8>> {
		read(SET17_FSX_FILE)
	}
}

#[cfg(test)]
mod artwork_runtime_tests {
	use super::*;

	/// The runtime loader finds the private artwork in the pack folder, and reports it missing
	/// (instead of failing) when SIMDECK_ARTWORK points at an empty folder and the pack folder is absent.
	#[test]
	fn artwork_loads_from_pack_folder_and_is_optional() {
		let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../simtuner/artwork");
		if !pack.join("sim-presets.json").is_file() {
			return; // public source tree without the private pack
		}
		let v1 = artwork::golf_home_v1().expect("2.14.3 Golf Home from the pack folder");
		let embedded: serde_json::Value = serde_json::from_str(GOLF_HOME_V1).unwrap();
		assert_eq!(v1, embedded);
		let eyes = artwork::it_eye_old_images();
		let embedded_eyes: Vec<String> = serde_json::from_str(IT_EYE_OLD_IMAGES).unwrap();
		assert_eq!(eyes, embedded_eyes);
		assert_eq!(artwork::set17_old_shotforge_icon().as_deref(), Some(SET17_OLD_SHOTFORGE_ICON));
		assert_eq!(artwork::set17_old_fsx_icon().as_deref(), Some(SET17_OLD_FSX_ICON));
		assert!(artwork::read(artwork::SIM_PRESETS).is_some_and(|b| b.len() > 1000));
	}
}

#[cfg(test)]
mod artwork_missing_tests {
	use super::*;

	/// Run alone with SIMDECK_HIDE_PACK_ARTWORK=1 and simtuner/artwork moved aside:
	/// cargo test artwork_missing -- --ignored
	#[test]
	#[ignore]
	fn artwork_missing_is_reported_not_fatal() {
		assert!(artwork::read(artwork::SIM_PRESETS).is_none());
		assert!(artwork::golf_home_v1().is_none());
		assert!(artwork::it_eye_old_images().is_empty());
		assert!(artwork::set17_old_shotforge_icon().is_none());
		assert!(artwork::set17_old_fsx_icon().is_none());
	}
}
