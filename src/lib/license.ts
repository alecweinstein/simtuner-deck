// Sim Deck license state for the window (hard lock, no trial; see src-tauri/src/license.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type Writable, writable } from "svelte/store";

export type LicenseState = "licensed" | "licensed_offline" | "unlicensed" | "problem" | "offline_expired";

export type LicenseView = {
	state: LicenseState;
	key_hint: string | null;
	last_code: string | null;
	last_ok_at: number | null;
	last_checked_at: number | null;
	offline: boolean;
	seats_used: number | null;
	seats_max: number | null;
	locked: boolean;
	show_reminder: boolean;
	show_activate_tile: boolean;
	message: string;
};

export type LicenseActionResult = { ok: boolean; code: string; message: string; view: LicenseView };

export const licenseView: Writable<LicenseView | null> = writable(null);
/** Open the license panel, optionally with a key to prefill (from a simtuner://activate link). */
export const licensePanelRequest: Writable<{ key: string | null } | null> = writable(null);

let started = false;
export function startLicense() {
	if (started) return;
	started = true;
	invoke<LicenseView>("license_status").then((v) => licenseView.set(v));
	listen<LicenseView>("license_changed", ({ payload }) => licenseView.set(payload));
	listen<string | null>("license_open", ({ payload }) => {
		invoke("license_take_pending_link");
		licensePanelRequest.set({ key: payload ?? null });
	});
	invoke<{ pending: boolean; key: string | null }>("license_take_pending_link").then((link) => {
		if (link?.pending) licensePanelRequest.set({ key: link.key ?? null });
	});
}

export function stateLabel(v: LicenseView | null): string {
	switch (v?.state) {
		case "licensed":
		case "licensed_offline":
			return "Activated";
		case "unlicensed":
			return "Not activated";
		case "problem":
		case "offline_expired":
			return "Needs attention";
		default:
			return "";
	}
}
