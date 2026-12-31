<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { ActionState } from "$lib/ActionState";
	import type { Context } from "$lib/Context";
	import type { CopiedItem } from "$lib/propertyInspector";

	import Clipboard from "phosphor-svelte/lib/Clipboard";
	import Copy from "phosphor-svelte/lib/Copy";
	import Pencil from "phosphor-svelte/lib/Pencil";
	import Trash from "phosphor-svelte/lib/Trash";
	import InstanceEditor from "./InstanceEditor.svelte";

	import { t } from "$lib/i18n";
	import { copiedItem, inspectedInstance, inspectedParentAction, openContextMenu } from "$lib/propertyInspector";
	import { CanvasLock, renderImage } from "$lib/rendererHelper";
	import { settings } from "$lib/settings";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { onDestroy, tick } from "svelte";

	export let context: Context | null;
	export let label: string = "";
	export let tabindex: number = 0;
	export let role: string = "gridcell";

	// One-way binding for slot data.
	export let inslot: ActionInstance | null;
	let slot: ActionInstance | null;
	let lastInslot: ActionInstance | null | undefined;
	const update = (inslot: ActionInstance | null) => {
		if (inslot === lastInslot) return;
		if (inslot && context && inslot.context.split(".")[0] != context.device) return;
		lastInslot = inslot;
		slot = inslot;
	};
	$: update(inslot);

	export let active: boolean = true;
	export let scale: number = 1;
	// On-screen display scale of the whole tile (layout pitch + visual size). The canvas itself keeps its full
	// hardware resolution (`size`), so the image sent to the device is unaffected.
	export let displayScale: number = 1;
	// "hardware" sits the keycap in a faceplate collar (tighter radius, ring around the collar);
	// "strip" renders the tile as a flush segment of the side LCD glass rather than a raised keycap.
	export let variant: "keycap" | "hardware" | "strip" = "keycap";
	export let isTouchPoint: boolean = false;
	let pressed: boolean = false;

	let state: ActionState | undefined;
	$: {
		if (!slot) {
			state = undefined;
		} else {
			state = slot.states[slot.current_state];
		}
	}

	// Stop listening once this key is gone (a replug or page switch destroys and recreates keys).
	const unlisteners: Promise<() => void>[] = [];
	onDestroy(() => unlisteners.forEach(async (u) => (await u)()));

	unlisteners.push(listen("update_state", ({ payload }: { payload: { context: string; contents: ActionInstance | null } }) => {
		if (payload.context == slot?.context) slot = payload.contents;
	}));

	unlisteners.push(listen("key_moved", ({ payload }: { payload: { context: Context; pressed: boolean } }) => {
		if (JSON.stringify(context) == JSON.stringify(payload.context)) pressed = payload.pressed;
	}));

	function select(event: MouseEvent | KeyboardEvent) {
		if (event instanceof MouseEvent && event.ctrlKey) return;
		$openContextMenu = null;
		if (!slot) {
			$inspectedInstance = context;
			return;
		}
		if (slot.action.uuid == "opendeck.multiaction" || slot.action.uuid == "opendeck.toggleaction") {
			$inspectedParentAction = context;
		} else {
			$inspectedInstance = slot.context;
		}
	}

	function onfocus() {
		$openContextMenu = null;
		if (!slot) {
			$inspectedInstance = context;
			return;
		}
		if (slot.action.uuid != "opendeck.multiaction" && slot.action.uuid != "opendeck.toggleaction") {
			$inspectedInstance = slot.context;
		} else {
			$inspectedInstance = context;
		}
	}

	let contextMenuEl: HTMLDivElement;
	async function contextMenu(event: MouseEvent | KeyboardEvent) {
		event.preventDefault();
		if (!active || !context) return;
		const rect = canvas.getBoundingClientRect();
		let x = event instanceof MouseEvent && event.x ? event.x : rect.left;
		let y = event instanceof MouseEvent && event.y ? event.y : rect.bottom;
		$openContextMenu = { context, x, y };
		await tick();
		contextMenuEl?.querySelector("button")?.focus();
	}

	let showEditor = false;
	function edit() {
		$openContextMenu = null;
		showEditor = true;
	}

	function copy() {
		$openContextMenu = null;
		if (!context || !slot) return;
		copiedItem.set({ type: "instance", source: context });
	}

	export let handlePaste: ((item: CopiedItem, destination: Context) => Promise<void>) | undefined = undefined;
	async function paste() {
		$openContextMenu = null;
		if (!$copiedItem || !context || !handlePaste) return;
		await handlePaste($copiedItem, context);
		await tick();
		$inspectedInstance = `${context.device}.${context.profile}.${context.controller}.${context.position}.0`;
	}

	async function clear() {
		$openContextMenu = null;
		if (!slot) return;
		await invoke("remove_instance", { context: slot.context });
		showEditor = false;
		slot = null;
		inslot = slot;
		await tick();
		$inspectedInstance = context;
	}

	let showAlert: boolean = false;
	let showOk: boolean = false;
	let timeouts: number[] = [];
	unlisteners.push(listen("show_alert", ({ payload }: { payload: string }) => {
		if (!slot || payload != slot.context) return;
		timeouts.forEach(clearTimeout);
		showOk = false;
		showAlert = true;
		timeouts.push(setTimeout(() => (showAlert = false), 1.5e3));
	}));
	unlisteners.push(listen("show_ok", ({ payload }: { payload: string }) => {
		if (!slot || payload != slot.context) return;
		timeouts.forEach(clearTimeout);
		showAlert = false;
		showOk = true;
		timeouts.push(setTimeout(() => (showOk = false), 1.5e3));
	}));

	let canvas: HTMLCanvasElement;
	let lock = new CanvasLock();
	export let size = 144;
	// Canvas resolution defaults to a square `size`, but rectangular controllers (e.g. the Neo's infobar) can override this.
	export let width: number = size;
	export let height: number = size;
	$: (async () => {
		const sl = structuredClone(slot);
		if (!sl) {
			const unlock = await lock.lock();
			try {
				const ctx = canvas?.getContext("2d");
				if (ctx) ctx.clearRect(0, 0, canvas.width, canvas.height);
				if (active) await invoke("update_image", { context, image: null });
			} finally {
				unlock();
			}
		} else {
			const unlock = await lock.lock();
			try {
				let fallback = sl.action.states[sl.current_state]?.image ?? sl.action.icon;
				if (state && canvas) await renderImage(canvas, context, state, fallback, showOk, showAlert, true, active, pressed, $settings?.rotation);
			} finally {
				unlock();
			}
		}
	})();

	function clearAndRedraw() {
		canvas?.getContext("2d")?.clearRect(0, 0, canvas.width, canvas.height);
		slot = slot;
	}
	$: if ($settings?.rotation != undefined) {
		clearAndRedraw();
	}

	async function triggerVirtualPress() {
		if (!active || !context || !slot) return;
		await invoke("trigger_virtual_press", { context });
	}

	$: accessibleLabel =
		label + (slot ? ": " + slot.action.name + (state?.show && (state?.text_override || state?.text) ? " - " + (state.text_override || state.text) : "") : "");
</script>

<div
	class="sd-key relative"
	class:sd-key-shaped={context?.controller == "Encoder" || context?.controller == "Infobar"}
	class:sd-key-hw={variant == "hardware"}
	class:sd-key-strip={variant == "strip"}
	style={`transform: scale(${((112 /* desired inner size */ * displayScale) / size) * scale}); --sd-cap: ${Math.min(width, height)}px;`}
>
	<canvas
		bind:this={canvas}
		class="sd-keycap relative border-3 rounded-3xl outline-none outline-offset-[3px] outline-sd-accent"
		style={`margin: ${-((size + 3 * 2 /* border */ - 132 * displayScale) /* desired outer size */ / 2)}px;`}
		class:outline-solid={active && ((slot && $inspectedInstance == slot.context) || (context && $inspectedInstance == context))}
		class:sd-keycap-selected={active && ((slot && $inspectedInstance == slot.context) || (context && $inspectedInstance == context))}
		class:sd-keycap-empty={slot == null}
		class:sd-keycap-pressed={pressed}
		class:rounded-full!={context?.controller == "Encoder"}
		class:rounded-lg!={context?.controller == "Infobar"}
		class:bg-black={slot != null}
		{width}
		{height}
		draggable={slot != null}
		{tabindex}
		{role}
		aria-label={accessibleLabel}
		on:dragstart
		on:dragover
		on:drop
		on:click|stopPropagation={select}
		on:dblclick|stopPropagation={triggerVirtualPress}
		on:keydown={(e) => {
			if (!active || !context) return;
			if (e.key == "Enter") select(e);
			else if (e.key == "F2") edit();
			else if ((e.ctrlKey || e.metaKey) && e.key == "c") copy();
			else if ((e.ctrlKey || e.metaKey) && e.key == "v") paste();
			else if (e.key == "Delete") clear();
			else if (e.key == "ContextMenu" || (e.shiftKey && e.key == "F10")) contextMenu(e);
		}}
		on:keyup|stopPropagation={(e) => {
			if (!active || !context) return;
			if (e.key == " ") select(e);
		}}
		on:focus={onfocus}
		on:contextmenu={contextMenu}
	/>
	{#if isTouchPoint && !slot}
		<div class="absolute left-1/4 top-1/2 w-1/2 border-t-4 border-neutral-700 pointer-events-none"></div>
	{:else if !slot && active && context?.controller == "Keypad"}
		<svg class="sd-key-plus" viewBox="0 0 24 24" width="30" height="30" fill="none" aria-hidden="true">
			<path d="M12 6v12M6 12h12" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
		</svg>
	{/if}
</div>

{#if $openContextMenu && $openContextMenu?.context == context}
	<div
		bind:this={contextMenuEl}
		class="sd-glass sd-pop fixed min-w-40 p-1 font-medium text-[13px] text-neutral-200 rounded-xl z-10"
		style={`left: ${$openContextMenu.x}px; top: ${$openContextMenu.y}px;`}
	>
		{#if !slot}
			<button class="flex flex-row items-center w-full h-8 px-2.5 hover:bg-white/[0.07] rounded-lg cursor-pointer" on:click|stopPropagation={paste}>
				<Clipboard size="16" class="text-neutral-400" />
				<span class="ml-2.5">{$t("key.paste")}</span>
			</button>
		{:else}
			<button class="flex flex-row items-center w-full h-8 px-2.5 hover:bg-white/[0.07] rounded-lg cursor-pointer" on:click|stopPropagation={edit}>
				<Pencil size="16" class="text-neutral-400" />
				<span class="ml-2.5">{$t("key.edit")}</span>
				<kbd class="ml-auto pl-4 font-sans text-[11px] text-neutral-500">F2</kbd>
			</button>
			<button class="flex flex-row items-center w-full h-8 px-2.5 hover:bg-white/[0.07] rounded-lg cursor-pointer" on:click|stopPropagation={copy}>
				<Copy size="16" class="text-neutral-400" />
				<span class="ml-2.5">{$t("key.copy")}</span>
				<kbd class="ml-auto pl-4 font-sans text-[11px] text-neutral-500">Ctrl C</kbd>
			</button>
			<div class="my-1 mx-2 h-px bg-white/[0.07]" role="separator"></div>
			<button
				class="flex flex-row items-center w-full h-8 px-2.5 text-red-300 hover:bg-red-500/[0.12] rounded-lg cursor-pointer"
				on:click|stopPropagation={clear}
			>
				<Trash size="16" class="text-red-400" />
				<span class="ml-2.5">{$t("key.delete")}</span>
				<kbd class="ml-auto pl-4 font-sans text-[11px] text-red-400/60">Del</kbd>
			</button>
		{/if}
	</div>
{/if}

{#if slot && showEditor}
	<InstanceEditor bind:instance={slot} bind:showEditor />
{/if}

<style>
	/* High-DPI LCD keycap: machined bezel, recessed glass, emerald focus ring. Sizes here are pre-scale (canvas space). */
	.sd-keycap {
		border-color: #23262b;
		box-shadow:
			inset 0 0 0 1px rgb(255 255 255 / 0.05),
			inset 0 2px 0 rgb(255 255 255 / 0.06),
			inset 0 -3px 6px rgb(0 0 0 / 0.35),
			0 2px 0 rgb(255 255 255 / 0.04),
			0 10px 18px -6px rgb(0 0 0 / 0.85),
			0 3px 5px rgb(0 0 0 / 0.55);
		transition:
			border-color 140ms var(--sd-ease),
			box-shadow 180ms var(--sd-ease),
			filter 140ms var(--sd-ease),
			transform 120ms var(--sd-ease);
	}
	.sd-keycap:hover {
		border-color: #3a3f46;
		filter: brightness(1.07);
	}
	.sd-keycap-empty {
		border-color: #1a1c20;
		background: radial-gradient(90% 90% at 50% 20%, rgb(255 255 255 / 0.035), transparent 70%), linear-gradient(180deg, #0e1013, #0a0b0d);
		box-shadow:
			inset 0 3px 8px rgb(0 0 0 / 0.85),
			inset 0 0 0 1px rgb(255 255 255 / 0.025),
			0 1px 0 rgb(255 255 255 / 0.035);
	}
	.sd-keycap-empty:hover {
		border-color: rgb(34 226 126 / 0.35);
		filter: none;
	}
	.sd-keycap-selected,
	.sd-keycap-selected:hover {
		border-color: #0f6b3b;
		box-shadow:
			inset 0 0 0 1px rgb(34 226 126 / 0.35),
			0 0 0 1px rgb(0 0 0 / 0.6),
			0 0 28px 2px rgb(34 226 126 / 0.42),
			0 10px 18px -6px rgb(0 0 0 / 0.85);
	}
	.sd-keycap-pressed {
		transform: translateY(2px);
		border-color: rgb(34 226 126 / 0.6);
		box-shadow:
			inset 0 0 0 1px rgb(34 226 126 / 0.4),
			0 0 22px rgb(34 226 126 / 0.45);
	}
	/* Hardware faceplate keys (sizes are pre-scale: ×≈0.59 on screen) */
	.sd-key-hw .sd-keycap,
	.sd-key-strip .sd-keycap {
		border-radius: 12px;
	}
	.sd-key-hw .sd-keycap {
		outline-width: 3px;
		outline-offset: 8px;
	}
	.sd-key-hw .sd-keycap:not(.sd-keycap-selected):not(.sd-keycap-pressed) {
		border-color: #0b0c0e;
		box-shadow:
			inset 0 0 0 1px rgb(255 255 255 / 0.06),
			inset 0 3px 0 rgb(255 255 255 / 0.07),
			inset 0 -4px 8px rgb(0 0 0 / 0.35),
			0 3px 6px rgb(0 0 0 / 0.85);
	}
	.sd-key-hw .sd-keycap-empty:not(.sd-keycap-selected):not(.sd-keycap-pressed) {
		border-color: #08090b;
		box-shadow:
			inset 0 3px 8px rgb(0 0 0 / 0.85),
			inset 0 0 0 1px rgb(255 255 255 / 0.025);
	}
	.sd-key-hw .sd-keycap:not(.sd-keycap-selected):not(.sd-keycap-pressed):hover,
	.sd-key-strip .sd-keycap:not(.sd-keycap-selected):not(.sd-keycap-pressed):hover {
		border-color: rgb(34 226 126 / 0.35);
	}
	.sd-key-hw::after {
		border-radius: 10px;
	}
	/* Side LCD strip: tiles sit flush under one glass window instead of standing proud as keycaps */
	.sd-key-strip .sd-keycap {
		outline-width: 3px;
		outline-offset: 4px;
	}
	.sd-key-strip .sd-keycap:not(.sd-keycap-selected):not(.sd-keycap-pressed) {
		border-color: #050608;
		box-shadow: none;
	}
	.sd-key-strip::after {
		display: none;
	}
	/* Specular glass sheen across the top of every key */
	.sd-key::after {
		content: "";
		position: absolute;
		left: 50%;
		top: 50%;
		width: calc(var(--sd-cap, 144px) - 4px);
		height: calc(var(--sd-cap, 144px) - 4px);
		transform: translate(-50%, -50%);
		border-radius: 21px;
		background: linear-gradient(160deg, rgb(255 255 255 / 0.11) 0%, rgb(255 255 255 / 0.03) 26%, transparent 44%);
		pointer-events: none;
		mix-blend-mode: screen;
	}
	.sd-key-shaped::after {
		display: none;
	}
	.sd-key-plus {
		position: absolute;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		color: rgb(255 255 255 / 0.09);
		pointer-events: none;
		transition: color 160ms var(--sd-ease);
	}
	.sd-key:hover .sd-key-plus {
		color: rgb(34 226 126 / 0.55);
	}
</style>
