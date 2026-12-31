import type { Action } from "./Action.ts";
import type { PresetPayload } from "./actionSections.ts";
import type { Context } from "./Context.ts";

import { type Writable, writable } from "svelte/store";

export const inspectedInstance: Writable<string | Context | null> = writable(null);

import { invoke } from "@tauri-apps/api/core";
let old: string | Context | null = null;
inspectedInstance.subscribe(async (value) => {
	await invoke("switch_property_inspector", {
		old: typeof old == "string" ? old : null,
		new: typeof value == "string" ? value : null,
	});
	old = value;
});

/**
 * Property inspector iframes are keyed by the context of the instance they belong to. When a different button lands on
 * a context that already had one (a swap, or a library drop that replaces a button) the iframe has to be rebuilt so it
 * loads the new button's inspector and settings. Bumping the epoch of a slot ("device.profile.controller.position")
 * does that for the slot and its folder children.
 */
export const inspectorEpoch: Writable<Record<string, number>> = writable({});
export function slotKey(context: Context | string): string {
	if (typeof context == "string") return context.split(".").slice(0, 4).join(".");
	return `${context.device}.${context.profile}.${context.controller}.${context.position}`;
}
export function bumpInspector(...slots: (Context | string)[]) {
	inspectorEpoch.update((epochs) => {
		const next = { ...epochs };
		for (const slot of slots) {
			const key = slotKey(slot);
			next[key] = (next[key] ?? 0) + 1;
		}
		return next;
	});
}

export const inspectedParentAction: Writable<Context | null> = writable(null);

export const openContextMenu: Writable<{ context: Context; x: number; y: number } | null> = writable(null);
document.addEventListener("click", () => openContextMenu.set(null));
document.addEventListener("keydown", (event) => {
	if (event.key == "Escape") openContextMenu.set(null);
});
globalThis.addEventListener("blur", () => openContextMenu.set(null));

/** `preset` carries the settings and key art of a sim preset from the Actions sidebar (see actionSections.ts). */
export type CopiedItem = { type: "instance"; source: Context } | { type: "action"; action: Action; preset?: PresetPayload };
export const copiedItem: Writable<CopiedItem | null> = writable(null);
