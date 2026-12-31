<script lang="ts">
	import type { Action } from "$lib/Action";
	import { buildSections, filterSections, monogram, type PresetCatalog, type Section, type SectionItem } from "$lib/actionSections";

	import MagnifyingGlass from "phosphor-svelte/lib/MagnifyingGlass";

	import { t } from "$lib/i18n";
	import { getWebserverUrl } from "$lib/ports";
	import { copiedItem } from "$lib/propertyInspector";
	import { localisations } from "$lib/settings";

	import SimDeckMark from "./SimDeckMark.svelte";

	import { invoke } from "@tauri-apps/api/core";

	let categories: { [name: string]: { icon?: string; actions: Action[] } } = {};
	// Per-sim presets generated from the bundled profiles by scripts/generate_sim_presets.ts.
	// Imported as a bundled module, not fetched: the app's CSP has no connect-src 'self', so a fetch of a static file is
	// blocked in the packaged app and every sim section (Flyover, Fast Forward, ...) silently disappeared.
	let catalog: PresetCatalog | null = null;
	let catalogRequest: Promise<PresetCatalog | null> | null = null;
	function loadCatalog() {
		// Loaded at runtime from the private artwork file shipped in the installer's resources (2.16.15),
		// through the backend, so the catalog is not compiled into the app. Null when the file is missing.
		catalogRequest ??= invoke("get_sim_preset_catalog")
			.then((value) => (value as PresetCatalog | null) ?? null)
			.catch((error) => {
				console.error("Sim Deck: couldn't load the sim button library", error);
				return null;
			});
		return catalogRequest;
	}
	export async function reload() {
		const [newCategories, newCatalog] = await Promise.all([invoke("get_categories"), loadCatalog()]);
		categories = newCategories as typeof categories;
		catalog = newCatalog;
	}
	reload();

	let query: string = "";

	// Sections are collapsed by default; the user's expanded/collapsed choice is remembered between sessions.
	const EXPANDED_KEY = "simdeck.actionList.expanded";
	let expanded: { [name: string]: boolean } = {};
	try {
		expanded = JSON.parse(localStorage.getItem(EXPANDED_KEY) ?? "{}") ?? {};
	} catch {
		expanded = {};
	}
	$: searching = query.trim().length > 0;
	function handleToggle(name: string, event: Event) {
		// While searching, every section with matches is forced open; don't let that overwrite the saved state.
		if (searching) return;
		const open = (event.currentTarget as HTMLDetailsElement).open;
		if (!!expanded[name] == open) return;
		expanded = { ...expanded, [name]: open };
		try {
			localStorage.setItem(EXPANDED_KEY, JSON.stringify(expanded));
		} catch {
			// Storage unavailable: state just won't persist.
		}
	}

	$: sections = buildSections(catalog, categories).sections;
	let filteredSections: Section[] = [];
	$: filteredSections = filterSections(sections, query);

	// Reactive so a language change re-renders the titles.
	$: actionName = (action: Action) => $localisations?.[action.plugin]?.[action.uuid]?.Name ?? action.name;
	$: itemTitle = (item: SectionItem) => (item.title == item.action.name ? actionName(item.action) : item.title);
	$: itemTooltip = (item: SectionItem) => (item.preset ? item.tooltip : ($localisations?.[item.action.plugin]?.[item.action.uuid]?.Tooltip ?? item.tooltip));
	const actionIcon = (action: Action) => (!action.icon.startsWith("opendeck/") ? getWebserverUrl(action.icon) : action.icon.replace("opendeck", ""));
	const hasPreset = (item: SectionItem) => !!(item.preset && (item.preset.settings || item.preset.states));

	function handleListKeydown(event: KeyboardEvent) {
		if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
		const list = event.currentTarget as HTMLElement;
		const items = Array.from(list.querySelectorAll("[role='option']"));
		const currentIndex = items.indexOf(event.target as Element);
		if (currentIndex == -1) return;

		event.preventDefault();

		let newIndex = currentIndex;
		switch (event.key) {
			case "ArrowDown":
				newIndex = Math.min(currentIndex + 1, items.length - 1);
				break;
			case "ArrowUp":
				newIndex = Math.max(currentIndex - 1, 0);
				break;
			case "Home":
				newIndex = 0;
				break;
			case "End":
				newIndex = items.length - 1;
				break;
		}

		if (newIndex == currentIndex) return;
		(items[currentIndex] as HTMLElement).tabIndex = -1;
		(items[newIndex] as HTMLElement).tabIndex = 0;
		(items[newIndex] as HTMLElement).focus();
	}

	function handleListFocusin(event: FocusEvent) {
		const list = event.currentTarget as HTMLElement;
		const items = Array.from(list.querySelectorAll("[role='option']"));
		const index = items.indexOf(event.target as Element);
		if (index == -1) return;
		for (let i = 0; i < items.length; i++) {
			(items[i] as HTMLElement).tabIndex = i == index ? 0 : -1;
		}
	}
</script>

<div class="sd-library flex flex-col w-[16rem] h-full">
	<div class="shrink-0 px-2.5 pt-2.5 pb-2">
		<div class="flex flex-row items-baseline justify-between px-1 mb-2">
			<h2 class="text-[13px] font-semibold tracking-[-0.005em] text-neutral-100">{$t("action_list.title")}</h2>
			<span class="text-[11px] font-medium text-neutral-500 tabular-nums">{filteredSections.reduce((n, section) => n + section.items.length, 0)}</span>
		</div>
		<div class="sd-search flex flex-row items-center h-8 rounded-lg">
			<MagnifyingGlass size="14" class="ml-2.5 mr-1.5 shrink-0 text-neutral-500" />
			<input
				bind:value={query}
				class="w-full h-full pr-2 bg-transparent text-[13px] text-neutral-200 placeholder:text-neutral-500"
				placeholder={$t("action_list.search_placeholder")}
				type="search"
				spellcheck="false"
			/>
		</div>
	</div>

	<span id="action-list-hint" class="sr-only">{$t("action_list.hint")}</span>
	<div class="grow overflow-auto select-none px-2 pb-2 space-y-1">
		{#each filteredSections as section (section.name)}
			<details
				open={searching || !!expanded[section.name]}
				class="sd-category group"
				data-section={section.name}
				on:toggle={(event) => handleToggle(section.name, event)}
			>
				<summary
					class="flex flex-row items-center gap-2 h-9 px-2 rounded-lg cursor-pointer list-none hover:bg-white/[0.04]"
					aria-label="{section.name}, {section.items.length}"
				>
					<svg class="sd-caret shrink-0 text-neutral-400" width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
						><path d="M4.5 2.5 8 6l-3.5 3.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" /></svg
					>
					{#if section.icon}
						<img src={section.icon} alt="" class="sd-section-icon w-[18px] h-[18px] rounded-[5px] shrink-0" />
					{:else if section.kind == "general"}
						<SimDeckMark size={18} glow={false} />
					{:else}
						<span class="sd-monogram shrink-0" aria-hidden="true">{section.kind == "other" ? "•••" : monogram(section.name)}</span>
					{/if}
					<span class="grow truncate text-[12.5px] font-semibold text-neutral-200">{section.name}</span>
					<span class="sd-count text-[10.5px] font-semibold text-neutral-500 tabular-nums">{section.items.length}</span>
				</summary>
				<div
					role="listbox"
					class="pb-0.5"
					aria-label={section.name}
					aria-describedby="action-list-hint"
					tabindex="-1"
					on:keydown={handleListKeydown}
					on:focusin={handleListFocusin}
				>
					{#each section.items as item, i}
						<div
							class="sd-action group/action flex flex-row items-center gap-2 h-9 pl-1.5 pr-1 rounded-lg cursor-grab active:cursor-grabbing"
							draggable="true"
							title={itemTooltip(item)}
							role="option"
							aria-selected="false"
							tabindex={i == 0 ? 0 : -1}
							aria-label={itemTitle(item)}
							on:dragstart={(event) => {
								if (!event.dataTransfer) return;
								event.dataTransfer.effectAllowed = "copy";
								event.dataTransfer.setData("action", JSON.stringify(item.action));
								if (hasPreset(item)) event.dataTransfer.setData("preset", JSON.stringify(item.preset));
							}}
							on:keydown={(event) => {
								if ((event.ctrlKey || event.metaKey) && event.key == "c") {
									copiedItem.set({ type: "action", action: item.action, preset: hasPreset(item) ? item.preset : undefined });
								}
							}}
						>
							<img src={item.image ?? actionIcon(item.action)} alt="" class="sd-action-icon w-7 h-7 shrink-0 rounded-[8px] pointer-events-none" />
							<span class="grow truncate text-[12.5px] text-neutral-300 group-hover/action:text-neutral-50">{itemTitle(item)}</span>
							<svg
								class="shrink-0 text-neutral-600 opacity-0 group-hover/action:opacity-100 transition-opacity"
								width="16"
								height="16"
								viewBox="0 0 16 16"
								fill="currentColor"
								aria-hidden="true"
								>{#each [3.5, 8, 12.5] as y}<circle cx="6" cy={y} r="1.25" /><circle cx="10" cy={y} r="1.25" />{/each}</svg
							>
						</div>
					{/each}
				</div>
			</details>
		{/each}
		{#if filteredSections.length == 0}
			<div class="flex flex-col items-center px-6 pt-10 text-center">
				<MagnifyingGlass size="22" class="mb-2 text-neutral-600" />
				<p class="text-[12.5px] text-neutral-500">{$t("action_list.no_results")}</p>
			</div>
		{/if}
	</div>
</div>

<style>
	.sd-library {
		background: linear-gradient(180deg, #0f1113, #0c0d10);
		border-left: 1px solid var(--sd-hairline);
		box-shadow: inset 1px 0 0 rgb(0 0 0 / 0.5);
	}
	.sd-search {
		background: #0a0b0d;
		border: 1px solid var(--sd-hairline-strong);
		box-shadow: inset 0 1px 2px rgb(0 0 0 / 0.5);
	}
	.sd-search:focus-within {
		border-color: rgb(34 226 126 / 0.5);
		box-shadow:
			inset 0 1px 2px rgb(0 0 0 / 0.5),
			0 0 0 3px rgb(34 226 126 / 0.12);
	}
	.sd-search input::-webkit-search-cancel-button {
		filter: invert(0.6);
	}
	.sd-search input:focus {
		box-shadow: none !important;
	}
	.sd-category {
		border-radius: 10px;
		padding: 1px;
		background: rgb(255 255 255 / 0.018);
		border: 1px solid rgb(255 255 255 / 0.045);
	}
	.sd-category summary::-webkit-details-marker {
		display: none;
	}
	.sd-category :global(.sd-caret) {
		transition: transform 160ms var(--sd-ease);
	}
	.sd-category[open] :global(.sd-caret) {
		transform: rotate(90deg);
	}
	.sd-section-icon {
		object-fit: cover;
		background: #000;
		box-shadow: 0 0 0 1px rgb(255 255 255 / 0.1);
	}
	.sd-monogram {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 18px;
		height: 18px;
		border-radius: 5px;
		font-size: 8.5px;
		font-weight: 700;
		letter-spacing: 0.02em;
		color: rgb(214 245 226 / 0.85);
		background: linear-gradient(180deg, #1d2a23, #121915);
		box-shadow: 0 0 0 1px rgb(54 152 100 / 0.35);
	}
	.sd-count {
		padding: 1px 6px;
		border-radius: 999px;
		background: rgb(255 255 255 / 0.05);
	}
	.sd-action {
		transition:
			background-color 120ms var(--sd-ease),
			box-shadow 120ms var(--sd-ease);
	}
	.sd-action:hover {
		background: rgb(255 255 255 / 0.05);
		box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.05);
	}
	.sd-action:focus-visible {
		outline: 2px solid var(--sd-accent);
		outline-offset: -2px;
	}
	.sd-action-icon {
		background: #000;
		box-shadow:
			0 0 0 1px rgb(255 255 255 / 0.09),
			0 2px 6px rgb(0 0 0 / 0.5);
	}
</style>
