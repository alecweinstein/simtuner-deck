//! Photo slideshow screensaver.
//!
//! The user's photos are copied into <config dir>/screensaver-photos (so they survive if the
//! originals move) and listed in photos.json there. While a deck is idle in "Photo slideshow"
//! mode, one photo at a time fills the whole deck, as if the keys were windows onto one picture,
//! and each photo cross-fades into the next.
//!
//! Geometry: the photo is mapped onto the deck's physical face, gaps between keys included. The
//! part of the photo that falls behind the bezel between two keys is skipped (not squeezed), so a
//! horizon or a straight line carries on across keys at the right place. The photo is cropped to
//! cover the key area (centre crop, never stretched) after applying its EXIF orientation.
//!
//! "Fill deck" (default) crops to cover as described. "Fit whole photo" instead scales the whole
//! photo to fit inside the key block, centred, with black bars and no stretching; the bars run on
//! across the gaps the same way.
//!
//! Photos: JPG, PNG, WebP and HEIC / HEIF (iPhone). HEIC is decoded by the pure-Rust heifer crate
//! (HEIF rotation / mirror / crop transforms are applied by the decoder; JPEG / PNG / WebP use
//! their EXIF orientation).
//!
//! Three default photos (Sim Tuner's own Neon Links renders, built into the app) are offered once
//! to every install, see [DEFAULT_PHOTOS]. They can be removed and reordered like any photo and a
//! removed default never comes back.
//!
//! Only the 15 main keys (5 x 3) show the photo. The three smaller right-hand keys of the 3 x 6
//! grid stay dark: their exact physical position relative to the main block isn't measured.
//!
//! Photos are sliced into key tiles once (when added, when a deck connects, or the first time a
//! slideshow needs them) and kept in memory as JPEG tiles; frames only blend tiles.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use dashmap::DashMap;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, imageops::FilterType};
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------------ geometry

/// Physical layout of a deck's main key block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckGeometry {
	pub id: &'static str,
	/// Main keys across / down that show the photo.
	pub columns: u8,
	pub rows: u8,
	/// Positions per row in the device's key grid (6 on the AKP153: 5 main keys + 1 small key).
	pub grid_columns: u8,
	/// Visible width (= height) of one key's display, mm.
	pub key_mm: f32,
	/// Bezel between two neighbouring key displays, mm.
	pub gap_mm: f32,
	/// Pixels per key tile sent to the deck (the device plugin scales to the panel).
	pub tile_px: u32,
}

/// Ajazz AKP153 / AKP153E (shown as "Sim Deck"). Measured by Alec on a real AKP153, 2026-12-14:
/// 18 mm key pitch (centre to centre) across and down, 6.5 mm between the visible artwork of
/// neighbouring keys, so each key's 85 px screen is 11.5 mm square (about 7.39 px/mm; a gap is
/// about 48 px of photo). Stock icons have transparent rounded corners (~12 px radius); photo
/// slices deliberately fill the full 85 px square.
pub const AKP153: DeckGeometry = DeckGeometry { id: "akp153", columns: 5, rows: 3, grid_columns: 6, key_mm: 11.5, gap_mm: 6.5, tile_px: 85 };

/// Soomfon Stream Controller (same 3 x 6 key grid in the device plugin). Not measured: assumed to
/// match the AKP153 until a Soomfon is measured; kept separate so it can be changed on its own.
pub const SOOMFON: DeckGeometry = DeckGeometry { id: "soomfon", columns: 5, rows: 3, grid_columns: 6, key_mm: 11.5, gap_mm: 6.5, tile_px: 85 };

impl DeckGeometry {
	pub fn pitch_mm(&self) -> f32 {
		self.key_mm + self.gap_mm
	}

	pub fn px_per_mm(&self) -> f32 {
		self.tile_px as f32 / self.key_mm
	}

	/// The key block (keys + the gaps between them, no outer bezel), mm.
	pub fn canvas_mm(&self) -> (f32, f32) {
		(
			self.columns as f32 * self.key_mm + (self.columns as f32 - 1.0) * self.gap_mm,
			self.rows as f32 * self.key_mm + (self.rows as f32 - 1.0) * self.gap_mm,
		)
	}

	/// The key block in tile pixels.
	pub fn canvas_px(&self) -> (u32, u32) {
		let (w, h) = self.canvas_mm();
		((w * self.px_per_mm()).round() as u32, (h * self.px_per_mm()).round() as u32)
	}

	/// Top-left pixel of a key in the canvas. Neighbouring keys are a whole pitch apart, so the
	/// gap's pixels are skipped.
	pub fn key_origin_px(&self, column: u8, row: u8) -> (u32, u32) {
		let (cw, ch) = self.canvas_px();
		let step = self.pitch_mm() * self.px_per_mm();
		let x = ((column as f32 * step).round() as u32).min(cw - self.tile_px);
		let y = ((row as f32 * step).round() as u32).min(ch - self.tile_px);
		(x, y)
	}

	/// Device key position of a main key.
	pub fn position(&self, column: u8, row: u8) -> u8 {
		row * self.grid_columns + column
	}

	/// Device positions that show the photo, row by row.
	pub fn main_positions(&self) -> Vec<u8> {
		(0..self.rows).flat_map(|r| (0..self.columns).map(move |c| (c, r))).map(|(c, r)| self.position(c, r)).collect()
	}
}

/// Pick the layout for a connected deck from what the device plugin reports.
pub fn geometry_for(name: &str, rows: u8, columns: u8) -> DeckGeometry {
	if rows == 3 && columns == 6 {
		if name.to_lowercase().contains("soomfon") { SOOMFON } else { AKP153 }
	} else {
		DeckGeometry { id: "generic", columns: columns.max(1), rows: rows.max(1), grid_columns: columns.max(1), ..AKP153 }
	}
}

/// How a photo is placed on the key block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FitMode {
	/// Centre-crop to cover the whole block (default).
	Fill,
	/// The whole photo, letterboxed with black bars.
	Fit,
}

pub const FIT_FILL: &str = "fill";
pub const FIT_FIT: &str = "fit";

impl FitMode {
	pub fn parse(value: &str) -> Self {
		if value.trim().eq_ignore_ascii_case(FIT_FIT) { FitMode::Fit } else { FitMode::Fill }
	}
}

static FIT: AtomicU8 = AtomicU8::new(0);

pub fn current_fit() -> FitMode {
	if FIT.load(Ordering::Relaxed) == 1 { FitMode::Fit } else { FitMode::Fill }
}

/// Scale the whole photo to fit inside a w x h canvas (never stretched), centred on black.
pub fn fit_inside(img: &DynamicImage, canvas_w: u32, canvas_h: u32) -> RgbImage {
	let scale = (canvas_w as f64 / img.width() as f64).min(canvas_h as f64 / img.height() as f64);
	let w = ((img.width() as f64 * scale).round() as u32).clamp(1, canvas_w);
	let h = ((img.height() as f64 * scale).round() as u32).clamp(1, canvas_h);
	let scaled = img.resize_exact(w, h, FilterType::Lanczos3).to_rgb8();
	let mut canvas = RgbImage::new(canvas_w, canvas_h);
	image::imageops::replace(&mut canvas, &scaled, ((canvas_w - w) / 2) as i64, ((canvas_h - h) / 2) as i64);
	canvas
}

/// The largest centred rectangle of the source with the target's aspect ratio ("cover").
pub fn cover_crop(src_w: u32, src_h: u32, target_w: u32, target_h: u32) -> (u32, u32, u32, u32) {
	let src_aspect = src_w as f64 / src_h as f64;
	let target_aspect = target_w as f64 / target_h as f64;
	if src_aspect > target_aspect {
		let w = ((src_h as f64 * target_aspect).round() as u32).clamp(1, src_w);
		((src_w - w) / 2, 0, w, src_h)
	} else {
		let h = ((src_w as f64 / target_aspect).round() as u32).clamp(1, src_h);
		(0, (src_h - h) / 2, src_w, h)
	}
}

/// True when the bytes are a HEIF / HEIC file (checked by content, whatever the file name says).
pub fn is_heif(bytes: &[u8]) -> bool {
	bytes.len() > 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"mif2")
}

/// Decode a HEIC / HEIF photo. The decoder applies the file's own crop, rotation and mirror, and
/// converts the colours (iPhones use Display P3) to sRGB. Pictures with transparency are shown on black.
pub fn decode_heif(bytes: &[u8]) -> Result<DynamicImage, anyhow::Error> {
	let mut options = heifer::Options::default();
	options.fallback_to_coded_color = true;
	let decoded = heifer::decode_srgb_rgba8(bytes, &options).map_err(|e| anyhow::anyhow!("HEIC decode failed: {e}"))?;
	let (w, h) = (decoded.width, decoded.height);
	let rgba = image::RgbaImage::from_raw(w, h, decoded.data).ok_or_else(|| anyhow::anyhow!("HEIC decode returned the wrong amount of data"))?;
	let mut canvas = RgbImage::new(w, h);
	for (out, px) in canvas.pixels_mut().zip(rgba.pixels()) {
		let a = px.0[3] as u32;
		for i in 0..3 {
			out.0[i] = ((px.0[i] as u32 * a + 127) / 255) as u8;
		}
	}
	Ok(DynamicImage::ImageRgb8(canvas))
}

/// Decode a photo and turn it upright according to its EXIF orientation (HEIC: its own transforms).
pub fn load_oriented(bytes: &[u8]) -> Result<DynamicImage, anyhow::Error> {
	if is_heif(bytes) {
		return decode_heif(bytes);
	}
	let reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
	let mut decoder = reader.into_decoder()?;
	let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
	let mut img = DynamicImage::from_decoder(decoder)?;
	img.apply_orientation(orientation);
	Ok(img)
}

/// Cut a photo into one tile per main key (device position, tile).
pub fn slice_photo(img: &DynamicImage, geometry: &DeckGeometry, fit: FitMode) -> Vec<(u8, RgbImage)> {
	let (cw, ch) = geometry.canvas_px();
	let canvas = match fit {
		FitMode::Fill => {
			let (x, y, w, h) = cover_crop(img.width(), img.height(), cw, ch);
			img.crop_imm(x, y, w, h).resize_exact(cw, ch, FilterType::Lanczos3).to_rgb8()
		}
		FitMode::Fit => fit_inside(img, cw, ch),
	};
	let mut tiles = vec![];
	for row in 0..geometry.rows {
		for column in 0..geometry.columns {
			let (ox, oy) = geometry.key_origin_px(column, row);
			let tile = image::imageops::crop_imm(&canvas, ox, oy, geometry.tile_px, geometry.tile_px).to_image();
			tiles.push((geometry.position(column, row), tile));
		}
	}
	tiles
}

pub fn blend(from: &RgbImage, to: &RgbImage, weight: f32) -> RgbImage {
	let weight = weight.clamp(0.0, 1.0);
	let mut out = to.clone();
	for (o, (a, b)) in out.pixels_mut().zip(from.pixels().zip(to.pixels())) {
		for i in 0..3 {
			o.0[i] = (a.0[i] as f32 + (b.0[i] as f32 - a.0[i] as f32) * weight).round() as u8;
		}
	}
	out
}

pub fn encode_jpeg(img: &RgbImage) -> Vec<u8> {
	let mut buf = Vec::new();
	let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 88).encode_image(img);
	buf
}

fn data_uri(jpeg: &[u8]) -> String {
	use base64::Engine;
	format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg))
}

// ------------------------------------------------------------------ timing

/// "Show each photo for" choices, seconds.
pub const HOLD_CHOICES: [u16; 4] = [10, 30, 60, 300];
pub const DEFAULT_HOLD_SECONDS: u16 = 30;
/// Cross-fade: this many frames, FADE_FRAME_INTERVAL apart (4 x 450 ms = 1.8 s). Every frame
/// redraws the 15 main keys (60 key images per fade, about 33 per second while fading, none while
/// a photo is held).
pub const FADE_FRAMES: usize = 4;
pub const FADE_FRAME_INTERVAL: Duration = Duration::from_millis(450);
/// Backlight ceiling for photos (percent); the user's brightness is used when lower.
pub const PHOTO_MAX_BRIGHTNESS: u8 = 40;
/// Most photos kept.
pub const MAX_PHOTOS: usize = 100;

pub fn fade_weights() -> Vec<f32> {
	(1..=FADE_FRAMES).map(|i| i as f32 / FADE_FRAMES as f32).collect()
}

pub fn snap_hold_seconds(seconds: u16) -> u16 {
	*HOLD_CHOICES.iter().min_by_key(|c| (**c as i32 - seconds as i32).abs()).unwrap()
}

pub fn photo_brightness(user: u8) -> u8 {
	user.min(PHOTO_MAX_BRIGHTNESS)
}

static HOLD_SECONDS: AtomicU16 = AtomicU16::new(DEFAULT_HOLD_SECONDS);
static SHUFFLE: AtomicBool = AtomicBool::new(false);

pub fn apply_settings(settings: &crate::store::Settings) {
	HOLD_SECONDS.store(settings.idle_photo_seconds.max(1), Ordering::Relaxed);
	SHUFFLE.store(settings.idle_photo_shuffle, Ordering::Relaxed);
	let fit = FitMode::parse(&settings.idle_photo_fit);
	let changed = FIT.swap(if fit == FitMode::Fit { 1 } else { 0 }, Ordering::Relaxed) != (if fit == FitMode::Fit { 1 } else { 0 });
	if changed && tokio::runtime::Handle::try_current().is_ok() {
		// Fill <-> Fit: slice the photos the new way in the background.
		for geometry in connected_geometries() {
			preslice(geometry);
		}
	}
}

// ------------------------------------------------------------------ storage

pub const PHOTO_DIR: &str = "screensaver-photos";
const INDEX_FILE: &str = "photos.json";
pub const PHOTO_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "heic", "heif"];

/// One photo at a time changes the index file: adding, removing, reordering and seeding defaults.
static INDEX_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhotoEntry {
	pub id: String,
	pub file: String,
	pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PhotoInfo {
	pub id: String,
	pub name: String,
	pub thumbnail: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AddReport {
	pub added: usize,
	pub errors: Vec<String>,
}

fn photos_dir() -> PathBuf {
	crate::shared::config_dir().join(PHOTO_DIR)
}

pub fn read_index(dir: &Path) -> Vec<PhotoEntry> {
	let Ok(bytes) = std::fs::read(dir.join(INDEX_FILE)) else { return vec![] };
	let entries: Vec<PhotoEntry> = serde_json::from_slice(&bytes).unwrap_or_default();
	entries.into_iter().filter(|e| dir.join(&e.file).is_file()).collect()
}

fn write_index(dir: &Path, entries: &[PhotoEntry]) -> Result<(), anyhow::Error> {
	std::fs::create_dir_all(dir)?;
	let temp = dir.join("photos.json.temp");
	std::fs::write(&temp, serde_json::to_vec_pretty(entries)?)?;
	std::fs::rename(temp, dir.join(INDEX_FILE))?;
	Ok(())
}

fn thumb_file(id: &str) -> String {
	format!("{id}.thumb.jpg")
}

/// Thumbnail edge in the settings gallery (px, shown at about half that on screen for sharp HiDPI).
const THUMB_PX: u32 = 240;

fn write_thumb(dir: &Path, id: &str, img: &DynamicImage) {
	let (x, y, w, h) = cover_crop(img.width(), img.height(), 1, 1);
	let thumb = img.crop_imm(x, y, w, h).resize_exact(THUMB_PX, THUMB_PX, FilterType::Triangle).to_rgb8();
	let _ = std::fs::write(dir.join(thumb_file(id)), encode_jpeg(&thumb));
}

/// Copy one photo into dir and list it. Returns the entry (an identical photo is not added twice).
pub fn add_photo_to(dir: &Path, source: &Path) -> Result<PhotoEntry, String> {
	let name = source.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "photo".to_owned());
	let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
	if !PHOTO_EXTENSIONS.contains(&ext.as_str()) {
		return Err(format!("{name}: only JPG, PNG, WebP and HEIC photos can be added."));
	}
	let bytes = std::fs::read(source).map_err(|e| format!("{name}: couldn't read the file ({e})."))?;
	let img = load_oriented(&bytes).map_err(|_| {
		if is_heif(&bytes) || ext == "heic" || ext == "heif" {
			format!("{name}: this HEIC photo couldn't be opened. Export it as a JPG from your phone or photos app and add that instead.")
		} else {
			format!("{name}: this file couldn't be opened as a photo.")
		}
	})?;

	use sha2::Digest;
	let digest = sha2::Sha256::digest(&bytes);
	let id: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
	// A copy is kept as the file type it really is.
	let ext = if is_heif(&bytes) && ext != "heic" && ext != "heif" { "heic".to_owned() } else { ext };

	let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	let mut entries = read_index(dir);
	if let Some(existing) = entries.iter().find(|e| e.id == id) {
		return Ok(existing.clone());
	}
	if entries.len() >= MAX_PHOTOS {
		return Err(format!("{name}: the slideshow already has {MAX_PHOTOS} photos."));
	}
	std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
	let file = format!("{id}.{ext}");
	std::fs::write(dir.join(&file), &bytes).map_err(|e| format!("{name}: couldn't copy the photo ({e})."))?;
	write_thumb(dir, &id, &img);
	let entry = PhotoEntry { id, file, name };
	entries.push(entry.clone());
	write_index(dir, &entries).map_err(|e| e.to_string())?;
	Ok(entry)
}

/// Take a photo out of the slideshow and remove the app's own copy of it.
pub fn remove_photo_from(dir: &Path, id: &str) -> Result<bool, anyhow::Error> {
	let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	let mut entries = read_index(dir);
	let Some(index) = entries.iter().position(|e| e.id == id) else { return Ok(false) };
	let entry = entries.remove(index);
	write_index(dir, &entries)?;
	let _ = std::fs::remove_file(dir.join(&entry.file));
	let _ = std::fs::remove_file(dir.join(thumb_file(&entry.id)));
	TILES.retain(|(photo, _, _), _| photo != id);
	Ok(true)
}

/// Put the photos in the given order (ids). Photos missing from the list keep their relative
/// order after the listed ones; unknown ids are ignored. Returns the new order.
pub fn reorder_in(dir: &Path, ids: &[String]) -> Result<Vec<String>, anyhow::Error> {
	let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	let entries = read_index(dir);
	let mut ordered: Vec<PhotoEntry> = vec![];
	for id in ids {
		if let Some(entry) = entries.iter().find(|e| &e.id == id) {
			if !ordered.iter().any(|o| o.id == entry.id) {
				ordered.push(entry.clone());
			}
		}
	}
	for entry in &entries {
		if !ordered.iter().any(|o| o.id == entry.id) {
			ordered.push(entry.clone());
		}
	}
	if ordered != entries {
		write_index(dir, &ordered)?;
	}
	Ok(ordered.into_iter().map(|e| e.id).collect())
}

// ------------------------------------------------------------------ default photos

/// A photo built into the app.
pub struct DefaultPhoto {
	pub id: &'static str,
	pub name: &'static str,
	pub bytes: &'static [u8],
}

/// The photos every install gets once. All three are free photos of real golf courses from
/// Wikimedia Commons (CC0 or public domain); credits are in assets/default-photos/CREDITS.md.
pub const DEFAULT_PHOTOS: [DefaultPhoto; 3] = [
	DefaultPhoto { id: "default-coastal-links", name: "Coastal links", bytes: include_bytes!("../assets/default-photos/coastal-links-la-moye.jpg") },
	DefaultPhoto { id: "default-parkland-fairway", name: "Parkland fairway", bytes: include_bytes!("../assets/default-photos/parkland-fairway-letterkenny.jpg") },
	DefaultPhoto { id: "default-green-flag", name: "Green with flag", bytes: include_bytes!("../assets/default-photos/green-with-flag-village-creek.jpg") },
];

const DEFAULTS_FILE: &str = "defaults.json";

#[derive(Default, Serialize, Deserialize)]
struct DefaultsState {
	/// Ids of the default photos that have been offered. A default listed here is never added
	/// again, so one the user removed stays removed through restarts and updates.
	offered: Vec<String>,
}

/// Offer the default photos that haven't been offered on this install yet. Runs on every start
/// (fresh install, or an install upgrading to a version with the defaults); adds each default once.
/// Returns how many were added.
pub fn seed_defaults_in(dir: &Path, defaults: &[DefaultPhoto]) -> Result<usize, anyhow::Error> {
	let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	let mut state: DefaultsState = std::fs::read(dir.join(DEFAULTS_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
	let pending: Vec<&DefaultPhoto> = defaults.iter().filter(|d| !state.offered.iter().any(|o| o == d.id)).collect();
	if pending.is_empty() {
		return Ok(0);
	}
	std::fs::create_dir_all(dir)?;
	let mut entries = read_index(dir);
	let mut added = 0;
	for default in pending {
		let img = load_oriented(default.bytes)?;
		let file = format!("{}.jpg", default.id);
		std::fs::write(dir.join(&file), default.bytes)?;
		write_thumb(dir, default.id, &img);
		if !entries.iter().any(|e| e.id == default.id) {
			entries.push(PhotoEntry { id: default.id.to_owned(), file, name: default.name.to_owned() });
			added += 1;
		}
		state.offered.push(default.id.to_owned());
	}
	write_index(dir, &entries)?;
	let temp = dir.join("defaults.json.temp");
	std::fs::write(&temp, serde_json::to_vec_pretty(&state)?)?;
	std::fs::rename(temp, dir.join(DEFAULTS_FILE))?;
	Ok(added)
}

/// Called at start-up.
pub fn seed_defaults() {
	match seed_defaults_in(&photos_dir(), &DEFAULT_PHOTOS) {
		Ok(0) => {}
		Ok(added) => log::info!("Photo slideshow: {added} default photo(s) added"),
		Err(error) => log::warn!("Photo slideshow: couldn't add the default photos: {error}"),
	}
}

// ------------------------------------------------------------------ tiles

type Tiles = Arc<Vec<(u8, Vec<u8>)>>;
static TILES: LazyLock<DashMap<(String, &'static str, FitMode), Tiles>> = LazyLock::new(DashMap::new);

/// JPEG tiles of a photo for a layout, sliced once and then cached.
pub fn tiles_for(dir: &Path, entry: &PhotoEntry, geometry: &DeckGeometry, fit: FitMode) -> Result<Tiles, anyhow::Error> {
	let key = (entry.id.clone(), geometry.id, fit);
	if let Some(tiles) = TILES.get(&key) {
		return Ok(tiles.clone());
	}
	let img = load_oriented(&std::fs::read(dir.join(&entry.file))?)?;
	let tiles: Tiles = Arc::new(slice_photo(&img, geometry, fit).into_iter().map(|(p, t)| (p, encode_jpeg(&t))).collect());
	TILES.insert(key, tiles.clone());
	Ok(tiles)
}

/// Slice every photo for a layout in the background.
pub fn preslice(geometry: DeckGeometry) {
	let fit = current_fit();
	tokio::task::spawn_blocking(move || {
		let dir = photos_dir();
		for entry in read_index(&dir) {
			if let Err(error) = tiles_for(&dir, &entry, &geometry, fit) {
				log::warn!("Photo slideshow: couldn't slice {}: {error}", entry.name);
			}
		}
	});
}

/// A deck connected: get its photo tiles ready.
pub fn preslice_for_device(info: &crate::shared::DeviceInfo) {
	preslice(geometry_for(&info.name, info.rows, info.columns));
}

fn connected_geometries() -> Vec<DeckGeometry> {
	let mut out: Vec<DeckGeometry> = vec![];
	for device in crate::shared::DEVICES.iter() {
		let g = geometry_for(&device.name, device.rows, device.columns);
		if !out.iter().any(|o| o.id == g.id && o.columns == g.columns && o.rows == g.rows) {
			out.push(g);
		}
	}
	out
}

// ------------------------------------------------------------------ commands

fn list_in(dir: &Path) -> Vec<PhotoInfo> {
	read_index(dir)
		.into_iter()
		.map(|e| PhotoInfo {
			thumbnail: std::fs::read(dir.join(thumb_file(&e.id))).map(|b| data_uri(&b)).unwrap_or_default(),
			id: e.id,
			name: e.name,
		})
		.collect()
}

#[tauri::command]
pub async fn idle_photos_list() -> Vec<PhotoInfo> {
	tokio::task::spawn_blocking(|| {
		seed_defaults();
		list_in(&photos_dir())
	})
	.await
	.unwrap_or_default()
}

/// Save a new order (ids, first to last) and return the order that was stored.
#[tauri::command]
pub async fn idle_photos_reorder(ids: Vec<String>) -> Result<Vec<String>, String> {
	tokio::task::spawn_blocking(move || reorder_in(&photos_dir(), &ids)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn idle_photos_add(paths: Vec<String>) -> AddReport {
	let report = tokio::task::spawn_blocking(move || {
		let dir = photos_dir();
		let mut report = AddReport::default();
		for path in paths {
			match add_photo_to(&dir, Path::new(&path)) {
				Ok(_) => report.added += 1,
				Err(error) => report.errors.push(error),
			}
		}
		report
	})
	.await
	.unwrap_or_default();
	log::info!("Photo slideshow: {} photo(s) added, {} not added", report.added, report.errors.len());
	for geometry in connected_geometries() {
		preslice(geometry);
	}
	report
}

#[tauri::command]
pub async fn idle_photos_remove(id: String) -> Result<bool, String> {
	tokio::task::spawn_blocking(move || remove_photo_from(&photos_dir(), &id)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ slideshow

fn shuffle<T>(items: &mut [T], mut seed: u64) {
	seed |= 1;
	for i in (1..items.len()).rev() {
		seed ^= seed << 13;
		seed ^= seed >> 7;
		seed ^= seed << 17;
		items.swap(i, (seed % (i as u64 + 1)) as usize);
	}
}

/// Runs while the deck shows the photo slideshow; stops as soon as the deck wakes or is unplugged.
pub async fn run_slideshow(device: String, generation: u64) {
	use crate::device_sleep::{IdleState, still_idle};
	let Some(info) = crate::shared::DEVICES.get(&device).map(|entry| entry.value().clone()) else { return };
	let geometry = geometry_for(&info.name, info.rows, info.columns);
	let dir = photos_dir();
	let mut entries = read_index(&dir);
	if entries.is_empty() {
		log::info!("Photo slideshow on {device}: no photos added, showing the Sim Deck screensaver instead");
		crate::device_sleep::run_screensaver(device, generation, IdleState::Photos).await;
		return;
	}
	if SHUFFLE.load(Ordering::Relaxed) {
		let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
		shuffle(&mut entries, seed);
	}
	let blank = RgbImage::new(geometry.tile_px, geometry.tile_px);
	let mut current: Vec<RgbImage> = vec![blank; geometry.main_positions().len()];
	let mut index = 0usize;
	let mut failures = 0usize;
	loop {
		let entry = entries[index % entries.len()].clone();
		index += 1;
		let (d, e, g, fit) = (dir.clone(), entry.clone(), geometry, current_fit());
		let tiles = match tokio::task::spawn_blocking(move || tiles_for(&d, &e, &g, fit)).await {
			Ok(Ok(tiles)) => tiles,
			_ => {
				failures += 1;
				log::warn!("Photo slideshow: couldn't show {}", entry.name);
				if failures >= entries.len() {
					crate::device_sleep::run_screensaver(device, generation, IdleState::Photos).await;
					return;
				}
				continue;
			}
		};
		failures = 0;
		let next: Vec<RgbImage> = tiles
			.iter()
			.map(|(_, jpeg)| image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).map(|i| i.to_rgb8()).unwrap_or_else(|_| RgbImage::new(geometry.tile_px, geometry.tile_px)))
			.collect();

		for weight in fade_weights() {
			let lock = crate::device_sleep::screen_lock(&device);
			let _guard = lock.lock().await;
			if !still_idle(&device, IdleState::Photos, generation) {
				return;
			}
			for (i, (position, jpeg)) in tiles.iter().enumerate() {
				let frame = if weight >= 1.0 { jpeg.clone() } else { encode_jpeg(&blend(&current[i], &next[i], weight)) };
				let context = crate::shared::Context { device: device.clone(), profile: String::new(), controller: "Keypad".to_owned(), position: *position };
				let _ = crate::events::outbound::devices::update_image_unchecked(context, Some(data_uri(&frame))).await;
			}
			drop(_guard);
			tokio::time::sleep(FADE_FRAME_INTERVAL).await;
		}
		current = next;

		let hold = HOLD_SECONDS.load(Ordering::Relaxed) as u64;
		for _ in 0..hold {
			tokio::time::sleep(Duration::from_secs(1)).await;
			if !still_idle(&device, IdleState::Photos, generation) {
				return;
			}
		}
		if entries.len() == 1 {
			// One photo: keep it up without re-fading it into itself.
			loop {
				tokio::time::sleep(Duration::from_secs(1)).await;
				if !still_idle(&device, IdleState::Photos, generation) {
					return;
				}
			}
		}
	}
}

#[cfg(test)]
#[path = "idle_photos_tests.rs"]
mod tests;
