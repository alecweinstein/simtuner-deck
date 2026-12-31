<script lang="ts">
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import Browsers from "phosphor-svelte/lib/Browsers";
	import Copy from "phosphor-svelte/lib/Copy";
	import FloppyDisk from "phosphor-svelte/lib/FloppyDisk";
	import Pencil from "phosphor-svelte/lib/Pencil";
	import Trash from "phosphor-svelte/lib/Trash";
	import Popup from "./Popup.svelte";

	import { t } from "$lib/i18n";
	import { inspectedInstance } from "$lib/propertyInspector";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { onDestroy } from "svelte";
	import { message } from "@tauri-apps/plugin-dialog";

	let folders: { [name: string]: string[] } = {};
	let value: string;
	async function getProfiles(device: DeviceInfo) {
		let profiles: string[] = await invoke("get_profiles", { device: device.id });
		folders = {};
		for (const id of profiles) {
			let folder = id.includes("/") ? id.split("/")[0] : "";
			if (folders[folder]) folders[folder].push(id);
			else folders[folder] = [id];
		}
		profile = await invoke("get_selected_profile", { device: device.id });
		value = profile.id;
		oldValue = value;
	}

	export let device: DeviceInfo;
	getProfiles(device);

	export let profile: Profile;
	let switchSeq = 0;
	export async function setProfile(id: string) {
		if (!device || !id) return;
		if (value != id) {
			value = id;
			return;
		}
		const seq = ++switchSeq;
		await invoke("set_selected_profile", { device: device.id, id });
		const selected: Profile = await invoke("get_selected_profile", { device: device.id });
		if (seq != switchSeq) return;
		profile = selected;

		let folder = id.includes("/") ? id.split("/")[0] : "";
		if (folders[folder]) {
			if (!folders[folder].includes(id)) folders[folder].push(id);
		} else folders[folder] = [id];
		folders = folders;

		$inspectedInstance = null;
	}

	const unlistenRerender = listen("rerender_images", async () => {
		try {
			profile = await invoke("get_selected_profile", { device: device.id });
		} catch {}
	});
	onDestroy(async () => (await unlistenRerender)());

	async function deleteProfile(id: string) {
		for (const devices of Object.values(applicationProfiles)) {
			if (devices[device.id] == id) {
				delete devices[device.id];
				applicationProfiles = applicationProfiles;
			}
		}
		await invoke("delete_profile", { device: device.id, profile: id });
		let folder = id.includes("/") ? id.split("/")[0] : "";
		folders[folder].splice(folders[folder].indexOf(id), 1);
		folders = folders;
	}

	let renamingProfile: string | null = null;
	let renameInput: HTMLInputElement;
	let newId: string = "";

	async function saveRenamedProfile(oldId: string) {
		if (!renameInput.checkValidity() || !newId) return;
		if (newId == oldId) {
			renamingProfile = null;
			return;
		}

		// Check if a profile with the new ID already exists
		const allProfiles = Object.values(folders).flat();
		if (allProfiles.includes(newId)) {
			message($t("profile_manager.rename.exists", { id: newId }), { title: $t("profile_manager.rename.failed"), buttons: { ok: $t("dialog.ok") } });
			return;
		}

		try {
			await invoke("rename_profile", { device: device.id, oldId, newId, retain: false });
		} catch (error: any) {
			message(error, { title: $t("profile_manager.rename.failed"), buttons: { ok: $t("dialog.ok") } });
			console.error(error);
		}

		// Update application profile mappings
		for (const devices of Object.values(applicationProfiles)) {
			if (devices[device.id] == oldId) devices[device.id] = newId;
		}
		applicationProfiles = applicationProfiles;

		// Update folders structure
		const oldFolder = oldId.includes("/") ? oldId.split("/")[0] : "";
		const newFolder = newId.includes("/") ? newId.split("/")[0] : "";

		// Remove from old folder
		if (folders[oldFolder]) {
			const index = folders[oldFolder].indexOf(oldId);
			if (index != -1) {
				folders[oldFolder].splice(index, 1);
				if (folders[oldFolder].length == 0 && oldFolder != "") delete folders[oldFolder];
			}
		}

		// Add to new folder
		if (folders[newFolder]) folders[newFolder].push(newId);
		else folders[newFolder] = [newId];

		folders = folders;
		renamingProfile = null;
	}
	$: if (renameInput) renameInput.focus();

	async function duplicateProfile(id: string) {
		let newId = id + $t("profile_manager.duplicate.suffix");

		// Check if a profile with the new ID already exists
		const allProfiles = Object.values(folders).flat();
		let counter = 1;
		while (allProfiles.includes(newId)) {
			counter++;
			newId = `${id}${$t("profile_manager.duplicate.suffix")} ${counter}`;
		}

		await invoke("rename_profile", { device: device.id, oldId: id, newId, retain: true });
		await getProfiles(device);
	}

	let oldValue: string;
	$: {
		if (value == "opendeck_edit_profiles") {
			if (oldValue) showPopup = true;
			value = oldValue;
		} else if (value && value != oldValue && (!profile || profile.id != value)) {
			setProfile(value);
			oldValue = value;
		}
	}

	let showPopup: boolean = false;
	let nameInput: HTMLInputElement;

	let showApplicationManager: boolean = false;
	let applications: string[];
	let applicationProfiles: { [appName: string]: { [device: string]: string } };
	(async () => {
		applications = await invoke("get_applications");
		applicationProfiles = await invoke("get_application_profiles");
	})();
	listen("applications", ({ payload }: { payload: string[] }) => (applications = payload));
	let applicationsAddAppName: string = "opendeck_select_application";
	let applicationsAddProfile: string = "opendeck_select_profile";
	$: {
		if (applicationsAddAppName != "opendeck_select_application" && applicationsAddProfile != "opendeck_select_profile") {
			applicationProfiles[applicationsAddAppName] ||= {};
			applicationProfiles[applicationsAddAppName][device.id] = applicationsAddProfile;
			applicationsAddAppName = "opendeck_select_application";
			applicationsAddProfile = "opendeck_select_profile";
		}
	}
	$: {
		if (applicationProfiles) {
			applicationProfiles = Object.fromEntries(
				Object.entries(applicationProfiles).filter(([_, devices]) => Object.values(devices).filter((v) => v).length != 0),
			);
			invoke("set_application_profiles", { value: applicationProfiles });
		}
	}

	let measure: HTMLSpanElement;
	let selectWidth = 0;
	$: if (value && measure) {
		measure.textContent = value.includes("/") ? value.split("/")[1] : value;
		selectWidth = measure.offsetWidth + 18;
	}
</script>

<div class="sd-pill">
	<svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true" class="text-neutral-400 shrink-0">
		<path d="M2.5 5.2 8 2.5l5.5 2.7L8 7.9 2.5 5.2Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" />
		<path d="M2.5 8 8 10.7 13.5 8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" />
		<path d="M2.5 10.8 8 13.5l5.5-2.7" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" opacity="0.6" />
	</svg>
	<div class="select-profile-wrapper">
		<span bind:this={measure} class="invisible fixed whitespace-pre pointer-events-none text-[13px] font-medium" aria-hidden="true"></span>
		<select bind:value style:width="{selectWidth}px" aria-label={$t("profile_manager.label")}>
			{#each Object.entries(folders).sort() as [id, profiles]}
				{#if id && profiles.length}
					<optgroup label={id}>
						{#each profiles.sort() as profile}
							<option value={profile}>{profile.split("/")[1]}</option>
						{/each}
					</optgroup>
				{:else}
					{#each profiles.sort() as profile}
						<option value={profile}>{profile}</option>
					{/each}
				{/if}
			{/each}
			<option value="opendeck_edit_profiles">{$t("profile_manager.edit")}</option>
		</select>
	</div>
</div>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape") {
			if (showApplicationManager) showApplicationManager = false;
			else if (renamingProfile) renamingProfile = null;
			else showPopup = false;
		}
	}}
/>

<Popup show={showPopup} label="{device.name} {$t('profile_manager.profiles')}">
	<button class="sd-close float-right" on:click={() => (showPopup = false)} aria-label={$t("settings.close")}
		><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
			><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
		></button
	>
	<div class="mx-auto max-w-3xl">
		<div class="mx-1 mb-4">
			<p class="sd-eyebrow">{$t("profile_manager.profiles")}</p>
			<h2 class="sd-heading mt-1">{device.name}</h2>
		</div>

		<div class="flex flex-row mt-2 mb-3 mx-1">
			<input
				bind:this={nameInput}
				pattern="[a-zA-Z0-9_ ]+(\/[a-zA-Z0-9_ ]+)?"
				class="sd-field grow h-10 px-3 text-[13px] invalid:text-red-400 rounded-r-none!"
				placeholder={$t("profile_manager.create.placeholder")}
				aria-label={$t("profile_manager.create.label")}
			/>

			<button
				on:click={async () => {
					if (!nameInput.checkValidity() || !nameInput.value) return;
					await setProfile(nameInput.value);
					value = nameInput.value;
					nameInput.value = "";
					showPopup = false;
				}}
				class="sd-btn-primary h-10 px-5 text-[13px] rounded-l-none!"
			>
				{$t("profile_manager.create")}
			</button>

			<button
				class="sd-btn ml-2 h-10! w-10 px-0!"
				on:click={() => (showApplicationManager = true)}
				title={$t("profile_manager.application_profiles")}
				aria-label={$t("profile_manager.application_profiles")}
			>
				<Browsers size={19} class="text-neutral-300" />
			</button>
		</div>

		<div class="sd-card mx-1 px-1 divide-y divide-white/[0.05]!">
			{#each Object.entries(folders).sort() as [id, profiles]}
				{#if id && profiles.length}
					<h4 class="px-3 pt-3 pb-2 sd-eyebrow text-neutral-400!">{id}</h4>
				{/if}
				{#each profiles.sort() as profile}
					<div
						class="sd-profile-row flex flex-row items-center h-12 px-3 space-x-3 rounded-lg [&>button]:grid [&>button]:place-items-center [&>button]:w-8 [&>button]:h-8 [&>button]:rounded-lg [&>button:hover]:bg-white/[0.07]"
						class:ml-6={id}
						class:pl-2={id}
						class:sd-profile-active={profile == value}
					>
						<input
							type="radio"
							bind:group={value}
							value={profile}
							disabled={renamingProfile == profile}
							id={`profile-${encodeURIComponent(profile)}`}
							aria-label={id ? profile.split("/")[1] : profile}
						/>
						{#if profile == renamingProfile}
							<!-- prettier-ignore -->
							<input
							bind:this={renameInput}
							bind:value={newId}
							pattern="[a-zA-Z0-9_ ]+(\/[a-zA-Z0-9_ ]+)?"
							class="sd-field grow h-8 px-2.5 text-[13px] invalid:text-red-400"
							placeholder='Profile name or "folder/name"'
							on:keydown={(e) => {
								if (e.key === "Enter") saveRenamedProfile(profile);
							}}
						/>
							<button on:click={() => saveRenamedProfile(profile)} title={$t("profile_manager.save")} aria-label={$t("profile_manager.save")}>
								<FloppyDisk size="18" class="text-sd-accent" />
							</button>
						{:else}
							<label class="grow text-[13.5px] text-neutral-300 cursor-pointer" for={`profile-${encodeURIComponent(profile)}`}
								>{id ? profile.split("/")[1] : profile}</label
							>
							<button on:click={() => duplicateProfile(profile)} title={$t("profile_manager.duplicate")} aria-label={$t("profile_manager.duplicate")}>
								<Copy size="17" class="text-neutral-400" />
							</button>
							{#if profile != value}
								<button on:click={() => (renamingProfile = newId = profile)} title={$t("profile_manager.rename")} aria-label={$t("profile_manager.rename")}>
									<Pencil size="17" class="text-neutral-400" />
								</button>
								<button on:click={() => deleteProfile(profile)} title={$t("profile_manager.delete")} aria-label={$t("profile_manager.delete")}>
									<Trash size="17" class="text-neutral-400" />
								</button>
							{/if}
						{/if}
					</div>
				{/each}
			{/each}
		</div>
	</div>
</Popup>

<Popup show={showApplicationManager} label={$t("profile_manager.application_profiles")}>
	<svelte:fragment slot="header">
		<button class="sd-close float-right" on:click={() => (showApplicationManager = false)} aria-label={$t("settings.close")}
			><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
				><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
			></button
		>
		<p class="sd-eyebrow mx-1">{$t("profile_manager.application_profiles")}</p>
		<h2 class="sd-heading mx-1 mt-1">{device.name}</h2>
		<p class="mx-1 mt-1.5 mb-3 text-[12.5px] text-neutral-500">
			<span>{$t("profile_manager.application_profiles.hint.1")}</span>
			<span>{$t("profile_manager.application_profiles.hint.2")}</span>
		</p>
	</svelte:fragment>

	<table class="w-full text-[13px] text-neutral-300 divide-y divide-white/[0.06]!">
		{#each Object.entries(applicationProfiles).sort( (a, b) => (a[0] == "opendeck_default" ? -1 : b[0] == "opendeck_default" ? 1 : a[0].localeCompare(b[0])), ) as [appName, devices]}
			{#if devices[device.id]}
				<tr class="h-12">
					<td>{appName == "opendeck_default" ? $t("profile_manager.default_profile") : appName}:</td>
					<td class="select-wrapper">
						<select
							bind:value={applicationProfiles[appName][device.id]}
							class="w-full"
							aria-label={$t("profile_manager.application_profiles.aria", {
								name: appName == "opendeck_default" ? $t("profile_manager.default_profile") : appName,
							})}
						>
							{#each Object.entries(folders) as [id, profiles]}
								{#if id && profiles.length}
									<optgroup label={id}>
										{#each profiles as profile}
											<option value={profile}>{profile.split("/")[1]}</option>
										{/each}
									</optgroup>
								{:else}
									{#each profiles as profile}
										<option value={profile}>{profile}</option>
									{/each}
								{/if}
							{/each}
							<option disabled>──────────</option>
							<option value={undefined}>{$t("profile_manager.remove_application")}</option>
						</select>
					</td>
				</tr>
			{/if}
		{/each}
		<tr class="h-12">
			<td class="w-48 select-wrapper">
				<select bind:value={applicationsAddAppName} class="w-full" aria-label={$t("profile_manager.select_application")}>
					<option selected disabled value="opendeck_select_application">{$t("profile_manager.select_application.placeholder")}</option>
					{#if !applicationProfiles["opendeck_default"] || !applicationProfiles["opendeck_default"][device.id]}
						<option value="opendeck_default">{$t("profile_manager.default_profile")}</option>
						{#if applications.filter((appName) => !applicationProfiles[appName] || !applicationProfiles[appName][device.id]).length > 0}
							<option disabled>──────────</option>
						{/if}
					{/if}
					{#each applications as appName}
						{#if !applicationProfiles[appName] || !applicationProfiles[appName][device.id]}
							<option value={appName}>{appName}</option>
						{/if}
					{/each}
				</select>
			</td>
			<td class="w-96 select-wrapper">
				<select bind:value={applicationsAddProfile} class="w-full" aria-label={$t("profile_manager.select_profile")}>
					<option selected disabled value="opendeck_select_profile">{$t("profile_manager.select_profile.placeholder")}</option>
					{#each Object.entries(folders) as [id, profiles]}
						{#if id && profiles.length}
							<optgroup label={id}>
								{#each profiles as profile}
									<option value={profile}>{profile.split("/")[1]}</option>
								{/each}
							</optgroup>
						{:else}
							{#each profiles as profile}
								<option value={profile}>{profile}</option>
							{/each}
						{/if}
					{/each}
				</select>
			</td>
		</tr>
	</table>
</Popup>

<style>
	.sd-profile-row {
		transition: background-color 120ms var(--sd-ease);
	}
	.sd-profile-row:hover {
		background: rgb(255 255 255 / 0.03);
	}
	.sd-profile-active {
		background: rgb(34 226 126 / 0.06);
	}
	.sd-profile-active label {
		color: var(--color-neutral-50);
		font-weight: 600;
	}
</style>
