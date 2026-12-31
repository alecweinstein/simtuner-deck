<script lang="ts">
	import ArrowCounterClockwise from "phosphor-svelte/lib/ArrowCounterClockwise";
	import ClockClockwise from "phosphor-svelte/lib/ClockClockwise";
	import ClockCounterClockwise from "phosphor-svelte/lib/ClockCounterClockwise";
	import Gear from "phosphor-svelte/lib/Gear";
	import Scroll from "phosphor-svelte/lib/Scroll";
	import Popup from "./Popup.svelte";
	import SimDeckMark from "./SimDeckMark.svelte";
	import SimWindows from "./SimWindows.svelte";
	import Tooltip from "./Tooltip.svelte";

	import { t } from "$lib/i18n";
	import { settings } from "$lib/settings";
	import { PRODUCT_NAME } from "$lib/singletons";
	import { formatSize, notesToPlainText } from "$lib/updateCheck";
	import { checkForUpdate, dismissedVersion, dismissUpdate, openUpdateDownload, settingsOpenRequest, updateState } from "$lib/updates";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { message } from "@tauri-apps/plugin-dialog";

	let showPopup: boolean;
	// The top-bar "Update available" badge asks Settings to open.
	$: if ($settingsOpenRequest) {
		showPopup = true;
		settingsOpenRequest.set(false);
	}
	$: if (showPopup) checkForUpdate();
	let showNotes = false;
	const checkedTime = (at: number | null) => (at ? new Date(at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) : "");
	let buildInfo: string;
	(async () => (buildInfo = await invoke("get_build_info")))();

	listen("device_brightness", ({ payload }: { payload: { action: string; value: number } }) => {
		if (!$settings) return;
		let value = $settings.brightness;
		switch (payload.action) {
			case "increase":
				value += payload.value;
				break;
			case "decrease":
				value -= payload.value;
				break;
			default:
				value = payload.value;
				break;
		}
		$settings.brightness = Math.max(0, Math.min(100, value));
	});

	// Settings rows read better without the trailing colon some translations carry.
	$: label = (key: string) => $t(key).replace(/\s*[:：]\s*$/, "");

	async function backupConfig() {
		await message($t("settings.backup_config.prompt"), { title: $t("settings.backup_config.title"), buttons: { ok: $t("dialog.ok") } });
		if (await invoke("backup_config_directory")) {
			await message($t("settings.backup_config.success.prompt"), { title: $t("settings.backup_config.success.title"), buttons: { ok: $t("dialog.ok") } });
		}
	}

	async function restoreConfig() {
		await message($t("settings.restore_config.prompt"), { title: $t("settings.restore_config.title"), buttons: { ok: $t("dialog.ok") } });
		await invoke("restore_config_directory");
	}

	// Reset to defaults: a backup zip is always written to golfdeck-backups first, then Sim Deck restarts.
	let showReset = false;
	let resetScope: "pages" | "factory" = "pages";
	let resetting = false;
	async function resetToDefaults() {
		resetting = true;
		try {
			await invoke("reset_to_defaults", { scope: resetScope });
		} catch (error) {
			resetting = false;
			await message($t("settings.reset_defaults.failed", { error: String(error) }), {
				title: $t("settings.reset_defaults.title"),
				kind: "error",
				buttons: { ok: $t("dialog.ok") },
			});
		}
	}
</script>

<button class="sd-btn-ghost" on:click={() => (showPopup = true)}>
	<svg class="text-neutral-400" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"
		><path
			d="M6.9 1.8h2.2l.4 1.7 1.2.7 1.7-.5 1.1 1.9-1.3 1.2v1.4l1.3 1.2-1.1 1.9-1.7-.5-1.2.7-.4 1.7H6.9l-.4-1.7-1.2-.7-1.7.5-1.1-1.9 1.3-1.2V7.3L2.5 6.1l1.1-1.9 1.7.5 1.2-.7.4-1.7Z"
			stroke="currentColor"
			stroke-width="1.15"
			stroke-linejoin="round"
		/><circle cx="8" cy="8" r="2" stroke="currentColor" stroke-width="1.15" /></svg
	>
	{$t("settings.button")}
</button>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape") showPopup = false;
	}}
/>

<Popup show={showPopup} label={$t("settings.button")}>
	<svelte:fragment slot="header">
		<button class="sd-close mr-1 my-0.5 float-right" on:click={() => (showPopup = false)} aria-label={$t("settings.close")}
			><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
				><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
			></button
		>
		<div class="flex flex-row items-center gap-3 mx-auto max-w-3xl px-3 mt-0.5 mb-4">
			<SimDeckMark size={34} />
			<div>
				<h2 class="sd-heading">{$t("settings.button")}</h2>
				<p class="mt-0.5 text-[12px] text-neutral-500">{PRODUCT_NAME}{$settings?.version ? ` · v${$settings.version}` : ""}</p>
			</div>
		</div>
	</svelte:fragment>

	{#if $settings}
		<div class="mx-auto max-w-3xl px-2 pb-2">
			<p class="sd-eyebrow mb-2 px-1">{$t("updates.title")}</p>
			<div class="sd-card mb-5 p-4 flex flex-col gap-3" class:sd-update-ready={$updateState.available}>
				<div class="flex flex-row items-center gap-3">
					<div class="min-w-0">
						{#if $updateState.available}
							<h3 class="text-[13px] font-semibold text-neutral-100">{$t("updates.available", { version: $updateState.latest })}</h3>
							<p class="mt-0.5 text-xs text-neutral-400">
								{$t("updates.available.detail", { current: $updateState.current })}{formatSize($updateState.size) ? ` · ${formatSize($updateState.size)}` : ""}
							</p>
						{:else if $updateState.checking && !$updateState.checkedAt}
							<h3 class="text-[13px] font-semibold text-neutral-100">{$t("updates.checking")}</h3>
						{:else if $updateState.failed && !$updateState.latest}
							<h3 class="text-[13px] font-semibold text-neutral-100">{$t("updates.failed")}</h3>
							<p class="mt-0.5 text-xs text-neutral-500">{$t("updates.failed.detail")}</p>
						{:else}
							<h3 class="text-[13px] font-semibold text-neutral-100">{$t("updates.up_to_date", { version: $updateState.current || $settings.version })}</h3>
						{/if}
						{#if $updateState.checkedAt}
							<p class="mt-0.5 text-[11px] text-neutral-500">{$t("updates.last_checked", { time: checkedTime($updateState.checkedAt) })}</p>
						{/if}
					</div>
					<div class="flex flex-row gap-2 ml-auto shrink-0">
						{#if $updateState.available}
							{#if $dismissedVersion != $updateState.latest}
								<button class="sd-btn" on:click={dismissUpdate}>{$t("updates.later")}</button>
							{/if}
							<button class="sd-btn sd-btn-accent" on:click={openUpdateDownload}>{$t("updates.download")}</button>
						{:else}
							<button class="sd-btn" on:click={() => checkForUpdate(true)} disabled={$updateState.checking}>
								{$updateState.checking ? $t("updates.checking") : $t("updates.check_now")}
							</button>
						{/if}
					</div>
				</div>
				{#if $updateState.available}
					<p class="text-xs text-neutral-500">{$t("updates.install_hint")}</p>
					{#if $updateState.notes}
						<button
							class="self-start text-xs text-neutral-300 underline decoration-white/20 underline-offset-2"
							on:click={() => (showNotes = !showNotes)}
							aria-expanded={showNotes}
						>
							{showNotes ? $t("updates.hide_notes") : $t("updates.show_notes")}
						</button>
						{#if showNotes}
							<pre class="sd-update-notes">{notesToPlainText($updateState.notes)}</pre>
						{/if}
					{/if}
				{/if}
			</div>

			<p class="sd-eyebrow mb-2 px-1">{$t("device_selector.device")}</p>
			<div class="sd-card divide-y divide-white/[0.05]! mb-5">
				<div class="sd-row">
					<label for="settings-language" class="sd-row-label">{label("settings.language")}</label>
					<Tooltip>
						{$t("settings.language.tooltip", { PRODUCT_NAME })}
					</Tooltip>
					<div class="select-wrapper ml-auto">
						<select bind:value={$settings.language} class="w-auto pr-10!" id="settings-language">
							<option value="de">Deutsch</option>
							<option value="en">English</option>
							<option value="es">Español</option>
							<option value="fr">Français</option>
							<option value="pt_BR">Português (Brasil)</option>
							<option value="sv">Svenska</option>
							<option value="uk">Українська</option>
							<option value="zh_CN">中文</option>
							<option value="ja">日本語</option>
							<option value="ko">한국어</option>
						</select>
					</div>
				</div>

				<div class="sd-row">
					<label for="settings-brightness" class="sd-row-label">{label("settings.brightness")}</label>
					<div class="flex flex-row items-center gap-3 ml-auto">
						<input
							type="range"
							min="0"
							max="100"
							bind:value={$settings.brightness}
							id="settings-brightness"
							class="w-52"
							style={`--sd-fill: ${$settings.brightness}%;`}
						/>
						<span class="w-10 text-right text-[12px] font-semibold text-neutral-300 tabular-nums">{$settings.brightness}%</span>
					</div>
				</div>

				<div class="sd-row">
					<label for="settings-rotation" class="sd-row-label">{label("settings.rotation")}</label>
					<div class="flex flex-row items-center gap-3 ml-auto">
						<input
							type="range"
							min="0"
							max="270"
							step="90"
							bind:value={$settings.rotation}
							id="settings-rotation"
							class="w-52"
							style={`--sd-fill: ${($settings.rotation / 270) * 100}%;`}
						/>
						<span class="w-10 text-right text-[12px] font-semibold text-neutral-300 tabular-nums">{$settings.rotation}°</span>
					</div>
				</div>

				<div class="sd-row">
					<label for="settings-sleep_timeout_minutes" class="sd-row-label">{label("settings.sleep_timeout_minutes")}</label>
					<Tooltip>{$t("settings.sleep_timeout_minutes.tooltip")}</Tooltip>
					<div class="flex flex-row items-center gap-2 ml-auto">
						<input
							type="number"
							min="0"
							bind:value={$settings.sleep_timeout_minutes}
							class="sd-field w-16 h-8 px-2 text-[13px] text-right"
							id="settings-sleep_timeout_minutes"
						/>
						<span class="text-[12.5px] text-neutral-500">{$t("settings.sleep_timeout_minutes.minutes")}</span>
					</div>
				</div>

				<div class="sd-row">
					<label for="settings-sleep_when_computer_locked" class="sd-row-label">{label("settings.sleep_when_computer_locked")}</label>
					<Tooltip>{$t("settings.sleep_when_computer_locked.tooltip")}</Tooltip>
					<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.sleep_when_computer_locked} id="settings-sleep_when_computer_locked" />
				</div>
			</div>

			<SimWindows />

			<p class="sd-eyebrow mb-2 px-1">{PRODUCT_NAME}</p>
			<div class="sd-card divide-y divide-white/[0.05]! mb-5">
				<div class="sd-row">
					<label for="settings-background" class="sd-row-label">{label("settings.background")}</label>
					<Tooltip>{$t("settings.background.tooltip", { PRODUCT_NAME })}</Tooltip>
					<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.background} id="settings-background" />
				</div>

				<div class="sd-row">
					<label for="settings-autolaunch" class="sd-row-label">{label("settings.autolaunch")}</label>
					<Tooltip>
						{$t("settings.autolaunch.tooltip.1", { PRODUCT_NAME })}
						{#if buildInfo?.split("</summary>")[0]?.includes("linux")}
							<br />
							{$t("settings.autolaunch.tooltip.2", { PRODUCT_NAME })}
						{/if}
					</Tooltip>
					<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.autolaunch} id="settings-autolaunch" />
				</div>

				{#if !buildInfo?.split("</summary>")[0]?.includes("windows")}
					<div class="sd-row">
						<label for="settings-separatewine" class="sd-row-label">{label("settings.separatewine")}</label>
						<Tooltip>
							{$t("settings.separatewine.tooltip", { PRODUCT_NAME })}
						</Tooltip>
						<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.separatewine} id="settings-separatewine" />
					</div>
				{/if}

				<div class="sd-row">
					<label for="settings-developer" class="sd-row-label">{label("settings.developer")}</label>
					<Tooltip>
						{$t("settings.developer.tooltip")}
					</Tooltip>
					<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.developer} id="settings-developer" />
				</div>

				<div class="sd-row">
					<label for="settings-disableelgato" class="sd-row-label">{label("settings.disableelgato")}</label>
					<Tooltip>{$t("settings.disableelgato.tooltip")}</Tooltip>
					<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.disableelgato} id="settings-disableelgato" />
				</div>
			</div>

			<div class="flex flex-row flex-wrap gap-2 mb-4">
				<button class="sd-btn" on:click={() => backupConfig()}>
					<ClockCounterClockwise size="15" class="text-neutral-400" />
					{$t("settings.backup_config.button")}
				</button>
				<button class="sd-btn" on:click={() => restoreConfig()}>
					<ClockClockwise size="15" class="text-neutral-400" />
					{$t("settings.restore_config.button")}
				</button>
				<button class="sd-btn" on:click={() => (showReset = !showReset)} aria-expanded={showReset}>
					<ArrowCounterClockwise size="15" class="text-neutral-400" />
					{$t("settings.reset_defaults.button")}
				</button>
				<button class="sd-btn" on:click={() => invoke("open_config_directory")}>
					<Gear size="15" class="text-neutral-400" />
					{$t("settings.open_config")}
				</button>
				<button class="sd-btn" on:click={() => invoke("open_log_directory")}>
					<Scroll size="15" class="text-neutral-400" />
					{$t("settings.open_logs")}
				</button>
			</div>

			{#if showReset}
				<div class="sd-card mb-4 p-4 flex flex-col gap-3" role="group" aria-labelledby="reset-defaults-title">
					<div>
						<h3 id="reset-defaults-title" class="text-[13px] font-semibold text-neutral-100">{$t("settings.reset_defaults.title")}</h3>
						<p class="mt-1 text-xs text-neutral-400">{$t("settings.reset_defaults.prompt")}</p>
					</div>
					<label class="flex flex-row items-start gap-2 cursor-pointer">
						<input type="radio" class="mt-0.5" name="reset-scope" value="pages" bind:group={resetScope} disabled={resetting} />
						<span>
							<span class="block text-[13px] text-neutral-200">{$t("settings.reset_defaults.pages")}</span>
							<span class="block text-xs text-neutral-500">{$t("settings.reset_defaults.pages.detail")}</span>
						</span>
					</label>
					<label class="flex flex-row items-start gap-2 cursor-pointer">
						<input type="radio" class="mt-0.5" name="reset-scope" value="factory" bind:group={resetScope} disabled={resetting} />
						<span>
							<span class="block text-[13px] text-neutral-200">{$t("settings.reset_defaults.factory")}</span>
							<span class="block text-xs text-neutral-500">{$t("settings.reset_defaults.factory.detail")}</span>
						</span>
					</label>
					<p class="text-xs text-neutral-500">{$t("settings.reset_defaults.backup_note")}</p>
					<div class="flex flex-row gap-2 justify-end">
						<button class="sd-btn" on:click={() => (showReset = false)} disabled={resetting}>{$t("settings.reset_defaults.cancel")}</button>
						<button class="sd-btn sd-btn-danger" on:click={resetToDefaults} disabled={resetting}>
							{resetting
								? $t("settings.reset_defaults.working")
								: resetScope == "factory"
									? $t("settings.reset_defaults.confirm_factory")
									: $t("settings.reset_defaults.confirm_pages")}
						</button>
					</div>
				</div>
			{/if}

			<span class="sd-build-info block px-1 text-xs text-neutral-500">
				{@html buildInfo}
			</span>
		</div>
	{/if}

	<svelte:fragment slot="footer">
		<p class="mt-4 pt-3 px-2 text-[11.5px] text-neutral-500 border-t border-white/[0.06]">
			Sim Deck is based on OpenDeck by nekename (GPL-3.0-or-later), modified by Sim Tuner, 2026-11-16. Source:
			<button
				class="underline decoration-white/20 underline-offset-2 hover:text-neutral-300"
				on:click={() => invoke("open_url", { url: "https://github.com/alecweinstein/simtuner-deck" })}>https://github.com/alecweinstein/simtuner-deck</button
			>
		</p>
	</svelte:fragment>
</Popup>

<style>
	.sd-btn-danger {
		color: #fecaca;
		background: linear-gradient(180deg, #4a1d1d, #3a1616);
		border-color: rgb(248 113 113 / 0.45);
	}
	.sd-btn-danger:hover {
		color: #fff;
		background: linear-gradient(180deg, #5c2222, #461a1a);
		border-color: rgb(248 113 113 / 0.7);
	}
	.sd-btn-accent {
		color: #04140b;
		background: linear-gradient(180deg, #3cf094, #22e27e);
		border-color: rgb(34 226 126 / 0.9);
		font-weight: 600;
	}
	.sd-btn-accent:hover {
		background: linear-gradient(180deg, #5af5a6, #2ee889);
	}
	.sd-update-ready {
		border-color: rgb(34 226 126 / 0.45);
		box-shadow:
			0 0 0 1px rgb(34 226 126 / 0.12),
			0 0 18px rgb(34 226 126 / 0.08);
	}
	.sd-update-notes {
		max-height: 220px;
		overflow: auto;
		white-space: pre-wrap;
		font-family: inherit;
		font-size: 12px;
		line-height: 1.5;
		color: rgb(212 212 212);
		background: rgb(0 0 0 / 0.25);
		border: 1px solid rgb(255 255 255 / 0.06);
		border-radius: 8px;
		padding: 10px 12px;
	}
	.sd-btn:disabled {
		opacity: 0.55;
		pointer-events: none;
	}
	.sd-row {
		display: flex;
		flex-direction: row;
		align-items: center;
		gap: 8px;
		min-height: 52px;
		padding: 8px 16px;
	}
	.sd-row-label {
		font-size: 13px;
		font-weight: 500;
		color: var(--color-neutral-200);
	}
	.sd-build-info :global(summary) {
		cursor: pointer;
	}
</style>
