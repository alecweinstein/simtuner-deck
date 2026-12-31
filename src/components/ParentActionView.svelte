<script lang="ts">
	import type { Action } from "$lib/Action";
	import type { PresetPayload } from "$lib/actionSections";
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { Profile } from "$lib/Profile";

	import Trash from "phosphor-svelte/lib/Trash";
	import Key from "./Key.svelte";

	import { t } from "$lib/i18n";
	import { copiedItem, inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { PRODUCT_NAME } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { onMount, tick } from "svelte";

	export let profile: Profile;

	let listEl: HTMLDivElement;
	onMount(() => {
		const first = listEl?.querySelector("[role='listitem']") as HTMLElement | null;
		first?.focus();
	});

	let children: ActionInstance[];
	$: children = profile.keys[$inspectedParentAction!.position]!.children!;
	let parentUuid: string;
	$: parentUuid = profile.keys[$inspectedParentAction!.position]!.action.uuid;
	let parentContext: string;
	$: parentContext = profile.keys[$inspectedParentAction!.position]!.context;
	let parentSettings: any;
	$: parentSettings = profile.keys[$inspectedParentAction!.position]!.settings;

	function handleDragOver(event: DragEvent) {
		event.preventDefault();
		if (event.dataTransfer?.types.includes("action")) event.dataTransfer.dropEffect = "copy";
	}

	async function addAction(action: Action, preset?: PresetPayload) {
		if (
			(parentUuid == "opendeck.multiaction" && !action.supported_in_multi_actions) ||
			(parentUuid == "opendeck.toggleaction" && (action.uuid == "opendeck.multiaction" || action.uuid == "opendeck.toggleaction"))
		) {
			return;
		}
		let response: ActionInstance | null = await invoke("create_instance", {
			context: $inspectedParentAction,
			action,
			settings: preset?.settings ?? null,
			states: preset?.states ?? null,
		});
		if (response) profile.keys[$inspectedParentAction!.position] = response;
	}

	async function handleDrop({ dataTransfer }: DragEvent) {
		if (dataTransfer?.getData("action")) {
			let action = JSON.parse(dataTransfer?.getData("action"));
			await addAction(action, dataTransfer.getData("preset") ? JSON.parse(dataTransfer.getData("preset")) : undefined);
		}
	}

	async function handlePaste() {
		if (!$copiedItem || $copiedItem.type != "action") return;
		await addAction($copiedItem.action, $copiedItem.preset);
	}

	async function removeInstance(index: number, refocus = false) {
		await invoke("remove_instance", { context: children[index].context });
		children.splice(index, 1);
		profile.keys[$inspectedParentAction!.position]!.children = children;

		if (index == 0) {
			profile.keys[$inspectedParentAction!.position]!.settings.delays?.splice(0, 1);
		} else {
			profile.keys[$inspectedParentAction!.position]!.settings.delays?.splice(index - 1, 1);
		}

		if (!refocus) return;

		await tick();
		const items = Array.from(listEl?.querySelectorAll("[role='listitem']") ?? []) as HTMLElement[];
		if (items.length == 0) return;

		const targetIndex = children.length == 0 ? 0 : Math.min(index, children.length - 1);
		for (let i = 0; i < items.length; i++) {
			items[i].tabIndex = i == targetIndex ? 0 : -1;
		}
		items[targetIndex]?.focus();
	}

	async function setDelay(index: number, event: Event) {
		const target = event.currentTarget as HTMLInputElement;
		const val = Math.max(0, parseInt(target.value) || 0);
		const settings = await invoke<any>("set_child_delay", { parentContext, index, delayMs: val });
		profile.keys[$inspectedParentAction!.position]!.settings = settings;
	}

	function handleListKeydown(event: KeyboardEvent) {
		if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
		const list = event.currentTarget as HTMLElement;
		const items = Array.from(list.querySelectorAll("[role='listitem']"));
		const currentIndex = items.indexOf(document.activeElement?.closest("[role='listitem']") as Element);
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
</script>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape") $inspectedParentAction = null;
	}}
/>

<div class="px-6 pt-5 pb-4 text-neutral-300 border-b border-white/[0.06]">
	<button class="sd-close float-right" on:click={() => ($inspectedParentAction = null)} aria-label={$t("settings.close")}
		><svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
			><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
		></button
	>
	<p class="sd-eyebrow">{PRODUCT_NAME}</p>
	<h1 class="mt-1 text-[20px] font-semibold tracking-[-0.01em] text-neutral-50">
		{parentUuid == "opendeck.toggleaction" ? $t("parent_action_view.toggle") : $t("parent_action_view.multi")}
	</h1>
</div>

<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
<div
	bind:this={listEl}
	class="flex flex-col h-128 pt-3 overflow-auto"
	on:click={() => ($inspectedInstance = null)}
	role="list"
	aria-label="{parentUuid == 'opendeck.toggleaction' ? $t('parent_action_view.toggle') : $t('parent_action_view.multi')} {$t('parent_action_view.children')}"
	on:keydown={handleListKeydown}
>
	{#each children as instance, index}
		<!-- svelte-ignore a11y-no-noninteractive-tabindex a11y-no-noninteractive-element-interactions -->
		<div
			class="sd-child flex flex-row items-center mx-4 my-1 rounded-2xl focus-within:outline-solid focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-sd-accent"
			class:my-2={parentUuid == "opendeck.toggleaction"}
			on:click|stopPropagation={() => ($inspectedInstance = instance.context)}
			on:focus|stopPropagation={() => ($inspectedInstance = instance.context)}
			on:keydown={(e) => {
				if (e.key == "Delete") removeInstance(index, true);
			}}
			role="listitem"
			tabindex={index == 0 ? 0 : -1}
		>
			<Key
				inslot={instance}
				context={null}
				active={false}
				scale={3 / 4}
				role="presentation"
				tabindex={-1}
				label={(parentUuid == "opendeck.toggleaction" ? $t("parent_action_view.toggle") : $t("parent_action_view.multi")) +
					" " +
					$t("parent_action_view.child") +
					" " +
					(index + 1)}
			/>
			<p class="ml-3 text-[15px] font-semibold text-neutral-100">{instance.action.name}</p>
			<button
				class="ml-auto mr-10"
				on:click|stopPropagation={() => removeInstance(index)}
				tabindex={-1}
				aria-label={$t("parent_action_view.remove", { name: instance.action.name })}
			>
				<Trash size="22" class="text-neutral-500 hover:text-red-400 transition-colors" />
			</button>
		</div>

		{#if parentUuid == "opendeck.multiaction" && index < children.length - 1}
			<div class="flex flex-row items-center gap-2 mx-14 my-1 px-3 py-1.5 w-max bg-white/[0.02] border border-dashed border-white/[0.12] rounded-full">
				<span class="text-xs text-neutral-400">{$t("parent_action_view.delay.label")}</span>
				<input
					type="number"
					min="0"
					max="300000"
					step="100"
					value={parentSettings?.delays?.[index] ?? 100}
					on:input={(e) => setDelay(index, e)}
					class="no-spinner sd-field w-20 px-1 py-0.5 text-center text-sm"
					aria-label={$t("parent_action_view.delay.aria", { name: children[index + 1].action.name })}
				/>
				<span class="text-xs text-neutral-500">ms</span>
			</div>
		{/if}
	{/each}
	<!-- svelte-ignore a11y-no-noninteractive-tabindex a11y-no-noninteractive-element-interactions -->
	<div
		class="sd-dropzone flex flex-row items-center mx-4 mt-2 mb-4 p-3 rounded-2xl focus-within:outline-solid focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-sd-accent"
		on:dragover={handleDragOver}
		on:drop={handleDrop}
		on:click={() => ($inspectedInstance = null)}
		on:focus={() => ($inspectedInstance = null)}
		on:keydown={(e) => {
			if ((e.ctrlKey || e.metaKey) && e.key == "v") handlePaste();
		}}
		role="listitem"
		tabindex={children.length == 0 ? 0 : -1}
		aria-label={$t("parent_action_view.drag_copy")}
	>
		<img src="/cube.png" class="m-2 w-20 rounded-xl opacity-80" alt="" />
		<p class="ml-4 text-[14px] text-neutral-400">{$t("parent_action_view.drag_paste")}</p>
	</div>
</div>

<style>
	.sd-child {
		background: linear-gradient(180deg, rgb(255 255 255 / 0.04), rgb(255 255 255 / 0.015));
		border: 1px solid var(--sd-hairline);
		transition:
			border-color 140ms var(--sd-ease),
			background-color 140ms var(--sd-ease);
	}
	.sd-child:hover {
		border-color: rgb(34 226 126 / 0.28);
	}
	.sd-dropzone {
		background: rgb(34 226 126 / 0.025);
		border: 1.5px dashed rgb(34 226 126 / 0.28);
		transition:
			background-color 140ms var(--sd-ease),
			border-color 140ms var(--sd-ease);
	}
	.sd-dropzone:hover {
		background: rgb(34 226 126 / 0.06);
		border-color: rgb(34 226 126 / 0.5);
	}
	:global(.no-spinner::-webkit-outer-spin-button),
	:global(.no-spinner::-webkit-inner-spin-button) {
		-webkit-appearance: none;
		margin: 0;
	}
	:global(.no-spinner[type="number"]) {
		-moz-appearance: textfield;
		appearance: textfield;
	}
</style>
