use super::*;
use image::{Rgb, RgbImage};

fn temp_dir(tag: &str) -> std::path::PathBuf {
	let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
	let dir = std::env::temp_dir().join(format!("simdeck-photo-test-{tag}-{nanos}"));
	std::fs::create_dir_all(&dir).unwrap();
	dir
}

fn png_bytes(img: &RgbImage) -> Vec<u8> {
	let mut buf = Vec::new();
	DynamicImage::ImageRgb8(img.clone()).write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
	buf
}

#[test]
fn akp153_geometry_numbers() {
	let g = AKP153;
	// Measured: 18 mm pitch, 6.5 mm gap, 11.5 mm / 85 px screen.
	assert_eq!(g.pitch_mm(), 18.0);
	assert_eq!(g.tile_px, 85);
	assert!((g.px_per_mm() - 7.391).abs() < 0.001);
	assert_eq!(g.canvas_mm(), (83.5, 47.5));
	assert_eq!(g.canvas_px(), (617, 351));
	assert_eq!(g.key_origin_px(0, 0), (0, 0));
	assert_eq!(g.key_origin_px(1, 0), (133, 0));
	assert_eq!(g.key_origin_px(0, 1), (0, 133));
	assert_eq!(g.key_origin_px(2, 0), (266, 0));
	assert_eq!(g.key_origin_px(4, 2), (532, 266));
	// The last key ends exactly at the canvas edge.
	assert_eq!(g.key_origin_px(4, 2).0 + g.tile_px, 617);
	assert_eq!(g.key_origin_px(4, 2).1 + g.tile_px, 351);
	// 48 px of photo (6.5 mm) are skipped behind each bezel.
	assert_eq!(g.key_origin_px(1, 0).0 - g.tile_px, 48);
	assert_eq!(SOOMFON.pitch_mm(), 18.0);
}

#[test]
fn main_keys_are_the_15_left_keys_and_the_small_keys_stay_dark() {
	let positions = AKP153.main_positions();
	assert_eq!(positions, vec![0, 1, 2, 3, 4, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16]);
	for small in [5u8, 11, 17] {
		assert!(!positions.contains(&small));
	}
}

#[test]
fn layouts_by_device() {
	assert_eq!(geometry_for("Sim Deck", 3, 6).id, "akp153");
	assert_eq!(geometry_for("Soomfon Stream Controller", 3, 6).id, "soomfon");
	let other = geometry_for("Something", 2, 4);
	assert_eq!((other.id, other.columns, other.rows, other.grid_columns), ("generic", 4, 2, 4));
	assert_eq!(other.main_positions().len(), 8);
}

#[test]
fn cover_crop_is_centred_and_never_stretches() {
	// Landscape 4:3 onto the 617 x 351 key block: full width, centred band.
	let (x, y, w, h) = cover_crop(4000, 3000, 617, 351);
	assert_eq!((x, w), (0, 4000));
	assert_eq!(h, 2276);
	assert_eq!(y, (3000 - 2276) / 2);
	assert!(((w as f64 / h as f64) - 617.0 / 351.0).abs() < 0.002);
	// Very wide panorama: full height, centred.
	let (x, y, w, h) = cover_crop(6000, 1000, 617, 351);
	assert_eq!((y, h), (0, 1000));
	assert_eq!(w, 1758);
	assert_eq!(x, (6000 - 1758) / 2);
	// Portrait: full width.
	let (x, _y, w, h) = cover_crop(1000, 3000, 617, 351);
	assert_eq!((x, w), (0, 1000));
	assert!(((w as f64 / h as f64) - 617.0 / 351.0).abs() < 0.01);
}

#[test]
fn a_horizon_lines_up_across_every_key_in_a_row() {
	// Sky above y = 180, grass below, exactly the key block's size (no crop / scale).
	let (cw, ch) = AKP153.canvas_px();
	let img = RgbImage::from_fn(cw, ch, |_, y| if y < 180 { Rgb([40, 90, 220]) } else { Rgb([30, 160, 40]) });
	let tiles = slice_photo(&DynamicImage::ImageRgb8(img), &AKP153, FitMode::Fill);
	assert_eq!(tiles.len(), 15);
	// Photo tiles fill the whole 85 px square (no rounded-corner mask).
	assert!(tiles.iter().all(|(_, t)| t.dimensions() == (85, 85)));
	assert!(tiles[0].1.get_pixel(0, 0).0[2] > 150 && tiles[0].1.get_pixel(84, 0).0[2] > 150);
	// Middle row starts at y = 133, so the horizon sits 47 px down in all five tiles.
	for (_, tile) in &tiles[5..10] {
		assert!(tile.get_pixel(48, 40).0[2] > 150, "sky above the horizon");
		assert!(tile.get_pixel(48, 54).0[1] > 120 && tile.get_pixel(48, 54).0[2] < 100, "grass below");
	}
	// Top row is all sky, bottom row all grass.
	for (_, tile) in &tiles[0..5] {
		assert!(tile.get_pixel(48, 80).0[2] > 150);
	}
	for (_, tile) in &tiles[10..15] {
		assert!(tile.get_pixel(48, 5).0[1] > 120);
	}
}

#[test]
fn pixels_behind_the_bezel_are_skipped_not_squeezed() {
	// Horizontal gradient: red channel = x * 255 / (width - 1).
	let (cw, ch) = AKP153.canvas_px();
	let img = RgbImage::from_fn(cw, ch, |x, _| Rgb([(x as f32 * 255.0 / (cw - 1) as f32).round() as u8, 0, 0]));
	let tiles = slice_photo(&DynamicImage::ImageRgb8(img), &AKP153, FitMode::Fill);
	for column in 0..5u8 {
		let (_, tile) = &tiles[column as usize];
		let (ox, _) = AKP153.key_origin_px(column, 0);
		for local_x in [2u32, 42, 82] {
			let expected = (ox + local_x) as f32 * 255.0 / (cw - 1) as f32;
			let got = tile.get_pixel(local_x, 48).0[0] as f32;
			assert!((got - expected).abs() <= 2.0, "column {column} x {local_x}: {got} vs {expected}");
		}
	}
	// A stripe that lies entirely in the first gap (x 85..133) shows on no key.
	let img = RgbImage::from_fn(cw, ch, |x, _| if (90..128).contains(&x) { Rgb([255, 0, 0]) } else { Rgb([0, 0, 0]) });
	let tiles = slice_photo(&DynamicImage::ImageRgb8(img), &AKP153, FitMode::Fill);
	for (_, tile) in &tiles {
		assert!(tile.pixels().all(|p| p.0[0] < 40), "gap content must not appear on a key");
	}
}

#[test]
fn bigger_photos_are_cropped_then_scaled_evenly() {
	// 2:1 photo with a vertical line in the exact middle: after a centre crop it stays in the middle key.
	let img = RgbImage::from_fn(2000, 1000, |x, _| if (995..1005).contains(&x) { Rgb([255, 255, 255]) } else { Rgb([0, 0, 0]) });
	let tiles = slice_photo(&DynamicImage::ImageRgb8(img), &AKP153, FitMode::Fill);
	let (_, middle) = &tiles[2];
	// Line at canvas x ~307-310, centre key starts at 266: local x ~41-44.
	assert!(middle.get_pixel(42, 40).0[0] > 150, "line through the centre key");
	let (_, left) = &tiles[1];
	assert!(left.pixels().all(|p| p.0[0] < 60));
}

/// A JPEG with an EXIF Orientation tag spliced in after SOI.
fn jpeg_with_orientation(img: &RgbImage, orientation: u16) -> Vec<u8> {
	let jpeg = encode_jpeg(img);
	let mut tiff = vec![b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00];
	tiff.extend_from_slice(&orientation.to_le_bytes());
	tiff.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
	let mut payload = b"Exif\0\0".to_vec();
	payload.extend_from_slice(&tiff);
	let len = (payload.len() + 2) as u16;
	let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
	out.extend_from_slice(&len.to_be_bytes());
	out.extend_from_slice(&payload);
	out.extend_from_slice(&jpeg[2..]);
	out
}

#[test]
fn exif_orientation_is_respected() {
	// 40 x 20, left half red, right half blue.
	let img = RgbImage::from_fn(40, 20, |x, _| if x < 20 { Rgb([230, 20, 20]) } else { Rgb([20, 20, 230]) });
	let plain = load_oriented(&encode_jpeg(&img)).unwrap().to_rgb8();
	assert_eq!(plain.dimensions(), (40, 20));
	// Orientation 6 = shown rotated 90° clockwise: the left (red) half ends up on top.
	let turned = load_oriented(&jpeg_with_orientation(&img, 6)).unwrap().to_rgb8();
	assert_eq!(turned.dimensions(), (20, 40));
	assert!(turned.get_pixel(10, 5).0[0] > 150 && turned.get_pixel(10, 5).0[2] < 100, "top is red");
	assert!(turned.get_pixel(10, 35).0[2] > 150, "bottom is blue");
	// Orientation 3 = upside down: red moves to the right.
	let flipped = load_oriented(&jpeg_with_orientation(&img, 3)).unwrap().to_rgb8();
	assert_eq!(flipped.dimensions(), (40, 20));
	assert!(flipped.get_pixel(35, 10).0[0] > 150);
}

#[test]
fn fade_timing_and_usb_load() {
	let weights = fade_weights();
	assert_eq!(weights, vec![0.25, 0.5, 0.75, 1.0]);
	let fade = FADE_FRAME_INTERVAL * FADE_FRAMES as u32;
	assert!(fade >= Duration::from_millis(1500) && fade <= Duration::from_millis(2000), "{fade:?}");
	// A photo fade legitimately redraws every main key each frame (unlike the drift screensaver's <= 4).
	let keys_per_frame = AKP153.main_positions().len();
	assert_eq!(keys_per_frame, 15);
	assert_eq!(keys_per_frame * FADE_FRAMES, 60, "key images per cross-fade");
	let per_second = keys_per_frame as f32 / FADE_FRAME_INTERVAL.as_secs_f32();
	assert!(per_second <= 40.0, "{per_second} key images per second while fading");
	// Between fades nothing is sent: the shortest hold is 10 s, so on average well under 10 images/s.
	let average = (keys_per_frame * FADE_FRAMES) as f32 / (HOLD_CHOICES[0] as f32 + fade.as_secs_f32());
	assert!(average < 6.0, "{average}");
}

#[test]
fn blend_endpoints_and_midpoint() {
	let a = RgbImage::from_pixel(4, 4, Rgb([0, 100, 200]));
	let b = RgbImage::from_pixel(4, 4, Rgb([200, 100, 0]));
	assert_eq!(blend(&a, &b, 0.0).get_pixel(0, 0).0, [0, 100, 200]);
	assert_eq!(blend(&a, &b, 1.0).get_pixel(0, 0).0, [200, 100, 0]);
	assert_eq!(blend(&a, &b, 0.5).get_pixel(3, 3).0, [100, 100, 100]);
}

#[test]
fn hold_choices_brightness_and_defaults() {
	assert_eq!(DEFAULT_HOLD_SECONDS, 30);
	assert_eq!(snap_hold_seconds(10), 10);
	assert_eq!(snap_hold_seconds(25), 30);
	assert_eq!(snap_hold_seconds(100), 60);
	assert_eq!(snap_hold_seconds(1000), 300);
	assert_eq!(photo_brightness(100), PHOTO_MAX_BRIGHTNESS);
	assert_eq!(photo_brightness(20), 20);
	assert!(PHOTO_MAX_BRIGHTNESS < 100);
}

#[test]
fn shuffle_is_a_permutation() {
	let mut items: Vec<u32> = (0..20).collect();
	shuffle(&mut items, 42);
	let mut sorted = items.clone();
	sorted.sort();
	assert_eq!(sorted, (0..20).collect::<Vec<_>>());
	assert_ne!(items, (0..20).collect::<Vec<_>>());
}

#[test]
fn photos_are_copied_listed_deduplicated_and_survive_the_original_moving() {
	let dir = temp_dir("store");
	let source_dir = temp_dir("source");
	let photo = RgbImage::from_fn(800, 600, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
	let original = source_dir.join("Pebble Beach.png");
	std::fs::write(&original, png_bytes(&photo)).unwrap();

	let entry = add_photo_to(&dir, &original).unwrap();
	assert_eq!(entry.name, "Pebble Beach.png");
	assert!(entry.file.ends_with(".png"));
	assert!(dir.join(&entry.file).is_file());
	assert!(dir.join(format!("{}.thumb.jpg", entry.id)).is_file());
	// Same photo again: not added twice.
	assert_eq!(add_photo_to(&dir, &original).unwrap(), entry);
	assert_eq!(read_index(&dir).len(), 1);

	// The original moves away: the slideshow still has its own copy.
	let moved = source_dir.join("moved.png");
	std::fs::rename(&original, &moved).unwrap();
	let tiles = tiles_for(&dir, &entry, &AKP153, FitMode::Fill).unwrap();
	assert_eq!(tiles.len(), 15);
	assert!(tiles.iter().all(|(_, jpeg)| jpeg.starts_with(&[0xFF, 0xD8])));
	assert_eq!(list_in(&dir)[0].thumbnail.starts_with("data:image/jpeg;base64,"), true);

	// Removing it takes it out of the list and drops the cached tiles.
	assert!(remove_photo_from(&dir, &entry.id).unwrap());
	assert!(read_index(&dir).is_empty());
	assert!(!TILES.contains_key(&(entry.id.clone(), "akp153", FitMode::Fill)));
	assert!(!remove_photo_from(&dir, &entry.id).unwrap());

	let _ = std::fs::remove_dir_all(&dir);
	let _ = std::fs::remove_dir_all(&source_dir);
}

#[test]
fn unsupported_files_are_explained() {
	let dir = temp_dir("reject");
	let gif = dir.join("clip.gif");
	std::fs::write(&gif, b"GIF89a").unwrap();
	assert!(add_photo_to(&dir, &gif).unwrap_err().contains("JPG, PNG, WebP and HEIC"));
	let text = dir.join("notes.txt");
	std::fs::write(&text, b"hello").unwrap();
	assert!(add_photo_to(&dir, &text).unwrap_err().contains("JPG, PNG, WebP and HEIC"));
	let broken = dir.join("broken.jpg");
	std::fs::write(&broken, b"nope").unwrap();
	assert!(add_photo_to(&dir, &broken).unwrap_err().contains("couldn't be opened as a photo"));
	// A HEIC that can't be decoded gets its own message.
	let bad_heic = dir.join("IMG_0001.HEIC");
	std::fs::write(&bad_heic, b"not really heic").unwrap();
	let message = add_photo_to(&dir, &bad_heic).unwrap_err();
	assert!(message.contains("HEIC photo couldn't be opened") && message.contains("JPG"), "{message}");
	assert!(read_index(&dir).is_empty());
	let _ = std::fs::remove_dir_all(&dir);
}

/// A small HEIC: left half red, right half blue, with a green stripe near the top.
fn heic_fixture(w: u32, h: u32) -> Vec<u8> {
	let mut rgba = Vec::with_capacity((w * h * 4) as usize);
	for y in 0..h {
		for x in 0..w {
			let px = if y < h / 8 { [20, 200, 40, 255] } else if x < w / 2 { [230, 30, 30, 255] } else { [30, 30, 230, 255] };
			rgba.extend_from_slice(&px);
		}
	}
	heifer::encode_rgba8(w, h, &rgba, &heifer::EncodeOptions::new().with_quality(90)).expect("encode the HEIC fixture")
}

#[test]
fn heic_photos_decode() {
	let bytes = heic_fixture(192, 128);
	assert!(is_heif(&bytes));
	assert!(!is_heif(&png_bytes(&RgbImage::new(4, 4))));
	let img = load_oriented(&bytes).unwrap().to_rgb8();
	assert_eq!(img.dimensions(), (192, 128));
	let red = img.get_pixel(30, 70).0;
	let blue = img.get_pixel(160, 70).0;
	let green = img.get_pixel(90, 4).0;
	assert!(red[0] > 170 && red[1] < 90 && red[2] < 90, "{red:?}");
	assert!(blue[2] > 170 && blue[0] < 90 && blue[1] < 90, "{blue:?}");
	assert!(green[1] > 150 && green[0] < 90, "{green:?}");
}

#[test]
fn heic_photos_are_added_sliced_and_found_by_content() {
	let dir = temp_dir("heic");
	let source_dir = temp_dir("heic-src");
	let bytes = heic_fixture(256, 144);
	// A normal .HEIC name, and an iPhone file that was renamed .jpg.
	let a = source_dir.join("IMG_0042.HEIC");
	let b = source_dir.join("renamed.jpg");
	std::fs::write(&a, &bytes).unwrap();
	std::fs::write(&b, heic_fixture(128, 72)).unwrap();
	let ea = add_photo_to(&dir, &a).unwrap();
	let eb = add_photo_to(&dir, &b).unwrap();
	assert_eq!(ea.name, "IMG_0042.HEIC");
	assert!(ea.file.ends_with(".heic") && eb.file.ends_with(".heic"), "{} {}", ea.file, eb.file);
	assert!(dir.join(&ea.file).is_file() && dir.join(format!("{}.thumb.jpg", ea.id)).is_file());
	assert_eq!(read_index(&dir).len(), 2);
	for fit in [FitMode::Fill, FitMode::Fit] {
		let tiles = tiles_for(&dir, &ea, &AKP153, fit).unwrap();
		assert_eq!(tiles.len(), 15);
	}
	let _ = std::fs::remove_dir_all(&dir);
	let _ = std::fs::remove_dir_all(&source_dir);
}

#[test]
fn fit_whole_photo_letterboxes_without_stretching() {
	let (cw, ch) = AKP153.canvas_px();
	assert_eq!((cw, ch), (617, 351));
	// 4:3 white photo: full height, black bars left and right.
	let white = DynamicImage::ImageRgb8(RgbImage::from_pixel(800, 600, Rgb([255, 255, 255])));
	let canvas = fit_inside(&white, cw, ch);
	assert_eq!(canvas.dimensions(), (cw, ch));
	let content_w = (351.0f64 * 800.0 / 600.0).round() as u32; // 468
	let left = (cw - content_w) / 2; // 74
	assert_eq!(canvas.get_pixel(left - 2, 100).0, [0, 0, 0]);
	assert!(canvas.get_pixel(left + 2, 100).0[0] > 240);
	assert!(canvas.get_pixel(left + content_w - 3, 100).0[0] > 240);
	assert_eq!(canvas.get_pixel(left + content_w + 2, 100).0, [0, 0, 0]);
	assert!(canvas.get_pixel(300, 1).0[0] > 240 && canvas.get_pixel(300, 349).0[0] > 240, "full height used");
	// Never stretched: the photo's aspect ratio is kept.
	assert!((content_w as f64 / 351.0 - 800.0 / 600.0).abs() < 0.01);
	// Portrait photo: bars much wider.
	let tall = DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 600, Rgb([255, 255, 255])));
	let canvas = fit_inside(&tall, cw, ch);
	assert_eq!(canvas.get_pixel(100, 100).0, [0, 0, 0]);
	assert!(canvas.get_pixel(308, 100).0[0] > 240);
	// Very wide photo: bars above and below.
	let wide = DynamicImage::ImageRgb8(RgbImage::from_pixel(2000, 500, Rgb([255, 255, 255])));
	let canvas = fit_inside(&wide, cw, ch);
	assert_eq!(canvas.get_pixel(300, 5).0, [0, 0, 0]);
	assert!(canvas.get_pixel(300, 175).0[0] > 240);
	assert_eq!(canvas.get_pixel(300, 345).0, [0, 0, 0]);
}

#[test]
fn fit_keeps_the_gap_skipping_geometry() {
	// 4:3 photo whose right edge marks x = 1.0: in Fit the picture spans canvas x 74..542.
	let white = DynamicImage::ImageRgb8(RgbImage::from_pixel(800, 600, Rgb([255, 255, 255])));
	let tiles = slice_photo(&white, &AKP153, FitMode::Fit);
	assert_eq!(tiles.len(), 15);
	assert!(tiles.iter().all(|(_, t)| t.dimensions() == (85, 85)));
	// First column tile covers canvas x 0..85: black until x = 74, then white.
	let (_, first) = &tiles[0];
	assert_eq!(first.get_pixel(40, 40).0, [0, 0, 0]);
	assert!(first.get_pixel(80, 40).0[0] > 240);
	// Last column tile (x 532..617): white until 542, then black.
	let (_, last) = &tiles[4];
	assert!(last.get_pixel(4, 40).0[0] > 240);
	assert_eq!(last.get_pixel(40, 40).0, [0, 0, 0]);
	// Fill on the same photo has no bars.
	let tiles = slice_photo(&white, &AKP153, FitMode::Fill);
	assert!(tiles.iter().all(|(_, t)| t.get_pixel(1, 1).0[0] > 240 && t.get_pixel(83, 83).0[0] > 240));
}

#[test]
fn fit_and_fill_agree_when_the_photo_matches_the_deck() {
	let (cw, ch) = AKP153.canvas_px();
	let img = DynamicImage::ImageRgb8(RgbImage::from_fn(cw, ch, |x, y| Rgb([(x % 251) as u8, (y % 241) as u8, 120])));
	let fill = slice_photo(&img, &AKP153, FitMode::Fill);
	let fit = slice_photo(&img, &AKP153, FitMode::Fit);
	for ((_, a), (_, b)) in fill.iter().zip(fit.iter()) {
		let diff: u64 = a.pixels().zip(b.pixels()).map(|(p, q)| (0..3).map(|i| (p.0[i] as i32 - q.0[i] as i32).unsigned_abs() as u64).sum::<u64>()).sum();
		assert!(diff < 85 * 85 * 3, "same-shaped photos should come out the same ({diff})");
	}
}

#[test]
fn fit_setting_parsing_and_defaults() {
	assert_eq!(FitMode::parse("fit"), FitMode::Fit);
	assert_eq!(FitMode::parse(" Fit "), FitMode::Fit);
	assert_eq!(FitMode::parse("fill"), FitMode::Fill);
	assert_eq!(FitMode::parse(""), FitMode::Fill);
	assert_eq!(FitMode::parse("stretch"), FitMode::Fill);
	assert_eq!(crate::store::Settings::default().idle_photo_fit, "fill");
	// A settings file from before the option existed gets Fill and keeps everything else.
	let old: crate::store::Settings = serde_json::from_str(r#"{"version":"2.16.8","brightness":44,"idle_mode":"photos","idle_photo_seconds":60,"idle_photo_shuffle":true,"idle_settings_version":1}"#).unwrap();
	assert_eq!((old.idle_photo_fit.as_str(), old.idle_photo_seconds, old.idle_photo_shuffle, old.brightness), ("fill", 60, true, 44));
	// Cached tiles are kept per fit mode.
	let dir = temp_dir("fitcache");
	let source = dir.join("p.png");
	std::fs::write(&source, png_bytes(&RgbImage::from_pixel(400, 300, Rgb([200, 200, 200])))).unwrap();
	let entry = add_photo_to(&dir, &source).unwrap();
	let fill = tiles_for(&dir, &entry, &AKP153, FitMode::Fill).unwrap();
	let fit = tiles_for(&dir, &entry, &AKP153, FitMode::Fit).unwrap();
	assert_ne!(fill[0].1, fit[0].1);
	assert!(Arc::ptr_eq(&fill, &tiles_for(&dir, &entry, &AKP153, FitMode::Fill).unwrap()));
	let _ = std::fs::remove_dir_all(&dir);
}

fn add_numbered(dir: &Path, n: u8) -> PhotoEntry {
	let source = dir.join(format!("src-{n}.png"));
	std::fs::write(&source, png_bytes(&RgbImage::from_pixel(64, 48, Rgb([n * 40, 10, 10])))).unwrap();
	add_photo_to(dir, &source).unwrap()
}

#[test]
fn photos_can_be_reordered_and_the_order_is_saved() {
	let dir = temp_dir("order");
	let a = add_numbered(&dir, 1);
	let b = add_numbered(&dir, 2);
	let c = add_numbered(&dir, 3);
	let ids = |d: &Path| read_index(d).into_iter().map(|e| e.id).collect::<Vec<_>>();
	assert_eq!(ids(&dir), vec![a.id.clone(), b.id.clone(), c.id.clone()], "added order by default");
	let order = reorder_in(&dir, &[c.id.clone(), a.id.clone(), b.id.clone()]).unwrap();
	assert_eq!(order, vec![c.id.clone(), a.id.clone(), b.id.clone()]);
	assert_eq!(ids(&dir), vec![c.id.clone(), a.id.clone(), b.id.clone()], "saved to the index");
	// Unknown and repeated ids are ignored; photos left out keep their place after the listed ones.
	reorder_in(&dir, &["nope".to_owned(), b.id.clone(), b.id.clone()]).unwrap();
	assert_eq!(ids(&dir), vec![b.id.clone(), c.id.clone(), a.id.clone()]);
	// A photo added later goes to the end; removing one keeps the rest in order.
	let d = add_numbered(&dir, 4);
	assert_eq!(ids(&dir).last(), Some(&d.id));
	remove_photo_from(&dir, &c.id).unwrap();
	assert_eq!(ids(&dir), vec![b.id.clone(), a.id.clone(), d.id.clone()]);
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn default_photos_are_free_small_and_deck_shaped() {
	assert_eq!(DEFAULT_PHOTOS.len(), 3);
	let mut total = 0;
	for photo in DEFAULT_PHOTOS.iter() {
		total += photo.bytes.len();
		assert!(photo.id.starts_with("default-") && !photo.name.to_lowercase().contains("ajazz"));
		let img = load_oriented(photo.bytes).unwrap();
		assert!(img.width() >= 900 && img.width() <= 1300, "{} is {} px wide", photo.name, img.width());
		let (cw, ch) = AKP153.canvas_px();
		assert!((img.width() as f64 / img.height() as f64 - cw as f64 / ch as f64).abs() < 0.02, "{} matches the deck's shape", photo.name);
		assert_eq!(slice_photo(&img, &AKP153, FitMode::Fill).len(), 15);
	}
	assert!(total < 700_000, "defaults add {total} bytes to the installer");
}

#[test]
fn fresh_install_gets_the_defaults_once_and_deleted_ones_stay_deleted() {
	let dir = temp_dir("defaults");
	assert_eq!(seed_defaults_in(&dir, &DEFAULT_PHOTOS).unwrap(), 3);
	let entries = read_index(&dir);
	assert_eq!(entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["default-coastal-links", "default-parkland-fairway", "default-green-flag"]);
	for e in &entries {
		assert!(dir.join(&e.file).is_file() && dir.join(format!("{}.thumb.jpg", e.id)).is_file());
	}
	// A restart or an update: nothing is added again.
	assert_eq!(seed_defaults_in(&dir, &DEFAULT_PHOTOS).unwrap(), 0);
	assert_eq!(read_index(&dir).len(), 3);
	// The user deletes one and reorders: both stick through the next start.
	assert!(remove_photo_from(&dir, "default-parkland-fairway").unwrap());
	reorder_in(&dir, &["default-green-flag".to_owned(), "default-coastal-links".to_owned()]).unwrap();
	assert_eq!(seed_defaults_in(&dir, &DEFAULT_PHOTOS).unwrap(), 0);
	assert_eq!(read_index(&dir).iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["default-green-flag", "default-coastal-links"]);
	// Even deleting all of them leaves them deleted.
	remove_photo_from(&dir, "default-green-flag").unwrap();
	remove_photo_from(&dir, "default-coastal-links").unwrap();
	assert_eq!(seed_defaults_in(&dir, &DEFAULT_PHOTOS).unwrap(), 0);
	assert!(read_index(&dir).is_empty());
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_existing_install_gets_the_defaults_once_after_its_own_photos() {
	let dir = temp_dir("upgrade");
	let mine = add_numbered(&dir, 1);
	// No defaults.json yet: this install is upgrading.
	assert!(!dir.join("defaults.json").exists());
	assert_eq!(seed_defaults_in(&dir, &DEFAULT_PHOTOS).unwrap(), 3);
	let ids: Vec<String> = read_index(&dir).into_iter().map(|e| e.id).collect();
	assert_eq!(ids.len(), 4);
	assert_eq!(ids[0], mine.id, "the user's own photos stay first");
	assert_eq!(seed_defaults_in(&dir, &DEFAULT_PHOTOS).unwrap(), 0);
	// A later version with one more default offers only the new one.
	let mut more: Vec<DefaultPhoto> = vec![];
	for p in DEFAULT_PHOTOS.iter() {
		more.push(DefaultPhoto { id: p.id, name: p.name, bytes: p.bytes });
	}
	more.push(DefaultPhoto { id: "default-extra", name: "Extra", bytes: DEFAULT_PHOTOS[0].bytes });
	remove_photo_from(&dir, "default-parkland-fairway").unwrap();
	assert_eq!(seed_defaults_in(&dir, &more).unwrap(), 1);
	let ids: Vec<String> = read_index(&dir).into_iter().map(|e| e.id).collect();
	assert!(!ids.contains(&"default-parkland-fairway".to_owned()) && ids.contains(&"default-extra".to_owned()));
	let _ = std::fs::remove_dir_all(&dir);
}

/// Writes real slices and fade frames for the previews (cargo test -- --ignored preview_export).
#[test]
#[ignore]
fn preview_export() {
	let sources = std::env::var("PREVIEW_SRC").expect("PREVIEW_SRC");
	let out = std::path::PathBuf::from(std::env::var("PREVIEW_OUT").expect("PREVIEW_OUT"));
	std::fs::create_dir_all(&out).unwrap();
	for (fit_name, fit) in [("fill", FitMode::Fill), ("fit", FitMode::Fit)] {
		let mut previous: Option<Vec<RgbImage>> = None;
		for (n, source) in sources.split(';').enumerate() {
			let img = load_oriented(&std::fs::read(source).unwrap()).unwrap();
			let tiles: Vec<RgbImage> = slice_photo(&img, &AKP153, fit).into_iter().map(|(_, t)| t).collect();
			let from = previous.clone().unwrap_or_else(|| vec![RgbImage::new(AKP153.tile_px, AKP153.tile_px); 15]);
			for (f, weight) in fade_weights().into_iter().enumerate() {
				for (k, tile) in tiles.iter().enumerate() {
					let frame = if weight >= 1.0 { tile.clone() } else { blend(&from[k], tile, weight) };
					std::fs::write(out.join(format!("{fit_name}_p{n}_f{f}_k{k:02}.jpg")), encode_jpeg(&frame)).unwrap();
				}
			}
			previous = Some(tiles);
		}
	}
}
