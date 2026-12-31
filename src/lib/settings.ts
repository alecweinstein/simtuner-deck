export type Settings = {
	version: string;
	language: string;
	brightness: number;
	sleep_timeout_minutes: number;
	sleep_when_computer_locked: boolean;
	idle_mode: "sleep" | "screensaver" | "photos";
	idle_photo_seconds: number;
	idle_photo_shuffle: boolean;
	idle_photo_fit: "fill" | "fit";
	idle_settings_version: number;
	rotation: number;
	background: boolean;
	autolaunch: boolean;
	separatewine: boolean;
	developer: boolean;
	disableelgato: boolean;
	autofocus_sim: boolean;
};

import { invoke } from "@tauri-apps/api/core";
import { type Writable, writable } from "svelte/store";
import { locale } from "./i18n.ts";

export const settings: Writable<Settings | null> = writable(null);
(async () => settings.set(await invoke("get_settings")))();
export const localisations: Writable<{ [plugin: string]: any } | null> = writable(null);
settings.subscribe(async (value) => {
	if (value) {
		await invoke("set_settings", { settings: value });
		locale.set(value.language);
		localisations.set(await invoke("get_localisations", { locale: value.language }));
	}
});
