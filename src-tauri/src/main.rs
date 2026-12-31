// Prevents additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod application_watcher;
mod device_sleep;
mod device_test;
mod elgato;
mod encoder_layouts;
mod events;
mod golfdeck;
mod idle_photos;
mod golfdeck_seed;
pub(crate) mod golfdeck_upgrade;
mod license;
mod plugins;
mod power_events;
mod replug;
mod reset;
mod shared;
mod simfocus;
mod store;
mod versioning;
mod zip_extract;

mod built_info {
	include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

use events::frontend;
use shared::PRODUCT_NAME;

use std::sync::OnceLock;
use std::time::Duration;

use tauri::{
	AppHandle, Builder, Manager, WindowEvent,
	menu::{IconMenuItemBuilder, MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
	tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
const SAVE_PROBE: Duration = Duration::from_secs(30);

fn show_window(app: &AppHandle) -> Result<(), tauri::Error> {
	#[cfg(target_os = "macos")]
	{
		use tauri::ActivationPolicy;
		let _ = app.set_activation_policy(ActivationPolicy::Regular);
	}

	let window = app.get_webview_window("main").ok_or_else(|| tauri::Error::WebviewNotFound)?;
	window.show().and_then(|_| window.set_focus())
}

fn hide_window(app: &AppHandle) -> Result<(), tauri::Error> {
	let window = app.get_webview_window("main").ok_or_else(|| tauri::Error::WebviewNotFound)?;
	window.hide()?;

	#[cfg(target_os = "macos")]
	{
		use tauri::ActivationPolicy;
		let _ = app.set_activation_policy(ActivationPolicy::Accessory);
	}

	Ok(())
}

#[tokio::main]
async fn main() {
	log_panics::init();
	let _ = fix_path_env::fix();

	#[cfg(target_os = "linux")]
	// SAFETY: std::env::set_var can cause race conditions in multithreaded contexts. We have not spawned any other threads at this point.
	unsafe {
		std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
		std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
	}

	let app = match Builder::default()
		.invoke_handler(tauri::generate_handler![
			frontend::restart,
			frontend::get_devices,
			frontend::get_port_base,
			frontend::get_categories,
			frontend::get_sim_preset_catalog,
			frontend::get_localisations,
			frontend::get_applications,
			frontend::get_application_profiles,
			frontend::set_application_profiles,
			frontend::get_fonts,
			frontend::instances::create_instance,
			frontend::instances::move_instance,
			frontend::instances::swap_instances,
			frontend::instances::replace_instance,
			frontend::instances::remove_instance,
			frontend::instances::set_state,
			frontend::instances::set_child_delay,
			frontend::instances::set_instance_settings,
			frontend::instances::update_image,
			frontend::instances::trigger_virtual_press,
			frontend::profiles::get_profiles,
			frontend::profiles::get_selected_profile,
			frontend::profiles::set_selected_profile,
			frontend::profiles::delete_profile,
			frontend::profiles::rename_profile,
			frontend::property_inspector::make_info,
			frontend::property_inspector::switch_property_inspector,
			frontend::property_inspector::open_url,
			frontend::plugins::list_plugins,
			frontend::plugins::install_plugin,
			frontend::plugins::remove_plugin,
			frontend::plugins::reload_plugin,
			frontend::plugins::show_settings_interface,
			frontend::settings::get_settings,
			frontend::settings::set_settings,
			frontend::settings::note_window_activity,
			idle_photos::idle_photos_list,
			idle_photos::idle_photos_add,
			idle_photos::idle_photos_remove,
			idle_photos::idle_photos_reorder,
			frontend::settings::open_config_directory,
			frontend::settings::open_log_directory,
			frontend::settings::get_build_info,
			frontend::settings::backup_config_directory,
			frontend::settings::reset_to_defaults,
			frontend::settings::restore_config_directory,
			frontend::updates::fetch_update_feed,
			frontend::updates::get_app_version,
			device_test::device_test_list,
			device_test::device_test_start,
			device_test::device_test_ping,
			device_test::device_test_images,
			device_test::device_test_clear,
			device_test::device_test_brightness,
			device_test::device_test_take_presses,
			device_test::device_test_go_live,
			device_test::device_test_switch_profile,
			device_test::device_test_finish,
			device_test::device_test_sim_status,
			device_test::device_test_save_record,
			device_test::device_test_take_launch_flag,
			device_test::device_test_launch_pending,
			license::license_status,
			license::license_recheck,
			license::license_activate,
			license::license_deactivate,
			license::license_take_pending_link,
			simfocus::sim_links_list,
			simfocus::sim_link_capture,
			simfocus::sim_windows_list,
			simfocus::sim_pick_window,
			simfocus::sim_unlink,
			simfocus::sim_targets_open,
		])
		.setup(|app| {
			APP_HANDLE.set(app.handle().clone()).unwrap();

			// Start menu shortcut "Sim Deck Device Test" runs sim-deck.exe --device-test.
			if std::env::args().any(|v| v == "--device-test") {
				device_test::request_launch_ui();
			}

			#[cfg(windows)]
			if !std::env::args().any(|v| v == "--hide") {
				let _ = app.get_webview_window("main").unwrap().show();
			}
			#[cfg(not(windows))]
			if std::env::args().any(|v| v == "--hide") {
				let _ = hide_window(app.handle());
			}

			let mut settings = store::get_settings();
			use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
			use versioning::{StoredVersion, check_stored_version};
			let current_version = semver::Version::parse(built_info::PKG_VERSION)?;
			let settings_version = semver::Version::parse(&settings.value.version)?;
			match check_stored_version(&current_version, &settings_version) {
				StoredVersion::UpgradeRequired => {
					app.get_webview_window("main").unwrap().close().unwrap();
					app.dialog()
						.message(format!(
							"A newer version of {PRODUCT_NAME} created configuration files on this device. This version is v{}; please upgrade to v{} or newer.",
							built_info::PKG_VERSION,
							settings.value.version
						))
						.title(format!("{PRODUCT_NAME} upgrade required"))
						.kind(MessageDialogKind::Error)
						.show(|_| APP_HANDLE.get().unwrap().exit(1));
					return Ok(());
				}
				StoredVersion::Update => {
					settings.value.version = built_info::PKG_VERSION.to_owned();
					settings.save()?;
				}
				StoredVersion::Keep => {}
			}
			// 2.16.9: idle settings (10-minute default, sleep / screensaver) for settings files from older builds.
			if device_sleep::migrate_idle_settings(&mut settings.value) {
				log::info!("Idle settings migrated: after {} minute(s), mode {}", settings.value.sleep_timeout_minutes, settings.value.idle_mode);
				settings.save()?;
			}

			#[cfg(not(debug_assertions))]
			if settings.value.autolaunch {
				use tauri_plugin_autostart::ManagerExt;
				if let Err(error) = app.autolaunch().enable() {
					log::warn!("Failed to enable start at login: {error}");
				}
			}

			tokio::spawn(async {
				loop {
					elgato::initialise_devices().await;
					tokio::time::sleep(std::time::Duration::from_secs(10)).await;
				}
			});

			tokio::spawn(async {
				loop {
					tokio::time::sleep(SAVE_PROBE).await;
					if let Err(error) = store::profiles::flush_stale_profiles().await {
						log::error!("Failed to flush stale profiles: {error}");
					}
				}
			});

			plugins::initialise_plugins();
			license::init();
			let _ = simfocus::load_targets();
			// Launched by a simtuner://activate link (Sim Deck wasn't running).
			if let Some(link) = std::env::args().find(|a| a.starts_with("simtuner://activate")) {
				license::handle_activate_url(&link);
			}
			application_watcher::init_application_watcher();
			device_sleep::init_device_sleep();
			// 2.16.9: the default slideshow photos, offered once to every install.
			std::thread::spawn(idle_photos::seed_defaults);
			power_events::init_power_events();

			let label = IconMenuItemBuilder::with_id("label", PRODUCT_NAME)
				.icon(app.default_window_icon().unwrap().clone())
				.enabled(false)
				.build(app)?;
			let show = MenuItemBuilder::with_id("show", "Show").build(app)?;
			let hide = MenuItemBuilder::with_id("hide", "Hide").build(app)?;
			let device_test_item = MenuItemBuilder::with_id("device_test", "Sim Deck Device Test").build(app)?;
			let restart = MenuItemBuilder::with_id("restart", "Restart").build(app)?;
			let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
			let separator = PredefinedMenuItem::separator(app)?;
			let menu = MenuBuilder::new(app).items(&[&label, &separator, &show, &hide, &device_test_item, &separator, &restart, &quit]).build()?;
			let _tray = TrayIconBuilder::with_id("sim-deck")
				.tooltip(PRODUCT_NAME)
				.menu(&menu)
				.icon(app.default_window_icon().unwrap().clone())
				.show_menu_on_left_click(false)
				.on_tray_icon_event(move |icon, event| {
					if let TrayIconEvent::Click { button, button_state, .. } = event {
						if button != MouseButton::Left || button_state != MouseButtonState::Down {
							return;
						}

						let app_handle = icon.app_handle();
						let window = app_handle.get_webview_window("main").unwrap();
						let _ = if window.is_visible().unwrap_or(false) { hide_window(app_handle) } else { show_window(app_handle) };
					}
				})
				.on_menu_event(move |app, event| {
					let _ = match event.id().as_ref() {
						"show" => show_window(app),
						"hide" => hide_window(app),
						"device_test" => {
							let shown = show_window(app);
							device_test::open_ui(app);
							shown
						}
						"restart" => shared::restart(app),
						"quit" => {
							app.exit(0);
							Ok(())
						}
						_ => Ok(()),
					};
				})
				.build(app)?;

			#[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
			{
				use tauri_plugin_deep_link::DeepLinkExt;
				let _ = app.deep_link().register_all();
			}

			Ok(())
		})
		.plugin(
			tauri_plugin_log::Builder::default()
				.targets([Target::new(TargetKind::LogDir { file_name: None }), Target::new(TargetKind::Stdout)])
				.level(log::LevelFilter::Info)
				.level_for("opendeck", log::LevelFilter::Debug)
				// Local timestamps, and keep recent history: the default deletes the log whenever it passes 40 KB.
				.timezone_strategy(TimezoneStrategy::UseLocal)
				.max_file_size(2_000_000)
				.rotation_strategy(RotationStrategy::KeepSome(5))
				.build(),
		)
		.plugin(tauri_plugin_cors_fetch::init())
		.plugin(
			tauri_plugin_single_instance::Builder::new()
				.callback(|app, args, _| {
					if let Some(link) = args.iter().find(|x| x.starts_with("simtuner://activate")) {
						license::handle_activate_url(link);
					} else if let Some(pos) = args.iter().position(|x| x.starts_with("openaction://") || x.starts_with("simtuner://"))
						&& let Ok(url) = reqwest::Url::parse(&args[pos])
						&& let Some(mut path) = url.path_segments()
					{
						if url.host_str() == Some("plugins")
							&& path.next() == Some("message")
							&& let Some(plugin_id) = path.next()
						{
							if !url.query_pairs().any(|(k, v)| k == url.scheme() && v == "hidden") {
								let _ = show_window(app);
							}

							let plugin_id = plugin_id.to_owned();
							let url = args[pos].clone();
							std::thread::spawn(move || {
								tauri::async_runtime::block_on(async move {
									if let Err(error) = events::outbound::deep_link::did_receive_deep_link(&plugin_id, url).await {
										log::error!("Failed to process deep link for plugin {plugin_id}: {error}");
									}
								});
							});
						}
					} else if args.iter().any(|x| x.to_lowercase().trim() == "--device-test") {
						let _ = show_window(app);
						device_test::open_ui(app);
					} else if let Some(pos) = args.iter().position(|x| x.to_lowercase().trim() == "--reload-plugin") {
						if args.len() > pos + 1 {
							let app = app.clone();
							let plugin_id = args[pos + 1].clone();
							std::thread::spawn(move || {
								tauri::async_runtime::block_on(frontend::plugins::reload_plugin(app, plugin_id));
							});
						}
					} else if let Some(pos) = args.iter().position(|x| x.to_lowercase().trim() == "--sleep-device") {
						if args.len() > pos + 1 {
							let device_id = args[pos + 1].clone();
							std::thread::spawn(move || {
								if let Err(error) = tauri::async_runtime::block_on(device_sleep::sleep_device(device_id)) {
									log::error!("Failed to sleep device: {error}");
								}
							});
						}
					} else if let Some(pos) = args.iter().position(|x| x.to_lowercase().trim() == "--wake-device") {
						if args.len() > pos + 1 {
							let device_id = args[pos + 1].clone();
							std::thread::spawn(move || {
								if let Err(error) = tauri::async_runtime::block_on(device_sleep::wake_device(&device_id)) {
									log::error!("Failed to wake device: {error}");
								}
							});
						}
					} else if let Some(pos) = args.iter().position(|x| x.to_lowercase().trim() == "--process-message") {
						if args.len() > pos + 1 {
							let message = args[pos + 1].clone();
							std::thread::spawn(move || {
								tauri::async_runtime::block_on(events::inbound::process_incoming_message(Ok(tokio_tungstenite::tungstenite::Message::Text(message.into())), "", true));
							});
						}
					} else {
						let _ = show_window(app);
					}
				})
				.dbus_id("com.simtuner.deck")
				.build(),
		)
		.plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hide"])))
		.plugin(tauri_plugin_dialog::init())
		.plugin(tauri_plugin_deep_link::init())
		.on_window_event(|window, event| {
			if window.label() != "main" {
				return;
			}
			if let WindowEvent::Focused(true) = event {
				tauri::async_runtime::spawn(device_sleep::note_window_activity());
			}
			if let WindowEvent::CloseRequested { api, .. } = event {
				if store::get_settings().value.background {
					let _ = hide_window(window.app_handle());
					api.prevent_close();
				} else {
					window.app_handle().exit(0);
				}
			}
		})
		.build(tauri::generate_context!())
	{
		Ok(app) => app,
		Err(error) => panic!("failed to build Tauri application: {}", error),
	};

	app.run(|_app, event| {
		if let tauri::RunEvent::Exit = event {
			futures::executor::block_on(async {
				events::outbound::keypad::release_all_on_exit().await;
				let device_ids = shared::DEVICES.iter().filter(|entry| !entry.id.starts_with("sd-")).map(|entry| entry.id.clone()).collect::<Vec<_>>();
				for id in device_ids {
					let _ = events::outbound::devices::clear_screen(id).await;
				}
			});

			#[cfg(windows)]
			{
				std::thread::sleep(std::time::Duration::from_millis(750));
				futures::executor::block_on(plugins::deactivate_plugins());
			}

			let flush_future = store::profiles::flush_stale_profiles();
			match futures::executor::block_on(flush_future) {
				Ok(_) => log::info!("Successfully flushed all stale profiles on exit"),
				Err(error) => log::error!("Failed to flush stale profiles on exit: {error}"),
			}

			tokio::spawn(elgato::reset_devices());
		}
	});
}
