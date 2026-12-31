<script lang="ts">
	import ArrowSquareOut from "phosphor-svelte/lib/ArrowSquareOut";
	import DownloadSimple from "phosphor-svelte/lib/DownloadSimple";
	import Robot from "phosphor-svelte/lib/Robot";
	import Popup from "./Popup.svelte";

	import { t } from "$lib/i18n.ts";
	import "$lib/shims.ts";

	import { invoke } from "@tauri-apps/api/core";
	import DOMPurify from "dompurify";
	import { marked } from "marked";
	import markedAlert from "marked-alert";
	import { baseUrl } from "marked-base-url";
	import { onMount } from "svelte";

	export let id: string;
	export let details: { repository: string; name: string; author: string; download_url: string | undefined; flags?: { ai_assisted?: boolean } };
	let readme = `<strong>${$t("plugin_details.loading")}</strong>`;
	let downloadCount = 0;

	export let install: () => void;
	export let close: () => void;

	// @ts-expect-error
	const fetch = window.fetchNative ?? window.fetch;

	async function getReadme(repo: string): Promise<string> {
		const renderer = new marked.Renderer();
		renderer.link = function (token) {
			const rendered = marked.Renderer.prototype.link.call(this, token);
			return rendered.replace("<a", `<a target="_blank" `);
		};
		marked.use({ renderer });
		const urls = [
			"https://raw.githubusercontent.com/" + repo + "/main/README.md",
			"https://raw.githubusercontent.com/" + repo + "/main/readme.md",
			"https://raw.githubusercontent.com/" + repo + "/master/README.md",
			"https://raw.githubusercontent.com/" + repo + "/master/readme.md",
		];
		for (const url of urls) {
			const response = await fetch(url);
			if (response.ok) {
				marked.use(markedAlert());
				marked.use(baseUrl(url));
				return await marked.parse(DOMPurify.sanitize(await response.text()).replace(/<a/g, '<a target="_blank" '));
			}
		}
		return await marked.parse($t("plugin_details.readme.not_found", { repo }));
	}

	function handleReadmeClick(event: MouseEvent | KeyboardEvent) {
		const link = (event.target as HTMLElement).closest("a");
		if (link && link.href) {
			event.preventDefault();
			window.open(link.href);
		}
	}

	onMount(async () => {
		const repo = details.repository.split("/")[3] + "/" + details.repository.split("/")[4];

		readme = await getReadme(repo);

		const releasesResponse = await fetch("https://api.github.com/repos/" + repo + "/releases");
		const releases = await releasesResponse.json();
		for (const release of releases) {
			for (const asset of release.assets) {
				downloadCount += asset.download_count;
			}
		}
	});
</script>

<Popup show label={$t("plugin_details.title", { name: details.name })}>
	<button class="sd-close mr-1 my-0.5 float-right" on:click={close} aria-label={$t("settings.close")}
		><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
			><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
		></button
	>
	<div class="flex flex-row items-start">
		<img
			src={"https://openactionapi.github.io/plugins/icons/" + id + ".png"}
			alt={details.name}
			class="size-40 rounded-[28px] bg-black shadow-[0_0_0_1px_rgb(255_255_255/0.08),0_18px_40px_-12px_rgb(0_0_0/0.8)]"
		/>
		<div class="flex flex-col justify-center h-40 ml-8">
			<div class="text-[28px] font-semibold tracking-[-0.015em] text-neutral-50">{details.name}</div>
			<div class="flex items-center mt-2 text-lg text-neutral-400">
				<span class="mr-2">{$t("plugin_details.by")}</span>
				<img src={"https://avatars.githubusercontent.com/" + details.repository.split("/")[3]} alt="Author avatar" class="size-7 mr-1.5 rounded-full" />
				<a
					target="_blank"
					href={"https://github.com/" + details.repository.split("/")[3]}
					on:click={() => window.open("https://github.com/" + details.repository.split("/")[3])}
					class="underline"
				>
					{details.author}
					{#if details.repository.split("/")[3] != details.author}
						({details.repository.split("/")[3]})
					{/if}
				</a>
				{#if details.flags?.ai_assisted}
					<Robot size="20" class="ml-1.5 text-yellow-500" />
				{/if}
			</div>

			<div class="flex flex-row items-center mt-6">
				<button on:click={install} class="sd-btn-primary h-11 px-8 active:translate-y-0.5 text-[15px] rounded-r-none!">
					{$t("plugin_details.install")}
				</button>

				<button
					on:click={() => invoke("open_url", { url: details.download_url ?? details.repository + "/releases/latest" })}
					class="sd-btn-primary ml-px h-11 w-11 active:translate-y-0.5 rounded-l-none!"
					aria-label={$t("plugin_details.download_latest")}
				>
					<ArrowSquareOut size={20} />
				</button>

				{#if downloadCount}
					<div class="flex flex-row ml-6 text-neutral-300">
						<span class="mr-1 text-lg">{downloadCount}</span>
						<DownloadSimple size={28} />
					</div>
				{/if}
			</div>
		</div>
	</div>

	<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
	<div
		class="sd-card mt-5 p-6 plugin-readme text-[14px] leading-relaxed text-neutral-300"
		on:click={handleReadmeClick}
		on:keyup={handleReadmeClick}
		role="region"
	>
		{@html readme}
	</div>
</Popup>
