<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";

	import { t } from "$lib/i18n";
	import { getWebserverUrl, getWebSocketPort } from "$lib/ports";
	import { inspectedInstance, inspectorEpoch, slotKey } from "$lib/propertyInspector";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";

	import SimTunerKeySettings from "./SimTunerKeySettings.svelte";

	// Sim Tuner shortcut keys have settings but no property inspector in the Golf Deck Strip plugin; Sim Deck edits them.
	const ST_KEY_UUID = "com.simtuner.golfdeck.strip.st.key";

	let iframes: { [context: string]: HTMLIFrameElement } = {};
	let iframeContainer: HTMLDivElement;
	let iframeClosePopup: HTMLButtonElement;
	let iframePopupsOpen: string[] = [];

	export let device: DeviceInfo;
	export let profile: Profile;

	async function iframeOnLoad(event: Event, instance: ActionInstance) {
		const iframe = iframes[instance.context] ?? event.target;
		const split = instance.context.split(".");

		const position = parseInt(split[3]);
		let coordinates: { row: number; column: number };
		if (split[2] == "Encoder") {
			coordinates = { row: 0, column: position };
		} else {
			coordinates = { row: Math.floor(position / device.columns), column: position % device.columns };
		}

		if (instance == null || !iframe?.src || !iframe.src.startsWith(getWebserverUrl())) return;
		const info = JSON.stringify(await invoke("make_info", { plugin: instance.action.plugin }));

		iframe?.contentWindow?.postMessage(
			{
				event: "connect",
				payload: [
					getWebSocketPort(),
					instance.context,
					"registerPropertyInspector",
					info,
					JSON.stringify({
						action: instance.action.uuid,
						context: instance.context,
						device: split[0],
						payload: {
							settings: instance.settings,
							coordinates,
							controller: split[2],
							state: instance.current_state,
							isInMultiAction: parseInt(split[4]) != 0,
						},
					}),
				],
			},
			getWebserverUrl(),
		);
	}

	const closePopup = (context: string) => {
		const iframe = iframes[context];
		if (iframe) {
			iframe.style.position = "";
			iframe.style.left = "";
			iframe.style.top = "";
			iframe.style.width = "100%";
			iframe.style.height = "100%";
			iframe.style.display = $inspectedInstance == context ? "block" : "none";
			iframe.contentWindow?.postMessage({ event: "windowClosed" }, getWebserverUrl());
		}

		iframePopupsOpen = iframePopupsOpen.filter((e) => e != context);

		if (iframePopupsOpen.length == 0) {
			iframeContainer.style.position = "";
			iframeContainer.style.width = "";
			iframeContainer.style.height = "";
			iframeContainer.style.padding = "";
			iframeContainer.style.zIndex = "0";
			iframeContainer.style.maxHeight = "";

			iframeClosePopup.style.display = "none";
		}
	};

	window.addEventListener("message", ({ data }) => {
		if (data.event == "windowOpened") {
			const iframe = iframes[data.payload];
			iframe.style.position = "absolute";
			iframe.style.left = "36px";
			iframe.style.top = "36px";
			iframe.style.width = "calc(100% - 72px)";
			iframe.style.height = "calc(100% - 72px)";
			iframe.style.display = "block";

			iframePopupsOpen.push(data.payload);

			iframeContainer.style.position = "absolute";
			iframeContainer.style.width = "100%";
			iframeContainer.style.height = "100%";
			iframeContainer.style.padding = "36px";
			iframeContainer.style.zIndex = "20";
			iframeContainer.style.maxHeight = "100vh";

			iframeClosePopup.style.display = "block";
		} else if (data.event == "windowClosed") {
			closePopup(data.payload);
		} else if (data.event == "openUrl") {
			invoke("open_url", { url: data.payload });
		} else if (data.event == "fetch") {
			function combineUint8Arrays(arrays: Uint8Array[]): Uint8Array {
				const totalLength = arrays.reduce((acc, curr) => acc + curr.length, 0);
				let mergedArray = new Uint8Array(totalLength);
				let offset = 0;

				arrays.forEach((item) => {
					mergedArray.set(item, offset);
					offset += item.length;
				});

				return mergedArray;
			}

			window
				// @ts-expect-error
				.fetchCORS(...data.payload.args)
				.then(async (response: Response) => {
					const chunks = [];
					if (response.body) {
						const reader = response.body.getReader();
						while (true) {
							const { done, value } = await reader.read();
							if (done) break;
							chunks.push(value);
						}
					}
					const body = combineUint8Arrays(chunks);

					iframes[data.payload.context]?.contentWindow?.postMessage(
						{
							event: "fetchResponse",
							payload: {
								id: data.payload.id,
								response: {
									url: response.url,
									body,
									headers: response.headers.entries().toArray(),
									status: response.status,
									statusText: response.statusText,
								},
							},
						},
						getWebserverUrl(),
					);
				})
				.catch((error: any) => {
					iframes[data.payload.context]?.contentWindow?.postMessage({ event: "fetchError", payload: { id: data.payload.id, error } }, getWebserverUrl());
				});
		}
	});

	const nonNull = <T,>(o: T | null): o is T => o != null;
	$: instances = profile.keys
		.filter(nonNull)
		.reduce((prev, current) => prev.concat(current.children ? [current, ...current.children] : current), [] as ActionInstance[])
		.concat(profile.sliders.filter(nonNull))
		.concat(profile.infobars.filter(nonNull));

	// Header details for the inspected key (display only).
	$: inspected = typeof $inspectedInstance == "string" ? instances.find((instance) => instance.context == $inspectedInstance) : undefined;
	$: inspectedSlot = (() => {
		const value = $inspectedInstance;
		if (!value) return "";
		let controller: string, position: number;
		if (typeof value == "string") {
			const split = value.split(".");
			if (split.length < 5) return "";
			controller = split[split.length - 3];
			position = parseInt(split[split.length - 2]);
		} else {
			controller = value.controller;
			position = value.position;
		}
		if (controller == "Encoder") return `${$t("device_view.encoder")} ${position + 1}`;
		if (controller != "Keypad" || !device.columns) return "";
		if (position >= device.rows * device.columns) return `${$t("device_view.touchpoint")} ${position - device.rows * device.columns + 1}`;
		return `${$t("device_view.key")} ${String.fromCharCode(65 + Math.floor(position / device.columns))}${(position % device.columns) + 1}`;
	})();

	listen("plugin_reloaded", ({ payload }: { payload: string }) => {
		for (const instance of instances) {
			if (instance.action.plugin == payload && iframes[instance.context]) {
				iframes[instance.context].src += "";
				if ($inspectedInstance == instance.context) {
					invoke("switch_property_inspector", { new: instance.context });
				}
			}
		}
	});
</script>

<svelte:window
	on:keydown={(event) => {
		if (event.key == "Escape" && iframePopupsOpen.length > 0) {
			closePopup(iframePopupsOpen[iframePopupsOpen.length - 1]);
		}
	}}
/>

<div class="sd-inspector-head flex flex-row items-center gap-2.5 shrink-0 h-9 mx-2 px-3 rounded-t-xl">
	{#if inspected}
		<img
			src={!inspected.action.icon.startsWith("opendeck/") ? getWebserverUrl(inspected.action.icon) : inspected.action.icon.replace("opendeck", "")}
			alt=""
			class="w-5 h-5 rounded-[5px] bg-black shadow-[0_0_0_1px_rgb(255_255_255/0.1)]"
		/>
		<span class="text-[13px] font-semibold text-neutral-100 truncate">{inspected.action.name}</span>
	{:else}
		<span class="grid place-items-center w-5 h-5 rounded-[5px] border border-dashed border-white/15 text-neutral-500" aria-hidden="true">
			<svg width="12" height="12" viewBox="0 0 12 12" fill="none"><path d="M6 2v8M2 6h8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" /></svg
			>
		</span>
		<span class="text-[13px] font-semibold text-neutral-300">{$inspectedInstance ? $t("property_inspector.empty_key") : $t("property_inspector.title")}</span>
	{/if}
	{#if inspectedSlot}
		<span class="sd-slot-chip px-2 py-0.5 rounded-md text-[11px] font-semibold tabular-nums tracking-wide text-sd-accent">{inspectedSlot}</span>
	{/if}
</div>
<div class="sd-inspector grow min-h-48 max-h-80 mx-2 mb-2 overflow-auto rounded-b-xl" bind:this={iframeContainer}>
	<button
		bind:this={iframeClosePopup}
		on:click={() => closePopup(iframePopupsOpen[iframePopupsOpen.length - 1])}
		class="sd-close absolute top-2 right-2 z-10 hidden py-[9px]"
		aria-label={$t("settings.close")}
	>
		<svg class="block mx-auto" width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true"
			><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg
		>
	</button>
	{#if inspected && !inspected.action.property_inspector && inspected.action.uuid == ST_KEY_UUID}
		{#key inspected.context}
			<SimTunerKeySettings instance={inspected} {device} />
		{/key}
	{:else if !inspected?.action.property_inspector}
		<div class="flex flex-col items-center justify-center h-full min-h-40 px-6 text-center select-none">
			{#if !$inspectedInstance}
				<svg width="44" height="44" viewBox="0 0 44 44" fill="none" aria-hidden="true" class="mb-3">
					<rect x="1" y="1" width="42" height="42" rx="12" stroke="rgb(255 255 255 / 0.1)" stroke-width="1.2" />
					{#each [0, 1, 2] as c}
						{#each [0, 1] as r}
							<rect
								x={8.5 + c * 9.5}
								y={13 + r * 9.5}
								width="7.5"
								height="7.5"
								rx="2"
								fill={c == 1 && r == 0 ? "rgb(34 226 126 / 0.9)" : "rgb(255 255 255 / 0.1)"}
							/>
						{/each}
					{/each}
				</svg>
				<p class="text-[13px] font-semibold text-neutral-200">{$t("property_inspector.empty.title")}</p>
				<p class="mt-1 max-w-80 text-[12px] leading-relaxed text-neutral-500">{$t("property_inspector.empty.hint")}</p>
			{:else}
				<p class="text-[12.5px] text-neutral-500">{inspected ? $t("property_inspector.no_settings") : $t("property_inspector.empty.hint")}</p>
			{/if}
		</div>
	{/if}
	{#each instances as instance (`${instance.context}#${$inspectorEpoch[slotKey(instance.context)] ?? 0}`)}
		{#if instance.action.property_inspector}
			<iframe
				title={$t("property_inspector.title")}
				class="w-full h-full hidden"
				class:block!={$inspectedInstance == instance.context}
				src={getWebserverUrl(instance.action.property_inspector + "|opendeck_property_inspector")}
				name={instance.context}
				bind:this={iframes[instance.context]}
				on:load={(event) => iframeOnLoad(event, instance)}
			/>
		{/if}
	{/each}
</div>

<style>
	.sd-inspector-head {
		background: linear-gradient(180deg, #16181c, #121417);
		border: 1px solid var(--sd-hairline);
		border-bottom-color: rgb(255 255 255 / 0.05);
		box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.05);
	}
	.sd-inspector {
		background: #111316;
		border: 1px solid var(--sd-hairline);
		border-top: 0;
		box-shadow: 0 18px 40px -20px rgb(0 0 0 / 0.8);
	}
	/* Plugin pop-out window (window.open): the container is switched to an absolute overlay by inline styles. */
	:global(.sd-inspector[style*="absolute"]) {
		margin: 0;
		border: 0;
		border-radius: 0;
		background: rgb(6 7 8 / 0.82);
		-webkit-backdrop-filter: blur(8px);
		backdrop-filter: blur(8px);
	}
	:global(.sd-inspector[style*="absolute"] iframe[style*="absolute"]) {
		border-radius: 16px;
		border: 1px solid var(--sd-hairline-strong);
		box-shadow: 0 30px 80px -20px rgb(0 0 0 / 0.85);
	}
	.sd-inspector :global(iframe) {
		color-scheme: dark;
		background: #111316;
	}
	.sd-slot-chip {
		background: rgb(34 226 126 / 0.1);
		box-shadow: inset 0 0 0 1px rgb(34 226 126 / 0.25);
	}
</style>
