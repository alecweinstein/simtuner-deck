<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { initPortBase } from "$lib/ports";
	import { inspectedParentAction } from "$lib/propertyInspector";
	import { actionList, deviceSelector, profileManager } from "$lib/singletons";

	import ActionList from "../components/ActionList.svelte";
	import DeviceSelector from "../components/DeviceSelector.svelte";
	import DeviceTest from "../components/DeviceTest.svelte";
	import DeviceView from "../components/DeviceView.svelte";
	import LaunchTip from "../components/LaunchTip.svelte";
	import LicensePanel from "../components/LicensePanel.svelte";
	import Toasts from "../components/Toasts.svelte";
	import NoDevicesDetected from "../components/NoDevicesDetected.svelte";
	import ParentActionView from "../components/ParentActionView.svelte";
	import PluginManager from "../components/PluginManager.svelte";
	import ProfileManager from "../components/ProfileManager.svelte";
	import PropertyInspectorView from "../components/PropertyInspectorView.svelte";
	import SettingsView from "../components/SettingsView.svelte";
	import SimDeckMark from "../components/SimDeckMark.svelte";
	import UpdateBadge from "../components/UpdateBadge.svelte";

	import { settings } from "$lib/settings";
	import { PRODUCT_NAME, deviceTestOpen } from "$lib/singletons";

	let devices: { [id: string]: DeviceInfo } = {};
	let selectedDevice: string;
	let selectedProfiles: { [id: string]: Profile } = {};

	initPortBase();
</script>

<svelte:window on:dragover={(event) => event.preventDefault()} on:drop={(event) => event.preventDefault()} />

<div class="sd-app flex flex-row h-screen">
	<div class="sd-stage flex flex-col grow min-w-0">
		<nav class="sd-topbar flex flex-row justify-between items-center gap-2.5 h-12 shrink-0 pl-3 pr-2" class:hidden={$inspectedParentAction}>
			<div class="flex flex-row items-center gap-2.5 min-w-0">
				<div class="flex flex-row items-center gap-2 pr-0.5 select-none" aria-label={PRODUCT_NAME}>
					<SimDeckMark size={24} />
					<div class="flex flex-col leading-none">
						<span class="text-[14px] font-semibold tracking-[-0.01em] text-neutral-50">Sim <span class="text-sd-accent">Deck</span></span>
						{#if $settings?.version}
							<span class="mt-0.5 text-[10px] font-medium tracking-[0.06em] text-neutral-500 tabular-nums">v{$settings.version}</span>
						{/if}
					</div>
				</div>
				<div class="w-px h-5 bg-white/[0.08]" aria-hidden="true"></div>
				<DeviceSelector bind:devices bind:value={selectedDevice} bind:selectedProfiles bind:this={$deviceSelector} />
				{#key selectedDevice}
					{#if selectedDevice && devices[selectedDevice]}
						<ProfileManager bind:device={devices[selectedDevice]} bind:profile={selectedProfiles[selectedDevice]} bind:this={$profileManager} />
					{/if}
				{/key}
			</div>

			<div class="flex flex-row items-center gap-0.5" class:mr-2={Object.keys(devices).length > 0}>
				<UpdateBadge />
				<LicensePanel mode="button" />
				<button class="sd-btn-ghost" on:click={() => ($deviceTestOpen = true)} title="Check a deck before it ships">Device Test</button>
				<PluginManager />
				<SettingsView />
			</div>
		</nav>

		{#if Object.keys(devices).length > 0 && selectedProfiles}
			{#if $inspectedParentAction}
				<ParentActionView bind:profile={selectedProfiles[selectedDevice]} />
			{/if}

			{#each Object.entries(devices) as [id, device]}
				{#if device && selectedProfiles[id]}
					<DeviceView bind:device bind:profile={selectedProfiles[id]} bind:selectedDevice />
				{/if}
			{/each}

			{#if selectedProfiles[selectedDevice]}
				<PropertyInspectorView bind:device={devices[selectedDevice]} bind:profile={selectedProfiles[selectedDevice]} />
			{/if}
		{:else}
			<NoDevicesDetected />
		{/if}
	</div>

	<ActionList bind:this={$actionList} />
</div>

<DeviceTest />
<Toasts />
<LaunchTip />
<LicensePanel mode="gate" />

<style>
	.sd-app {
		background: var(--sd-bg);
	}
	/* Studio backdrop: soft overhead key light falling on a matte charcoal desk */
	.sd-stage {
		background:
			radial-gradient(1100px 520px at 50% 34%, rgb(34 226 126 / 0.045), transparent 62%),
			radial-gradient(900px 600px at 50% 30%, rgb(255 255 255 / 0.035), transparent 70%), linear-gradient(180deg, #0c0d10 0%, #0a0b0d 55%, #08090b 100%);
	}
	.sd-topbar {
		background: linear-gradient(180deg, rgb(255 255 255 / 0.025), rgb(255 255 255 / 0));
		border-bottom: 1px solid var(--sd-hairline);
		box-shadow: 0 1px 0 rgb(0 0 0 / 0.4);
	}
</style>
