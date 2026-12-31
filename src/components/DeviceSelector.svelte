<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { t } from "$lib/i18n";
	import { profileManager } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";

	export let devices: { [id: string]: DeviceInfo } = {};
	export let value: string;
	export let selectedProfiles: { [id: string]: Profile } = {};

	let registered: string[] = [];
	$: {
		if (!value || !devices[value]) value = Object.keys(devices).sort()[0];
		for (const [id, device] of Object.entries(devices)) {
			if (!registered.includes(id)) {
				(async () => {
					let profile: Profile = await invoke("get_selected_profile", { device: device.id });
					selectedProfiles[id] = profile;
					await invoke("set_selected_profile", { device: id, id: profile.id });
				})();
				registered.push(id);
			}
		}
	}

	export function reloadProfiles() {
		registered = [];
	}

	listen("switch_profile", async ({ payload }: { payload: { device: string; profile: string } }) => {
		if (payload.device == value) {
			$profileManager?.setProfile(payload.profile);
		} else {
			await invoke("set_selected_profile", { device: payload.device, id: payload.profile });
			selectedProfiles[payload.device] = await invoke("get_selected_profile", { device: payload.device });
		}
	});

	(async () => (devices = await invoke("get_devices")))();
	// A deck that disappears must be set up again from scratch when it comes back, exactly like a fresh
	// start (fetch its page and re-select it), otherwise a replugged deck keeps the stale page from before.
	listen("devices", ({ payload }: { payload: { [id: string]: DeviceInfo } }) => {
		if (registered.some((id) => !payload[id])) registered = registered.filter((id) => payload[id]);
		devices = payload;
	});

	// Sent by the backend shortly after a deck (re)connects: reload its page so every key is redrawn.
	listen("device_reinit", async ({ payload }: { payload: string }) => {
		if (!devices[payload]) return;
		try {
			selectedProfiles[payload] = await invoke("get_selected_profile", { device: payload });
		} catch {}
	});

	let buildInfo: string;
	(async () => (buildInfo = await invoke("get_build_info")))();
	const window = getCurrentWindow();

	$: {
		if (devices[value]) {
			const effectiveCols = Math.min(Math.max(devices[value].columns, devices[value].encoders, devices[value].touchpoints), 8);
			const effectiveRows = Math.min(devices[value].rows + Math.min(devices[value].encoders, 1) + Math.min(devices[value].touchpoints, 1), 4);
			const idealWidth = effectiveCols * 111 + 334;
			const idealHeight = effectiveRows * 111 + 382 + (buildInfo?.split("</summary>")[0]?.includes("darwin") ? 28 : 0);
			(async () => {
				const width = Math.min(idealWidth, screen.availWidth);
				const height = Math.min(idealHeight, screen.availHeight);
				await window.setMinSize(new LogicalSize(width, height));
				await window.setSize(new LogicalSize(width, height));
			})();
		}
	}

	let measure: HTMLSpanElement;
	let selectWidth = 0;
	$: if (value && measure && devices[value]) {
		measure.textContent = devices[value].name;
		selectWidth = measure.offsetWidth + 20;
	}
</script>

{#if Object.keys(devices).length > 0}
	<div class="sd-pill" title={devices[value]?.name}>
		<span class="sd-status-dot" aria-hidden="true"></span>
		<svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true" class="text-neutral-400 shrink-0">
			<rect x="1.5" y="3" width="13" height="10" rx="2.2" stroke="currentColor" stroke-width="1.2" />
			{#each [0, 1, 2] as c}
				{#each [0, 1] as r}
					<rect x={3.6 + c * 3.3} y={5.1 + r * 3.2} width="2.3" height="2.2" rx="0.5" fill="currentColor" />
				{/each}
			{/each}
		</svg>
		<div class="select-device-wrapper">
			<span bind:this={measure} class="invisible fixed whitespace-pre pointer-events-none text-[13px] font-semibold" aria-hidden="true"></span>
			<select bind:value style:width="{selectWidth}px" aria-label={$t("device_selector.device")}>
				<option value="" disabled selected>{$t("device_selector.choose_device")}</option>

				{#each Object.entries(devices).sort() as [id, device]}
					<option value={id}>{device.name}</option>
				{/each}
			</select>
		</div>
	</div>
{/if}
