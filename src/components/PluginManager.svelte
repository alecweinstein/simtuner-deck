<script lang="ts">
	import ArrowClockwise from "phosphor-svelte/lib/ArrowClockwise";
	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";
	import CloudArrowDown from "phosphor-svelte/lib/CloudArrowDown";
	import FileArrowUp from "phosphor-svelte/lib/FileArrowUp";
	import Gear from "phosphor-svelte/lib/Gear";
	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";
	import Robot from "phosphor-svelte/lib/Robot";
	import Trash from "phosphor-svelte/lib/Trash";
	import WarningCircle from "phosphor-svelte/lib/WarningCircle";
	import ListedPlugin from "./ListedPlugin.svelte";
	import PluginDetails from "./PluginDetails.svelte";
	import Popup from "./Popup.svelte";
	import Tooltip from "./Tooltip.svelte";

	import { t } from "$lib/i18n";
	import { getWebserverUrl } from "$lib/ports";
	import { localisations, settings } from "$lib/settings";
	import { actionList, deviceSelector, PRODUCT_NAME } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { onOpenUrl } from "@tauri-apps/plugin-deep-link";
	import { ask, message, open } from "@tauri-apps/plugin-dialog";

	// @ts-expect-error
	const fetch = window.fetchNative ?? window.fetch;

	let showPopup: boolean;
	setInterval(async () => {
		if (showPopup) installed = await invoke("list_plugins");
	}, 1e3);

	async function installPlugin(name: string, url: string | null, file: string | null, fallback_id: string | null) {
		if (
			!file &&
			!(await ask($t("plugin_manager.install.prompt"), {
				title: $t("plugin_manager.install.title", { name }),
				okLabel: $t("dialog.yes"),
				cancelLabel: $t("dialog.no"),
			}))
		)
			return;
		try {
			await invoke("install_plugin", { url, file, fallback_id });
			message($t("plugin_manager.install.success", { name }), {
				title: $t("plugin_manager.install.success.title", { name }),
				buttons: { ok: $t("dialog.ok") },
			});
			$actionList?.reload();
			installed = await invoke("list_plugins");
		} catch (error: any) {
			message(error, { title: $t("plugin_manager.install.error", { name }), buttons: { ok: $t("dialog.ok") } });
		}
	}

	let choices: any[] | undefined;
	let choice: number;
	let finishChoice = (_: unknown) => {};
	let cancelChoice = () => {};
	async function chooseAsset(assets: any[]): Promise<any> {
		choices = assets;
		try {
			await new Promise((resolve, reject) => {
				finishChoice = resolve;
				cancelChoice = reject;
			});
		} catch (e) {
			throw e;
		} finally {
			choices = undefined;
			finishChoice = (_: unknown) => {};
			cancelChoice = () => {};
		}
		return assets[choice];
	}

	let openDetailsView: string | null = null;
	type GitHubPlugin = {
		name: string;
		author: string;
		repository: string;
		download_url: string | undefined;
		flags?: {
			ai_assisted?: boolean;
		};
	};
	async function installPluginGitHub(id: string, plugin: GitHubPlugin) {
		if (plugin.download_url) {
			await installPlugin(plugin.name, plugin.download_url, null, id);
			return;
		}

		let endpoint = new URL(plugin.repository);
		endpoint.hostname = "api." + endpoint.hostname;
		endpoint.pathname = "/repos" + endpoint.pathname + "/releases";

		let res;
		try {
			res = await (await fetch(endpoint)).json();
		} catch (error: any) {
			message(error, { title: $t("plugin_manager.install.error", { name: plugin.name }), buttons: { ok: $t("dialog.ok") } });
			return;
		}

		let release = res[0];
		if (release.prerelease && res.find((r: any) => !r.prerelease)) release = res.find((r: any) => !r.prerelease);

		let assets = [];
		for (const asset of release.assets) {
			if (asset.name.toLowerCase().endsWith(".streamdeckplugin") || asset.name.toLowerCase().endsWith(".zip")) {
				assets.push(asset);
			}
		}
		let selected;
		if (assets.length == 1) selected = assets[0];
		else {
			try {
				selected = await chooseAsset(assets);
			} catch {
				return;
			}
		}

		await installPlugin(plugin.name, selected.browser_download_url, null, id);
	}

	async function installPluginElgato(plugin: any) {
		await installPlugin(plugin.name, `https://plugins.amankhanna.me/rezipped/${plugin.id}.zip`, null, plugin.id);
	}

	async function installPluginFile() {
		const path = await open({ multiple: false, directory: false });
		if (!path) return;
		await installPlugin(path.split(/[\/\\]/).at(-1) ?? path, null, path, null);
	}

	async function removePlugin(plugin: any) {
		if (
			!(await ask($t("plugin_manager.remove.prompt", { name: plugin.name }), {
				title: $t("plugin_manager.remove.title", { name: plugin.name }),
				okLabel: $t("dialog.yes"),
				cancelLabel: $t("dialog.no"),
			}))
		)
			return;
		try {
			await invoke("remove_plugin", { id: plugin.id });
			message($t("plugin_manager.remove.success", { name: plugin.name }), {
				title: $t("plugin_manager.remove.success.title", { name: plugin.name }),
				buttons: { ok: $t("dialog.ok") },
			});
			$actionList?.reload();
			$deviceSelector?.reloadProfiles();
			installed = await invoke("list_plugins");
		} catch (error: any) {
			message(error, { title: $t("plugin_manager.remove.error", { name: plugin.name }), buttons: { ok: $t("dialog.ok") } });
		}
	}

	async function isUpdateAvailable(plugin: any): Promise<string | false> {
		const id = plugin.id.endsWith(".sdPlugin") ? plugin.id.slice(0, -9) : plugin.id;
		const cataloguePlugin = plugins[id];
		if (!cataloguePlugin || cataloguePlugin.download_url) return false;

		try {
			const endpoint = new URL(cataloguePlugin.repository);
			endpoint.hostname = "api." + endpoint.hostname;
			endpoint.pathname = "/repos" + endpoint.pathname + "/releases/latest";

			const res = await fetch(endpoint);
			if (!res.ok) return false;
			const release = await res.json();

			const normalizeVersion = (v: string) => v.replace(/^v/, "").replace(/^(\d+\.\d+\.\d+)\.\d+$/, "$1");
			if (normalizeVersion(release.tag_name) != normalizeVersion(plugin.version)) {
				return release.tag_name.replace(/^v/, "");
			} else {
				return false;
			}
		} catch (error) {
			console.warn("Failed to check for plugin update:", error);
			return false;
		}
	}

	let installed: any[] = [];
	(async () => (installed = await invoke("list_plugins")))();

	let plugins: { [id: string]: GitHubPlugin };
	(async () => (plugins = await (await fetch("https://openactionapi.github.io/plugins/catalogue.json")).json()))();

	let showArchive: boolean = false;
	let archivePlugins: any[] | null = null;

	let availableUpdates: { [id: string]: string | false } = {};
	let checkedPlugins = new Set<string>();
	$: if (showPopup) {
		for (const plugin of installed) {
			if (!checkedPlugins.has(plugin.id)) {
				checkedPlugins.add(plugin.id);
				isUpdateAvailable(plugin).then((version) => (availableUpdates = { ...availableUpdates, [plugin.id]: version }));
			}
		}
	}

	let pluginVersions: { [id: string]: string } = {};
	$: for (const plugin of installed) {
		if (pluginVersions[plugin.id] != plugin.version) {
			checkedPlugins.delete(plugin.id);
			delete availableUpdates[plugin.id];
			availableUpdates = availableUpdates;
			pluginVersions[plugin.id] = plugin.version;
		}
	}

	let query: string = "";

	onOpenUrl((urls: string[]) => {
		if (!urls[0].includes("installPlugin/")) return;
		let id = urls[0].split("installPlugin/")[1];
		if (!plugins[id]) return;
		installPluginGitHub(id, plugins[id]);
	});
</script>

<button class="sd-btn-ghost" on:click={() => (showPopup = true)}>
	<svg class="text-neutral-400" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"
		><path
			d="M3 5.5h2.2a1.6 1.6 0 1 1 3.1 0H10.5v2.3a1.6 1.6 0 1 1 0 3.1V13H8.3a1.6 1.6 0 1 0-3.1 0H3v-2.2a1.6 1.6 0 1 0 0-3.1V5.5Z"
			stroke="currentColor"
			stroke-width="1.2"
			stroke-linejoin="round"
		/></svg
	>
	{$t("plugin_manager.button")}
</button>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape") {
			if (choices) cancelChoice();
			else if (openDetailsView) openDetailsView = null;
			else showPopup = false;
		}
	}}
/>

<Popup show={showPopup} label={$t("plugin_manager.title")}>
	<svelte:fragment slot="header">
		<button class="sd-close mr-1 my-0.5 float-right" on:click={() => (showPopup = false)} aria-label={$t("settings.close")}
			><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
				><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
			></button
		>
		<div class="flex flex-row items-center gap-3 mx-2 mt-0.5 mb-2">
			<span class="grid place-items-center w-[34px] h-[34px] rounded-[10px] bg-white/[0.04] border border-white/[0.08]">
				<svg class="text-sd-accent" width="18" height="18" viewBox="0 0 16 16" fill="none" aria-hidden="true"
					><path
						d="M3 5.5h2.2a1.6 1.6 0 1 1 3.1 0H10.5v2.3a1.6 1.6 0 1 1 0 3.1V13H8.3a1.6 1.6 0 1 0-3.1 0H3v-2.2a1.6 1.6 0 1 0 0-3.1V5.5Z"
						stroke="currentColor"
						stroke-width="1.2"
						stroke-linejoin="round"
					/></svg
				>
			</span>
			<h2 class="sd-heading">{$t("plugin_manager.title")}</h2>
		</div>
	</svelte:fragment>

	<h2 class="sd-eyebrow mx-3 mt-4 mb-1">{$t("plugin_manager.installed")}</h2>
	<div class="grid grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
		<!-- prettier-ignore -->
		{#each installed.sort((a, b) =>
			(a.builtin && !b.builtin) ? -1 :
			(b.builtin && !a.builtin) ? 1 :
			(a.has_settings_interface && !b.has_settings_interface) ? -1 :
			(b.has_settings_interface && !a.has_settings_interface) ? 1 :
			a.id.localeCompare(b.id)
		) as plugin}
			<ListedPlugin
				icon={getWebserverUrl(plugin.icon)}
				name={($localisations && $localisations[plugin.id] && $localisations[plugin.id].Name) ? $localisations[plugin.id].Name : plugin.name}
				subtitle={plugin.version}
				disconnected={!plugin.registered}
				action={() => {
					if ($settings?.developer) invoke("reload_plugin", { id: plugin.id });
					else removePlugin(plugin);
				}}
				actionLabel={$settings?.developer ? $t("plugin_manager.reload") : $t("plugin_manager.remove")}}
				secondaryAction={!plugin.registered ? () => invoke("open_log_directory") : plugin.has_settings_interface ? () => invoke("show_settings_interface", { plugin: plugin.id }) : undefined}
				secondaryActionLabel={!plugin.registered ? $t("plugin_manager.view_logs") : $t("plugin_manager.plugin_settings")}}
			>
				<svelte:fragment slot="subtitle">
					{plugin.version}
					{#if availableUpdates[plugin.id]}
						(<span class="text-yellow-400">
							{$t("plugin_manager.available")}
							<button
								class="font-semibold underline"
								on:click={() => openDetailsView = plugin.id.endsWith(".sdPlugin") ? plugin.id.slice(0, -9) : plugin.id}
							>
								{availableUpdates[plugin.id]}
							</button></span>)
					{/if}
				</svelte:fragment>

				<svelte:fragment slot="secondary">
					{#if !plugin.registered}
						<WarningCircle size="24" class="text-yellow-500" />
					{:else if plugin.has_settings_interface}
						<Gear size="22" class="text-sd-accent" />
					{/if}
				</svelte:fragment>

				{#if $settings?.developer}
					<ArrowClockwise size="24" class="mt-2 text-neutral-400" />
				{:else if !plugin.builtin}
					<Trash size="24" class="mt-2 text-neutral-400" />
				{/if}
			</ListedPlugin>
		{/each}
	</div>

	<div class="flex flex-row justify-between items-center mx-2 mt-6 mb-2">
		<h2 class="sd-eyebrow mx-1">{$t("plugin_manager.store")}</h2>
		<button class="sd-btn" on:click={installPluginFile}>
			<FileArrowUp size="15" class="text-neutral-400" />
			<span>{$t("plugin_manager.install_from_file")}</span>
		</button>
	</div>

	<div class="flex flex-row items-center mx-2 my-4 px-3.5 py-3 space-x-2.5 bg-amber-400/[0.06] border border-amber-400/20 rounded-xl">
		<WarningCircle size="18" class="shrink-0 text-amber-400" />
		<div class="text-[12.5px] text-amber-100/80">
			{$t("plugin_manager.warning", { PRODUCT_NAME })}
		</div>
	</div>

	<div class="sd-field flex flex-row items-center h-10 m-2 focus-within:border-sd-accent/50">
		<MagnifyingGlass size="15" class="ml-3 mr-1 shrink-0 text-neutral-500" />
		<input
			bind:value={query}
			class="w-full h-full px-1.5 text-[13px] text-neutral-200 placeholder:text-neutral-500 focus:shadow-none!"
			placeholder={$t("plugin_manager.search")}
			aria-label={$t("plugin_manager.search")}
			type="search"
			spellcheck="false"
		/>
	</div>

	{#if !plugins}
		<h2 class="mx-3 mt-6 mb-2 text-[13px] text-neutral-500">{$t("plugin_manager.loading.open_source")}</h2>
	{:else}
		<div class="flex flex-row items-center ml-2 mt-6 mb-2 space-x-2">
			<h2 class="sd-eyebrow ml-1">{$t("plugin_manager.open_source")}</h2>
			<Tooltip>{$t("plugin_manager.open_source.tooltip")}</Tooltip>
		</div>
		<div class="grid grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
			{#each Object.entries(plugins) as [id, plugin]}
				<ListedPlugin
					icon="https://openactionapi.github.io/plugins/icons/{id}.png"
					name={plugin.name}
					subtitle={plugin.author}
					hidden={!plugin.name.toLowerCase().includes(query.toLowerCase())}
					action={() => (openDetailsView = id)}
					actionLabel={$t("plugin_manager.view_details")}
				>
					<svelte:fragment slot="subtitle">
						<span>
							{plugin.author}
							{#if plugin.flags?.ai_assisted}
								<Robot size="1em" class="inline align-text-bottom text-yellow-500" />
							{/if}
						</span>
					</svelte:fragment>

					<ArrowSquareOut size="24" class="text-neutral-400" />
				</ListedPlugin>
			{/each}
		</div>
	{/if}

	<div class="flex flex-row items-center mt-6 mb-2">
		<h2 class="mx-3 sd-eyebrow">{$t("plugin_manager.elgato")}</h2>
		<Tooltip>{$t("plugin_manager.elgato.tooltip")}</Tooltip>
	</div>
	{#if !showArchive}
		<button
			class="sd-btn ml-2 my-2"
			on:click={async () => {
				showArchive = true;
				archivePlugins = await (await fetch("https://plugins.amankhanna.me/catalogue.json")).json();
			}}
		>
			{$t("plugin_manager.elgato.load")}
		</button>
	{:else if !archivePlugins}
		<h2 class="mx-3 mt-4 mb-2 text-[13px] text-neutral-500">{$t("plugin_manager.loading.elgato")}</h2>
	{:else}
		<div class="grid grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
			{#each archivePlugins as plugin}
				<ListedPlugin
					icon="https://plugins.amankhanna.me/icons/{plugin.id}.png"
					name={plugin.name}
					subtitle={plugin.author}
					hidden={!plugin.name.toLowerCase().includes(query.toLowerCase())}
					action={() => installPluginElgato(plugin)}
					actionLabel={$t("plugin_details.install")}
				>
					<CloudArrowDown size="24" class="text-neutral-400" />
				</ListedPlugin>
			{/each}
		</div>
	{/if}

	{#if "Tacto Connect".toLowerCase().includes(query.toLowerCase())}
		<div class="flex flex-row items-center mt-6 mb-2">
			<h2 class="mx-3 sd-eyebrow">Tacto</h2>
			<Tooltip>{$t("plugin_manager.tacto.tooltip")}</Tooltip>
		</div>
		<div class="grid grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
			<ListedPlugin
				icon="https://tacto.live/icon-192.png"
				name="Tacto Connect"
				subtitle="Rivulus"
				action={() => {
					installPluginGitHub("us.rivul.tacto", {
						name: "Tacto Connect",
						author: "Rivulus",
						repository: "https://github.com/RivulusLive/tacto-desktop",
						download_url: undefined,
					});
				}}
				actionLabel={$t("plugin_details.install")}
				secondaryAction={() => window.open("https://tacto.live")}
				secondaryActionLabel={$t("plugin_manager.visit_website")}
			>
				<svelte:fragment slot="secondary">
					<ArrowSquareOut size="24" class="text-neutral-400" />
				</svelte:fragment>

				<CloudArrowDown size="24" class="mt-2 text-neutral-400" />
			</ListedPlugin>
		</div>
	{/if}
</Popup>

{#if openDetailsView}
	<PluginDetails
		id={openDetailsView}
		details={plugins[openDetailsView]}
		install={() => {
			// @ts-expect-error
			installPluginGitHub(openDetailsView, plugins[openDetailsView]);
		}}
		close={() => (openDetailsView = null)}
	/>
{/if}

{#if choices}
	<div class="sd-glass fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 mt-2 p-4 w-96 text-xs text-neutral-300 rounded-2xl z-40">
		<h3 class="mb-2 font-semibold text-lg text-center">{$t("plugin_manager.choose_asset")}</h3>
		<div class="select-wrapper">
			<select class="w-full bg-neutral-800!" bind:value={choice} aria-label={$t("plugin_manager.choose_asset.label")}>
				{#each choices as choice, i}
					<option value={i}>{choice.name}</option>
				{/each}
			</select>
		</div>
		<button class="sd-btn-primary mt-3 h-9 w-full text-[13px]" on:click={finishChoice}>
			{$t("plugin_details.install")}
		</button>
	</div>
{/if}
