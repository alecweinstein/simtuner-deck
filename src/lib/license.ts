// Sim Deck 2.16.0: license state for the window (soft enforcement; see src-tauri/src/license.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type Writable, writable } from "svelte/store";

export type LicenseState = "licensed" | "licensed_offline" | "grace" | "unlicensed" | "problem";

export type LicenseView = {
	state: LicenseState;
	key_hint: string | null;
	grace_days_left: number;
	last_code: string | null;
	last_ok_at: number | null;
	last_checked_at: number | null;
	offline: boolean;
	seats_used: number | null;
	seats_max: number | null;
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

// The reminder banner can be put off: a week during the grace period, a day after it.
const SNOOZE_KEY = "simdeck.licenseReminderSnoozedUntil";
export const reminderSnoozedUntil: Writable<number> = writable(Number(globalThis.localStorage?.getItem(SNOOZE_KEY) ?? 0) || 0);
export function snoozeReminder(state: LicenseState) {
	const until = Date.now() + (state === "grace" ? 7 : 1) * 86_400_000;
	globalThis.localStorage?.setItem(SNOOZE_KEY, String(until));
	reminderSnoozedUntil.set(until);
}

export function stateLabel(v: LicenseView | null): string {
	switch (v?.state) {
		case "licensed":
		case "licensed_offline":
			return "Activated";
		case "grace":
			return "Not activated yet";
		case "unlicensed":
			return "Not activated";
		case "problem":
			return "Needs attention";
		default:
			return "";
	}
}
