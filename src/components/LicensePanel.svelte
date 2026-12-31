<script lang="ts">
	// Sim Deck 2.16.0: License button (top bar), activation popup and reminder banner.
	import Popup from "./Popup.svelte";

	import {
		type LicenseActionResult,
		type LicenseView,
		licensePanelRequest,
		licenseView,
		reminderSnoozedUntil,
		snoozeReminder,
		startLicense,
		stateLabel,
	} from "$lib/license";

	import { invoke } from "@tauri-apps/api/core";
	import { ask } from "@tauri-apps/plugin-dialog";

	export let mode: "button" | "banner" = "button";

	startLicense();

	let show = false;
	let keyInput = "";
	let busy = false;
	let result: { ok: boolean; message: string } | null = null;

	$: if ($licensePanelRequest) {
		show = true;
		if ($licensePanelRequest.key) keyInput = $licensePanelRequest.key;
		result = null;
		licensePanelRequest.set(null);
	}

	$: licensed = $licenseView?.state === "licensed" || $licenseView?.state === "licensed_offline";
	$: bannerVisible = mode === "banner" && !!$licenseView?.show_reminder && Date.now() > $reminderSnoozedUntil;

	async function activate() {
		if (!keyInput.trim() || busy) return;
		busy = true;
		result = null;
		try {
			const r = await invoke<LicenseActionResult>("license_activate", { key: keyInput });
			licenseView.set(r.view);
			result = { ok: r.ok, message: r.message };
			if (r.ok) keyInput = "";
		} catch (error) {
			result = { ok: false, message: String(error) };
		} finally {
			busy = false;
		}
	}

	async function deactivate() {
		if (busy) return;
		const yes = await ask(
			"Deactivate Sim Deck on this PC? This frees one of your two PC slots so you can use the key on another PC. You can activate this PC again later.",
			{
				title: "Deactivate Sim Deck",
				kind: "warning",
				okLabel: "Deactivate",
				cancelLabel: "Cancel",
			},
		);
		if (!yes) return;
		busy = true;
		result = null;
		try {
			const r = await invoke<LicenseActionResult>("license_deactivate");
			licenseView.set(r.view);
			result = { ok: r.ok, message: r.message };
		} finally {
			busy = false;
		}
	}

	async function recheck() {
		busy = true;
		try {
			licenseView.set(await invoke<LicenseView>("license_recheck"));
			result = null;
		} finally {
			busy = false;
		}
	}

	const when = (secs: number | null) => (secs ? new Date(secs * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }) : "never");
</script>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape") show = false;
	}}
/>

{#if mode === "button"}
	{#if $licenseView}
		{#if $licenseView.show_reminder}
			<button class="sd-activate-badge" on:click={() => (show = true)} title={$licenseView.message}>Activate</button>
		{:else}
			<button class="sd-btn-ghost" on:click={() => (show = true)} title="Sim Deck license">License</button>
		{/if}
	{/if}

	<Popup {show} label="Sim Deck license">
		<button class="sd-close mr-1 my-0.5 float-right" on:click={() => (show = false)} aria-label="Close"
			><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
				><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
			></button
		>
		<div class="mx-auto max-w-xl px-2 pt-1 pb-4">
			<h2 class="sd-heading">Sim Deck license</h2>
			<p class="mt-0.5 mb-4 text-[12px] text-neutral-500">{stateLabel($licenseView)}{$licenseView?.key_hint ? ` · key ${$licenseView.key_hint}` : ""}</p>

			<div class="sd-card p-4 mb-4">
				<p class="text-[13px] text-neutral-200">{$licenseView?.message ?? ""}</p>
				{#if $licenseView && (licensed || $licenseView.state === "problem")}
					<p class="mt-2 text-[11.5px] text-neutral-500">
						Last confirmed: {when($licenseView.last_ok_at)} · Last checked: {when($licenseView.last_checked_at)}{$licenseView.seats_max
							? ` · PCs in use: ${$licenseView.seats_used ?? "?"} of ${$licenseView.seats_max}`
							: ""}
					</p>
				{/if}
			</div>

			{#if !licensed}
				<label for="license-key" class="sd-eyebrow mb-2 px-1 block">License key</label>
				<div class="flex flex-row gap-2 mb-2">
					<input
						id="license-key"
						class="sd-field grow h-9 px-3 text-[13px] font-mono"
						placeholder="Paste your Sim Deck license key"
						autocomplete="off"
						spellcheck="false"
						bind:value={keyInput}
						on:keydown={(e) => e.key === "Enter" && activate()}
					/>
					<button class="sd-btn-primary h-9 px-4" disabled={busy || !keyInput.trim()} on:click={activate}>{busy ? "Checking…" : "Activate"}</button>
				</div>
				<p class="text-[11.5px] text-neutral-500 px-1">
					Find it on Whop: open your orders, choose <b>Sim Deck Download</b>, and copy the license key. One key works on 2 PCs.
				</p>
			{/if}

			{#if result}
				<p class="mt-3 text-[12.5px] px-1" class:text-sd-accent={result.ok} class:text-amber-300={!result.ok} role="status">{result.message}</p>
			{/if}

			{#if $licenseView?.key_hint}
				<div class="flex flex-row gap-2 mt-5">
					<button class="sd-btn h-8 px-3 text-[12.5px]" disabled={busy} on:click={recheck}>Check again</button>
					<button class="sd-btn h-8 px-3 text-[12.5px]" disabled={busy} on:click={deactivate}>Deactivate on this PC</button>
				</div>
			{/if}
			<p class="mt-5 text-[11px] text-neutral-600 px-1">Sim Deck never stops working because of the license check, even offline.</p>
		</div>
	</Popup>
{:else if bannerVisible && $licenseView}
	<div class="sd-license-banner flex flex-row items-center gap-3 px-4 py-2 text-[12.5px]" role="status">
		<span class="grow text-neutral-200">{$licenseView.message}</span>
		<button class="sd-btn-primary h-7 px-3 text-[12px]" on:click={() => licensePanelRequest.set({ key: null })}>Activate</button>
		<button class="sd-btn-ghost h-7 px-2 text-[12px]" on:click={() => $licenseView && snoozeReminder($licenseView.state)}>Later</button>
	</div>
{/if}

<style>
	.sd-activate-badge {
		display: inline-flex;
		align-items: center;
		height: 28px;
		padding: 0 12px;
		margin-right: 6px;
		border-radius: 999px;
		font-size: 12px;
		font-weight: 600;
		color: #fff3d6;
		background: linear-gradient(180deg, rgb(245 180 60 / 0.22), rgb(245 180 60 / 0.1));
		border: 1px solid rgb(245 180 60 / 0.55);
		white-space: nowrap;
	}
	.sd-activate-badge:hover {
		color: #fff;
		border-color: rgb(245 180 60 / 0.85);
	}
	.sd-license-banner {
		background: linear-gradient(90deg, rgb(34 226 126 / 0.1), rgb(34 226 126 / 0.03));
		border-bottom: 1px solid var(--sd-hairline);
	}
</style>
