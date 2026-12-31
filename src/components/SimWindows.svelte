<script lang="ts">
	// Sim Deck 2.16.0: Settings → Sim windows. Which window each sim page types into.
	// 2.16.5: Pick window (choose the exact window of a sim that opens a launcher and a game).
	import { settings } from "$lib/settings";

	import { invoke } from "@tauri-apps/api/core";
	import { onDestroy, onMount } from "svelte";

	type SimLink = { exe: string; title: string; linked_at: number; source: string; class?: string; picked?: boolean };
	type WinRow = {
		hwnd: number;
		exe: string;
		title: string;
		class: string;
		width: number;
		height: number;
		minimized: boolean;
		launcher: boolean;
		usable: boolean;
	};
	type SimRow = {
		group: string;
		name: string;
		pages: string[];
		link: SimLink | null;
		guess_exes: string[];
		guess_titles: string[];
		verified: boolean;
		found: string | null;
		found_by: "linked_picked" | "linked_exe" | "linked_title" | "builtin_exe" | "builtin_title" | null;
	};

	const COUNTDOWN = 5;
	let rows: SimRow[] = [];
	let linking: string | null = null;
	let countdown = 0;
	let error: { group: string; message: string } | null = null;
	let timer: ReturnType<typeof setInterval> | undefined;

	async function refresh() {
		rows = await invoke<SimRow[]>("sim_links_list");
	}
	onMount(() => {
		refresh();
		timer = setInterval(() => !linking && refresh(), 4000);
	});
	onDestroy(() => clearInterval(timer));

	async function link(group: string) {
		linking = group;
		error = null;
		countdown = COUNTDOWN;
		const tick = setInterval(() => (countdown = Math.max(0, countdown - 1)), 1000);
		try {
			await invoke("sim_link_capture", { group, delaySecs: COUNTDOWN });
		} catch (e) {
			error = { group, message: String(e) };
		} finally {
			clearInterval(tick);
			linking = null;
			await refresh();
		}
	}

	// Pick window: list what is open, let the user choose, save the rule.
	let picking: string | null = null;
	let windows: WinRow[] = [];
	let chosen: WinRow | null = null;
	let titleRule = "";
	let matchClass = true;
	let pickError = "";

	async function openPicker(group: string) {
		picking = group;
		chosen = null;
		pickError = "";
		await reloadWindows();
	}
	async function reloadWindows() {
		if (!picking) return;
		windows = await invoke<WinRow[]>("sim_windows_list", { group: picking });
		if (chosen && !windows.some((w) => w.hwnd === chosen?.hwnd)) chosen = null;
	}
	function choose(w: WinRow) {
		chosen = w;
		titleRule = w.title.split(" - ")[0].trim() || w.title;
		matchClass = !!w.class;
		pickError = "";
	}
	async function savePick() {
		if (!picking || !chosen) return;
		try {
			await invoke("sim_pick_window", { group: picking, hwnd: chosen.hwnd, title: titleRule, matchClass });
			picking = null;
			chosen = null;
			await refresh();
		} catch (e) {
			pickError = String(e);
			await reloadWindows();
		}
	}
	$: visible = windows.filter((w) => w.usable);
	const size = (w: WinRow) => (w.width && w.height ? `${w.width}×${w.height}` : "");

	async function unlink(group: string) {
		await invoke("sim_unlink", { group });
		await refresh();
	}

	const how = (r: SimRow) =>
		({
			linked_picked: "the window you picked",
			linked_exe: "your link",
			linked_title: "your link (title)",
			builtin_exe: "built-in guess",
			builtin_title: "built-in guess (title)",
		})[r.found_by ?? "builtin_exe"];
</script>

{#if $settings}
	<p class="sd-eyebrow mb-2 px-1" id="sim-windows">Sim windows</p>
	<div class="sd-card divide-y divide-white/[0.05]! mb-5">
		<div class="sd-row">
			<label for="settings-autofocus_sim" class="sd-row-label">Bring the sim to the front before each command</label>
			<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.autofocus_sim} id="settings-autofocus_sim" />
		</div>
		<div class="px-4 py-3 text-[11.5px] text-neutral-500">
			When you press a command key on a sim page (GSPro, PurePlay, …), Sim Deck switches to that sim's window first, so the command lands even if you clicked
			into another window. If the sim isn't running, the key flashes and nothing is typed. If a sim opens two windows (a launcher and the game), use <b
				>Pick window</b
			>
			to choose the right one. Or click into the sim and press a
			<b>Link to Sim</b> key (add one from the action list), or use <b>Click window</b> below and click into the sim during the countdown.
		</div>
		{#each rows as r (r.group)}
			<div class="px-4 py-2.5 flex flex-row flex-wrap items-center gap-3">
				<div class="min-w-0 grow basis-0">
					<p class="text-[13px] text-neutral-100">{r.name}</p>
					<p class="text-[11.5px] text-neutral-500 truncate">
						{#if r.link}
							{r.link.picked ? "Window" : "Linked to"} <b class="text-neutral-300">{r.link.exe}</b>{#if r.link.picked}
								{r.link.title ? ` · title has “${r.link.title}”` : " · any title"}{r.link.class ? ` · type ${r.link.class}` : ""}
							{/if}{r.link.source === "auto" ? " (learned automatically)" : ""}
						{:else if r.guess_exes.length || r.guess_titles.length}
							Not linked · built-in guess: {[...r.guess_exes, ...r.guess_titles.map((t) => `"${t}"`)].join(", ")}{r.verified ? "" : " (unverified)"}
						{:else}
							Not linked
						{/if}
					</p>
					<p class="text-[11px] truncate" class:text-sd-accent={!!r.found} class:text-neutral-600={!r.found}>
						{r.found ? `Running: ${r.found} · via ${how(r)}` : "Not running"}
					</p>
					{#if error?.group === r.group}
						<p class="text-[11.5px] text-amber-300">{error.message}</p>
					{/if}
				</div>
				{#if linking === r.group}
					<span class="text-[12px] text-sd-accent whitespace-nowrap">Click into {r.name}… {countdown}</span>
				{:else}
					<button class="sd-btn h-7 px-3 text-[12px]" disabled={!!linking} on:click={() => openPicker(r.group)}>Pick window</button>
					<button class="sd-btn-ghost h-7 px-2 text-[12px]" disabled={!!linking} title="Click into the sim within 5 seconds" on:click={() => link(r.group)}
						>Click window</button
					>
					{#if r.link}
						<button class="sd-btn-ghost h-7 px-2 text-[12px]" disabled={!!linking} on:click={() => unlink(r.group)}>Unlink</button>
					{/if}
				{/if}
			</div>
			{#if picking === r.group}
				<div class="px-4 pb-3 -mt-1 w-full basis-full" data-testid="window-picker">
					<div class="flex flex-row items-center gap-2 mb-2">
						<span class="text-[12px] text-neutral-300 grow">Choose the window to use for {r.name}. Pick the game, not its launcher.</span>
						<button class="sd-btn-ghost h-7 px-2 text-[12px]" on:click={reloadWindows}>Refresh</button>
						<button class="sd-btn-ghost h-7 px-2 text-[12px]" on:click={() => (picking = null)}>Cancel</button>
					</div>
					<div class="max-h-56 overflow-y-auto rounded border border-white/[0.06]">
						{#each visible as w (w.hwnd)}
							<button
								class="w-full text-left px-3 py-1.5 flex flex-row items-baseline gap-2 border-b border-white/[0.04] hover:bg-white/[0.04]"
								class:sd-sel={chosen?.hwnd === w.hwnd}
								on:click={() => choose(w)}
							>
								<span class="text-[12.5px] text-neutral-100 truncate grow">{w.title}</span>
								<span class="text-[11px] text-neutral-400 whitespace-nowrap">{w.exe}</span>
								<span class="text-[11px] text-neutral-500 whitespace-nowrap">{size(w)}{w.minimized ? " · minimised" : ""}</span>
								{#if w.launcher}<span class="text-[10.5px] text-amber-300 whitespace-nowrap">looks like a launcher</span>{/if}
							</button>
						{:else}
							<p class="px-3 py-2 text-[12px] text-neutral-500">No windows found. Start the sim and press Refresh.</p>
						{/each}
					</div>
					{#if chosen}
						<div class="mt-2 flex flex-col gap-1.5 text-[12px] text-neutral-300">
							<label class="flex flex-row items-center gap-2">
								Title contains
								<input class="sd-field h-7 grow px-2 text-[12px]" bind:value={titleRule} placeholder="(any title)" />
							</label>
							<label class="flex flex-row items-center gap-2">
								<input type="checkbox" bind:checked={matchClass} disabled={!chosen.class} />
								Also match the window type <span class="text-neutral-500">({chosen.class || "unknown"})</span> — keeps the launcher out when it has the same name
							</label>
							<div class="flex flex-row items-center gap-2">
								<button class="sd-btn h-7 px-3 text-[12px]" on:click={savePick}>Use this window</button>
								<span class="text-[11px] text-neutral-500">Saved as a rule ({chosen.exe}), so it still works after the game restarts.</span>
							</div>
						</div>
					{/if}
					{#if pickError}<p class="mt-1 text-[11.5px] text-amber-300">{pickError}</p>{/if}
				</div>
			{/if}
		{/each}
		<div class="px-4 py-2.5 flex flex-row items-center">
			<span class="text-[11.5px] text-neutral-500 grow">Advanced: edit the built-in exe names and window titles (sim-targets.json).</span>
			<button class="sd-btn-ghost h-7 px-2 text-[12px]" on:click={() => invoke("sim_targets_open")}>Open file</button>
		</div>
	</div>
{/if}

<style>
	.sd-sel {
		background: rgba(34, 197, 94, 0.14);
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
</style>
