<script lang="ts">
	// Sim Deck 2.16.7: a short notice each time Sim Deck opens, telling the user where to
	// choose which window each sim's buttons control. It hides by itself after 4 seconds,
	// never blocks clicks elsewhere, and clicking it opens Settings at Sim windows.
	import { licenseView } from "$lib/license";
	import { deviceTestOpen } from "$lib/singletons";
	import { settingsOpenRequest } from "$lib/updates";
	import { onDestroy, onMount } from "svelte";

	const SHOW_MS = 4000;
	let visible = false;
	let done = false;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let deviceTestLaunch = false;
	let launchChecked = false;

	onMount(async () => {
		// The Device Test (--device-test) runs in this window for pre-ship checks; no tip there.
		try {
			const { invoke } = await import("@tauri-apps/api/core");
			deviceTestLaunch = await invoke<boolean>("device_test_launch_pending");
		} catch {
			deviceTestLaunch = false;
		}
		launchChecked = true;
	});

	// Wait until the license state is known and Sim Deck isn't locked behind activation,
	// so the tip is never hidden behind (or lost under) the activation screen.
	$: if (!done && launchChecked && $licenseView && !$licenseView.locked && !deviceTestLaunch && !$deviceTestOpen) show();

	function show() {
		done = true;
		visible = true;
		timer = setTimeout(() => (visible = false), SHOW_MS);
	}

	function openSimWindows() {
		visible = false;
		clearTimeout(timer);
		settingsOpenRequest.set(true);
		// Scroll Settings to the Sim windows card once the dialog is drawn.
		let tries = 0;
		const find = () => {
			const el = document.getElementById("sim-windows");
			if (el) el.scrollIntoView({ block: "start" });
			else if (++tries < 20) setTimeout(find, 100);
		};
		setTimeout(find, 100);
	}

	onDestroy(() => clearTimeout(timer));
</script>

{#if visible}
	<div class="fixed top-14 inset-x-0 flex justify-center z-50 pointer-events-none" aria-live="polite">
		<button class="sd-launch-tip pointer-events-auto" on:click={openSimWindows} data-testid="launch-tip">
			<span class="sd-launch-tip-badge">Tip</span>
			<span>Choose which window each sim's buttons control. Go to <b>Settings → Sim windows → Pick window</b>.</span>
		</button>
	</div>
{/if}

<style>
	.sd-launch-tip {
		display: flex;
		align-items: center;
		gap: 10px;
		max-width: 780px;
		padding: 9px 14px;
		border-radius: 12px;
		text-align: left;
		font-size: 12.5px;
		color: #e9fff3;
		background: rgb(16 30 22 / 0.96);
		border: 1px solid rgb(34 226 126 / 0.45);
		box-shadow: 0 10px 30px -10px rgb(0 0 0 / 0.8);
		cursor: pointer;
	}
	.sd-launch-tip b {
		font-weight: 600;
		color: #ffffff;
	}
	.sd-launch-tip-badge {
		flex: none;
		padding: 1px 7px;
		border-radius: 999px;
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: #0b1a12;
		background: rgb(34 226 126 / 0.9);
	}
</style>
