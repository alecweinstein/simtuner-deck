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
	import { message, open as openDialog } from "@tauri-apps/plugin-dialog";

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

	// Settings → Idle: the offered timeouts (minutes, 0 = Off).
	const idleTimeouts = [0, 1, 5, 10, 30, 60];
	$: idleTimeoutLabel = (minutes: number) =>
		minutes == 0 ? $t("settings.idle.after.off") : minutes == 1 ? $t("settings.idle.after.one_minute") : $t("settings.idle.after.minutes", { minutes });

	// Settings → Idle → Photo slideshow.
	const photoHolds = [10, 30, 60, 300];
	$: photoHoldLabel = (seconds: number) =>
		seconds == 60
			? $t("settings.idle.photos.one_minute")
			: seconds >= 120
				? $t("settings.idle.photos.minutes", { minutes: Math.round(seconds / 60) })
				: $t("settings.idle.photos.seconds", { seconds });
	type IdlePhoto = { id: string; name: string; thumbnail: string };
	let idlePhotos: IdlePhoto[] = [];
	let idlePhotoErrors: string[] = [];
	let addingPhotos = false;
	const loadIdlePhotos = async () => (idlePhotos = await invoke("idle_photos_list"));
	$: if (showPopup && $settings?.idle_mode == "photos") loadIdlePhotos();
	async function addIdlePhotos() {
		const picked = await openDialog({
			multiple: true,
			title: $t("settings.idle.photos.add"),
			filters: [{ name: $t("settings.idle.photos.filter"), extensions: ["jpg", "jpeg", "png", "webp", "heic", "heif"] }],
		});
		if (!picked) return;
		addingPhotos = true;
		try {
			const report: { added: number; errors: string[] } = await invoke("idle_photos_add", { paths: Array.isArray(picked) ? picked : [picked] });
			idlePhotoErrors = report.errors;
		} finally {
			addingPhotos = false;
		}
		await loadIdlePhotos();
	}
	async function removeIdlePhoto(id: string) {
		await invoke("idle_photos_remove", { id });
		await loadIdlePhotos();
	}
	// Gallery order: drag a photo onto another one, or use the arrow buttons.
	let draggingPhoto: string | null = null;
	let dragOverPhoto: string | null = null;
	async function saveIdlePhotoOrder(next: IdlePhoto[]) {
		idlePhotos = next;
		await invoke("idle_photos_reorder", { ids: next.map((photo) => photo.id) });
	}
	function movePhoto(id: string, to: number) {
		const from = idlePhotos.findIndex((photo) => photo.id == id);
		if (from < 0 || to < 0 || to >= idlePhotos.length || to == from) return;
		const next = [...idlePhotos];
		const [moved] = next.splice(from, 1);
		next.splice(to, 0, moved);
		saveIdlePhotoOrder(next);
	}
	function dropPhoto(event: DragEvent, targetId: string) {
		event.preventDefault();
		const id = draggingPhoto;
		draggingPhoto = dragOverPhoto = null;
		if (!id || id == targetId) return;
		movePhoto(
			id,
			idlePhotos.findIndex((photo) => photo.id == targetId),
		);
	}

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
			</div>

			<p class="sd-eyebrow mb-2 px-1">{$t("settings.idle.section")}</p>
			<div class="sd-card divide-y divide-white/[0.05]! mb-5">
				<div class="sd-row">
					<label for="settings-sleep_timeout_minutes" class="sd-row-label">{label("settings.idle.after")}</label>
					<Tooltip>{$t("settings.idle.after.tooltip")}</Tooltip>
					<div class="select-wrapper ml-auto">
						<select bind:value={$settings.sleep_timeout_minutes} class="w-auto pr-10!" id="settings-sleep_timeout_minutes">
							{#each idleTimeouts.includes($settings.sleep_timeout_minutes) ? idleTimeouts : [...idleTimeouts, $settings.sleep_timeout_minutes] as minutes}
								<option value={minutes}>{idleTimeoutLabel(minutes)}</option>
							{/each}
						</select>
					</div>
				</div>

				<div class="sd-row">
					<label for="settings-idle_mode" class="sd-row-label">{label("settings.idle.mode")}</label>
					<Tooltip>{$t("settings.idle.mode.tooltip")}</Tooltip>
					<div class="select-wrapper ml-auto">
						<select bind:value={$settings.idle_mode} class="w-auto pr-10!" id="settings-idle_mode" disabled={$settings.sleep_timeout_minutes == 0}>
							<option value="sleep">{$t("settings.idle.mode.sleep")}</option>
							<option value="screensaver">{$t("settings.idle.mode.screensaver")}</option>
							<option value="photos">{$t("settings.idle.mode.photos")}</option>
						</select>
					</div>
				</div>

				{#if $settings.idle_mode == "photos"}
					<div class="sd-row" style="flex-direction: column; align-items: stretch; gap: 0.5rem;">
						<div class="flex flex-row items-center gap-2">
							<span class="sd-row-label">{label("settings.idle.photos")}</span>
							<Tooltip>{$t("settings.idle.photos.tooltip")}</Tooltip>
							<button class="sd-btn ml-auto" on:click={addIdlePhotos} disabled={addingPhotos}>
								{addingPhotos ? $t("settings.idle.photos.adding") : $t("settings.idle.photos.add")}
							</button>
						</div>
						{#if idlePhotos.length == 0}
							<p class="text-xs text-neutral-500">{$t("settings.idle.photos.empty")}</p>
						{:else}
							<p class="text-xs text-neutral-500">{$t("settings.idle.photos.order_hint")}</p>
							<div class="grid gap-3" style="grid-template-columns: repeat(auto-fill, minmax(116px, 1fr));" role="list" data-testid="idle-photo-gallery">
								{#each idlePhotos as photo, index (photo.id)}
									<div
										role="listitem"
										class="idle-photo relative rounded-lg overflow-hidden border bg-black/40 {dragOverPhoto == photo.id && draggingPhoto != photo.id
											? 'border-emerald-400'
											: 'border-white/10'} {draggingPhoto == photo.id ? 'opacity-40' : ''}"
										draggable="true"
										title={photo.name}
										on:dragstart={(event) => {
											draggingPhoto = photo.id;
											event.dataTransfer?.setData("text/plain", photo.id);
											if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
										}}
										on:dragover={(event) => {
											event.preventDefault();
											dragOverPhoto = photo.id;
										}}
										on:dragleave={() => (dragOverPhoto = dragOverPhoto == photo.id ? null : dragOverPhoto)}
										on:drop={(event) => dropPhoto(event, photo.id)}
										on:dragend={() => (draggingPhoto = dragOverPhoto = null)}
									>
										<img src={photo.thumbnail} alt={photo.name} class="w-full aspect-square object-cover cursor-grab" draggable="false" />
										<span
											class="absolute top-1 left-1 min-w-5 h-5 px-1 rounded-full bg-black/70 text-[11px] leading-5 text-center text-neutral-200 tabular-nums"
											>{index + 1}</span
										>
										<button
											class="absolute top-1 right-1 w-6 h-6 rounded-full bg-black/70 text-white text-[14px] leading-6 text-center hover:bg-red-600/80"
											aria-label={$t("settings.idle.photos.remove", { name: photo.name })}
											title={$t("settings.idle.photos.remove", { name: photo.name })}
											on:click={() => removeIdlePhoto(photo.id)}>×</button
										>
										<div class="absolute bottom-1 inset-x-1 flex flex-row justify-between">
											<button
												class="w-6 h-6 rounded-full bg-black/70 text-white text-[13px] leading-6 text-center disabled:opacity-30"
												aria-label={$t("settings.idle.photos.earlier", { name: photo.name })}
												title={$t("settings.idle.photos.earlier", { name: photo.name })}
												disabled={index == 0}
												on:click={() => movePhoto(photo.id, index - 1)}>‹</button
											>
											<button
												class="w-6 h-6 rounded-full bg-black/70 text-white text-[13px] leading-6 text-center disabled:opacity-30"
												aria-label={$t("settings.idle.photos.later", { name: photo.name })}
												title={$t("settings.idle.photos.later", { name: photo.name })}
												disabled={index == idlePhotos.length - 1}
												on:click={() => movePhoto(photo.id, index + 1)}>›</button
											>
										</div>
									</div>
								{/each}
							</div>
						{/if}
						{#each idlePhotoErrors as error}
							<p class="text-xs text-amber-400">{error}</p>
						{/each}
					</div>

					<div class="sd-row">
						<label for="settings-idle_photo_seconds" class="sd-row-label">{label("settings.idle.photos.hold")}</label>
						<div class="select-wrapper ml-auto">
							<select bind:value={$settings.idle_photo_seconds} class="w-auto pr-10!" id="settings-idle_photo_seconds">
								{#each photoHolds.includes($settings.idle_photo_seconds) ? photoHolds : [...photoHolds, $settings.idle_photo_seconds] as seconds}
									<option value={seconds}>{photoHoldLabel(seconds)}</option>
								{/each}
							</select>
						</div>
					</div>

					<div class="sd-row">
						<label for="settings-idle_photo_fit" class="sd-row-label">{label("settings.idle.photos.fit")}</label>
						<Tooltip>{$t("settings.idle.photos.fit.tooltip")}</Tooltip>
						<div class="select-wrapper ml-auto">
							<select bind:value={$settings.idle_photo_fit} class="w-auto pr-10!" id="settings-idle_photo_fit">
								<option value="fill">{$t("settings.idle.photos.fit.fill")}</option>
								<option value="fit">{$t("settings.idle.photos.fit.fit")}</option>
							</select>
						</div>
					</div>

					<div class="sd-row">
						<label for="settings-idle_photo_shuffle" class="sd-row-label">{label("settings.idle.photos.shuffle")}</label>
						<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.idle_photo_shuffle} id="settings-idle_photo_shuffle" />
					</div>
				{/if}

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
