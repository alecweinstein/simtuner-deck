<script lang="ts">
	// Settings panel for the Golf Deck Strip's Sim Tuner shortcut keys (com.simtuner.golfdeck.strip.st.key).
	// The plugin has no property inspector for them, so Sim Deck edits their settings itself:
	// {"keys": "alt+5", "hold": false, "profile": "Sim Tuner Replay"}. The plugin reads them on every press.
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { DeviceInfo } from "$lib/DeviceInfo";

	import { t } from "$lib/i18n";

	import { invoke } from "@tauri-apps/api/core";

	export let instance: ActionInstance;
	export let device: DeviceInfo;

	type STKeySettings = { keys?: string; hold?: boolean; profile?: string; [other: string]: unknown };
	$: current = (instance.settings && typeof instance.settings == "object" ? instance.settings : {}) as STKeySettings;

	let profiles: string[] = [];
	$: invoke<string[]>("get_profiles", { device: device.id }).then(
		(list) => (profiles = list ?? []),
		() => (profiles = []),
	);

	let saving: Promise<unknown> | null = null;
	async function save(changes: Partial<STKeySettings>) {
		const next: STKeySettings = { ...current, ...changes };
		for (const key of ["keys", "profile"] as const) if (next[key] == "") delete next[key];
		if (!next.hold) delete next.hold;
		instance.settings = next;
		saving = invoke("set_instance_settings", { context: instance.context, settings: next });
		await saving;
	}
</script>

<form class="flex flex-col gap-3 px-4 py-3 text-[12.5px] text-neutral-300" data-native-pi on:submit|preventDefault>
	<p class="text-[11.5px] leading-relaxed text-neutral-500">{$t("property_inspector.st_key.about")}</p>
	<label class="grid grid-cols-[8rem_1fr] items-center gap-3">
		<span>{$t("property_inspector.st_key.keys")}</span>
		<input
			class="sd-field h-8 px-2.5 font-mono text-[12.5px]"
			type="text"
			spellcheck="false"
			autocomplete="off"
			placeholder="alt+5"
			value={current.keys ?? ""}
			on:change={(event) => save({ keys: event.currentTarget.value.trim() })}
		/>
	</label>
	<p class="-mt-1.5 ml-[8.75rem] text-[11px] text-neutral-500">{$t("property_inspector.st_key.keys_hint")}</p>
	<label class="grid grid-cols-[8rem_1fr] items-center gap-3">
		<span>{$t("property_inspector.st_key.hold")}</span>
		<input class="w-4 h-4 accent-sd-accent" type="checkbox" checked={!!current.hold} on:change={(event) => save({ hold: event.currentTarget.checked })} />
	</label>
	<label class="grid grid-cols-[8rem_1fr] items-center gap-3">
		<span>{$t("property_inspector.st_key.profile")}</span>
		<select class="sd-field h-8 px-2" value={current.profile ?? ""} on:change={(event) => save({ profile: event.currentTarget.value })}>
			<option value="">{$t("property_inspector.st_key.profile_none")}</option>
			{#each current.profile && !profiles.includes(current.profile) ? [...profiles, current.profile] : profiles as profile}
				<option value={profile}>{profile}</option>
			{/each}
		</select>
	</label>
	{#await saving}
		<span class="sr-only">…</span>
	{:catch error}
		<p class="text-[11.5px] text-red-400">{String(error)}</p>
	{/await}
</form>
