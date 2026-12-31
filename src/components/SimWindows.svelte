<script lang="ts">
	// Sim Deck 2.16.0: Settings → Sim windows. Which window each sim page types into.
	import { settings } from "$lib/settings";

	import { invoke } from "@tauri-apps/api/core";
	import { onDestroy, onMount } from "svelte";

	type SimLink = { exe: string; title: string; linked_at: number; source: string };
	type SimRow = {
		group: string;
		name: string;
		pages: string[];
		link: SimLink | null;
		guess_exes: string[];
		guess_titles: string[];
		verified: boolean;
		found: string | null;
		found_by: "linked_exe" | "linked_title" | "builtin_exe" | "builtin_title" | null;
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

	async function unlink(group: string) {
		await invoke("sim_unlink", { group });
		await refresh();
	}

	const how = (r: SimRow) =>
		({ linked_exe: "your link", linked_title: "your link (title)", builtin_exe: "built-in guess", builtin_title: "built-in guess (title)" })[
			r.found_by ?? "builtin_exe"
		];
</script>

{#if $settings}
	<p class="sd-eyebrow mb-2 px-1">Sim windows</p>
	<div class="sd-card divide-y divide-white/[0.05]! mb-5">
		<div class="sd-row">
			<label for="settings-autofocus_sim" class="sd-row-label">Bring the sim to the front before each command</label>
			<input type="checkbox" class="sd-switch ml-auto" bind:checked={$settings.autofocus_sim} id="settings-autofocus_sim" />
		</div>
		<div class="px-4 py-3 text-[11.5px] text-neutral-500">
			When you press a command key on a sim page (GSPro, PurePlay, …), Sim Deck switches to that sim's window first, so the command lands even if you clicked
			into another window. If the sim isn't running, the key flashes and nothing is typed. To teach Sim Deck the right window, click into the sim and press a <b
				>Link to Sim</b
			>
			key (add one from the action list), or use <b>Link</b> below and click into the sim during the countdown.
		</div>
		{#each rows as r (r.group)}
			<div class="px-4 py-2.5 flex flex-row items-center gap-3">
				<div class="min-w-0 grow">
					<p class="text-[13px] text-neutral-100">{r.name}</p>
					<p class="text-[11.5px] text-neutral-500 truncate">
						{#if r.link}
							Linked to <b class="text-neutral-300">{r.link.exe}</b>{r.link.source === "auto" ? " (learned automatically)" : ""}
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
					<button class="sd-btn h-7 px-3 text-[12px]" disabled={!!linking} on:click={() => link(r.group)}>{r.link ? "Relink" : "Link"}</button>
					{#if r.link}
						<button class="sd-btn-ghost h-7 px-2 text-[12px]" disabled={!!linking} on:click={() => unlink(r.group)}>Unlink</button>
					{/if}
				{/if}
			</div>
		{/each}
		<div class="px-4 py-2.5 flex flex-row items-center">
			<span class="text-[11.5px] text-neutral-500 grow">Advanced: edit the built-in exe names and window titles (sim-targets.json).</span>
			<button class="sd-btn-ghost h-7 px-2 text-[12px]" on:click={() => invoke("sim_targets_open")}>Open file</button>
		</div>
	</div>
{/if}

<style>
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
