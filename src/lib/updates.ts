// Sim Deck update-availability state (SB-18): checks simtuner.com shortly after launch and every 6 hours,
// caches results for 10 minutes, and remembers a per-version "remind me later" dismissal.
import { invoke } from "@tauri-apps/api/core";
import { derived, get, writable } from "svelte/store";

import { evaluateFeed, type UpdateFeed, type UpdateResult } from "./updateCheck.ts";

export type UpdateState = UpdateResult & {
	checking: boolean;
	checkedAt: number | null;
	failed: boolean;
};

const CACHE_MS = 10 * 60 * 1000;
const RECHECK_MS = 6 * 60 * 60 * 1000;
const FIRST_CHECK_DELAY_MS = 5000;
const DISMISS_KEY = "simdeck.update.dismissed";

export const updateState = writable<UpdateState>({
	available: false,
	current: "",
	latest: null,
	notes: "",
	downloadUrl: null,
	size: -1,
	checking: false,
	checkedAt: null,
	failed: false,
});

function readDismissed(): string | null {
	try {
		return localStorage.getItem(DISMISS_KEY);
	} catch {
		return null;
	}
}

export const dismissedVersion = writable<string | null>(readDismissed());

/** True when the top-bar "Update available" badge should show. */
export const showUpdateBadge = derived([updateState, dismissedVersion], ([$state, $dismissed]) => $state.available && $state.latest != $dismissed);

/** Set to true to ask the Settings popup to open (used by the top-bar badge). */
export const settingsOpenRequest = writable(false);

export function dismissUpdate() {
	const latest = get(updateState).latest;
	if (!latest) return;
	try {
		localStorage.setItem(DISMISS_KEY, latest);
	} catch {
		// Not persisted; still hidden for this session.
	}
	dismissedVersion.set(latest);
}

export async function checkForUpdate(force = false): Promise<UpdateState> {
	const state = get(updateState);
	if (state.checking) return state;
	if (!force && state.checkedAt && Date.now() - state.checkedAt < CACHE_MS) return state;
	updateState.set({ ...state, checking: true });
	let current = state.current;
	try {
		if (!current) current = await invoke<string>("get_app_version");
		const feed = await invoke<UpdateFeed | null>("fetch_update_feed");
		updateState.set({ ...evaluateFeed(current, feed), checking: false, checkedAt: Date.now(), failed: false });
	} catch {
		// Offline or feed unavailable: keep any earlier result, never block Sim Deck.
		updateState.set({ ...get(updateState), current, checking: false, checkedAt: Date.now(), failed: true });
	}
	return get(updateState);
}

let started = false;
export function startUpdateChecks() {
	if (started) return;
	started = true;
	setTimeout(() => checkForUpdate(), FIRST_CHECK_DELAY_MS);
	setInterval(() => checkForUpdate(true), RECHECK_MS);
}

export function openUpdateDownload() {
	const url = get(updateState).downloadUrl;
	if (url) invoke("open_url", { url });
}
