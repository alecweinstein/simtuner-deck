<script lang="ts">
	import Popup from "./Popup.svelte";

	import {
		ALL_POSITIONS,
		COLOURS,
		GOLF_HOME,
		MAIN_POSITIONS,
		NO_SIM_CHECKS,
		STRIP_POSITIONS,
		keyLabel,
		keyNumber,
		keyTestImage,
		numberedImage,
		overall,
		simAutoChecksPassed,
		simFailures,
		simPassed,
		solidImage,
		stripNumber,
		updateSimChecks,
		type SimChecks,
		type SimStatus,
		type Verdict,
	} from "$lib/deviceTest";
	import { deviceTestOpen } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";
	import { listen } from "@tauri-apps/api/event";
	import { onDestroy, onMount } from "svelte";

	type TestDevice = {
		id: string;
		model: string;
		vid_pid: string;
		serial: string;
		usb_revision: string;
		usb_strings: string;
		registered: boolean;
		rows: number;
		columns: number;
		selected_profile: string;
	};
	type Step = "pick" | "screen" | "keys" | "brightness" | "sim" | "summary";

	const STEPS: { id: Step; label: string }[] = [
		{ id: "pick", label: "Device" },
		{ id: "screen", label: "Screens" },
		{ id: "keys", label: "Keys" },
		{ id: "brightness", label: "Brightness" },
		{ id: "sim", label: "Runs Sim Deck" },
		{ id: "summary", label: "Summary" },
	];

	let devices: TestDevice[] = [];
	let selectedId = "";
	let step: Step = "pick";
	let busy = false;
	let errorText = "";

	let results: { screen: Verdict; keys: Verdict; brightness: Verdict; sim: Verdict } = {
		screen: "NOT RUN",
		keys: "NOT RUN",
		brightness: "NOT RUN",
		sim: "NOT RUN",
	};
	let notes: string[] = [];
	let originalProfile = "";
	let restoredProfile = "";
	let logPath = "";
	let overallVerdict: Verdict = "NOT RUN";
	let sessionOpen = false;

	$: device = devices.find((d) => d.id === selectedId) ?? null;
	$: if ($deviceTestOpen && step === "pick" && !selectedId && devices.length > 0) selectedId = (devices.find((d) => d.registered) ?? devices[0]).id;

	// ---- device list ------------------------------------------------------------------------
	async function refreshDevices() {
		try {
			devices = await invoke<TestDevice[]>("device_test_list");
			if (selectedId && !devices.some((d) => d.id === selectedId)) selectedId = "";
		} catch (error) {
			errorText = String(error);
		}
	}

	let pollTimer: ReturnType<typeof setInterval> | undefined;
	let pingTimer: ReturnType<typeof setInterval> | undefined;
	let unlisten: (() => void)[] = [];

	onMount(async () => {
		unlisten.push(await listen("open_device_test", () => openTest()));
		unlisten.push(
			await listen<{ device: string; position: number; down: boolean }>("device_test_key", ({ payload }) => {
				if (payload.device === selectedId && payload.down) onKey(payload.position);
			}),
		);
		if (await invoke<boolean>("device_test_take_launch_flag")) openTest();
		pollTimer = setInterval(async () => {
			if (!$deviceTestOpen) return;
			await refreshDevices();
			if (sessionOpen && step !== "summary" && step !== "pick" && selectedId && !device?.registered) {
				notes.push("deck disconnected or lost during the test");
				await abortToSummary();
			}
		}, 2500);
		pingTimer = setInterval(() => {
			if (sessionOpen && selectedId) invoke("device_test_ping", { device: selectedId });
		}, 5000);
	});

	onDestroy(() => {
		clearInterval(pollTimer);
		clearInterval(pingTimer);
		unlisten.forEach((u) => u());
		if (sessionOpen && selectedId) invoke("device_test_finish", { device: selectedId });
	});

	async function openTest() {
		resetRun();
		$deviceTestOpen = true;
		await refreshDevices();
	}

	function resetRun() {
		step = "pick";
		results = { screen: "NOT RUN", keys: "NOT RUN", brightness: "NOT RUN", sim: "NOT RUN" };
		notes = [];
		logPath = "";
		overallVerdict = "NOT RUN";
		restoredProfile = "";
		errorText = "";
		simChecks = { ...NO_SIM_CHECKS };
		simStatus = null;
		sessionOpen = false;
		screenIndex = 0;
		problemOpen = false;
		pressed = new Set();
	}

	// ---- helpers ----------------------------------------------------------------------------
	const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

	async function drawAll(imageFor: (position: number) => string | null) {
		const images = ALL_POSITIONS.map((position) => ({ position, image: imageFor(position) }));
		await invoke("device_test_images", { device: selectedId, images });
	}

	async function guard(work: () => Promise<void>) {
		busy = true;
		errorText = "";
		try {
			await work();
		} catch (error) {
			errorText = String(error);
		} finally {
			busy = false;
		}
	}

	// ---- start / finish ---------------------------------------------------------------------
	async function startTest() {
		if (!device) return;
		await guard(async () => {
			resetRun();
			const info = await invoke<{ original_profile: string; brightness: number }>("device_test_start", { device: selectedId });
			originalProfile = info.original_profile;
			sessionOpen = true;
			await beginScreens();
		});
	}

	async function recordNotRegistered() {
		if (!device) return;
		results = { screen: "NOT RUN", keys: "NOT RUN", brightness: "NOT RUN", sim: "FAIL" };
		notes = ["deck is connected over USB but Sim Deck did not register it"];
		await finishSummary(false);
	}

	/** Restores the deck's normal page and leaves the test. */
	async function endSession(): Promise<void> {
		clearInterval(simTimer);
		if (!sessionOpen) return;
		sessionOpen = false;
		try {
			await invoke("device_test_finish", { device: selectedId });
			const current = (await invoke<{ id: string }>("get_selected_profile", { device: selectedId })).id;
			const target = originalProfile && originalProfile !== "Default" ? originalProfile : GOLF_HOME;
			if (current !== target) {
				await invoke("device_test_switch_profile", { device: selectedId, profile: target });
				await sleep(900);
			}
			restoredProfile = target;
		} catch (error) {
			errorText = `Could not restore the deck's page: ${error}`;
		}
	}

	async function finishSummary(restore = true) {
		if (restore) await endSession();
		step = "summary";
		overallVerdict = overall([results.screen, results.keys, results.brightness, results.sim]);
		if (!device) return;
		try {
			logPath = await invoke<string>("device_test_save_record", {
				record: {
					model: device.model,
					vid_pid: device.vid_pid,
					serial: device.serial,
					device_id: device.id,
					usb_revision: device.usb_revision,
					screen_check: results.screen,
					key_check: results.keys,
					brightness_check: results.brightness,
					runs_sim_deck: results.sim,
					overall: overallVerdict,
					notes: notes.join("; "),
				},
			});
		} catch (error) {
			errorText = String(error);
		}
	}

	async function abortToSummary() {
		for (const k of ["screen", "keys", "brightness", "sim"] as const) if (results[k] === "NOT RUN") results[k] = "FAIL";
		await finishSummary(true);
	}

	async function closeTest() {
		await endSession();
		$deviceTestOpen = false;
		resetRun();
	}

	// ---- 1. screens -------------------------------------------------------------------------
	const PATTERNS = [...COLOURS.map((c) => c.name), "Numbers"];
	let screenIndex = 0;
	let problemOpen = false;
	let problemText = "";
	$: pattern = PATTERNS[screenIndex];

	async function beginScreens() {
		step = "screen";
		screenIndex = 0;
		await showPattern();
	}

	async function showPattern() {
		const current = PATTERNS[screenIndex];
		const colour = COLOURS.find((c) => c.name === current);
		if (colour) {
			await drawAll(() => solidImage(colour.css));
		} else {
			await drawAll((position) => numberedImage(keyNumber(position) ? String(keyNumber(position)) : `S${stripNumber(position)}`));
		}
	}

	async function screenOk() {
		await guard(async () => {
			if (screenIndex < PATTERNS.length - 1) {
				screenIndex += 1;
				await showPattern();
				return;
			}
			if (results.screen !== "FAIL") results.screen = "PASS";
			await beginKeys();
		});
	}

	async function screenProblem() {
		await guard(async () => {
			results.screen = "FAIL";
			notes.push(`screens, ${pattern}: ${problemText.trim() || "problem reported"}`);
			problemOpen = false;
			problemText = "";
			if (screenIndex < PATTERNS.length - 1) {
				screenIndex += 1;
				await showPattern();
			} else {
				await beginKeys();
			}
		});
	}

	// ---- 2. keys ----------------------------------------------------------------------------
	let pressed = new Set<number>();
	$: mainPassed = MAIN_POSITIONS.filter((p) => pressed.has(p)).length;

	async function beginKeys() {
		step = "keys";
		pressed = new Set();
		await invoke("device_test_take_presses", { device: selectedId });
		await drawAll((position) => (keyNumber(position) ? keyTestImage(String(keyNumber(position)), "waiting") : solidImage("#000000")));
	}

	async function onKey(position: number) {
		if (step !== "keys" || pressed.has(position)) return;
		pressed.add(position);
		pressed = pressed;
		const number = keyNumber(position);
		await invoke("device_test_images", {
			device: selectedId,
			images: [{ position, image: number ? keyTestImage(String(number), "passed") : keyTestImage(`S${stripNumber(position)}`, "passed") }],
		}).catch(() => {});
		if (mainPassed === MAIN_POSITIONS.length) {
			results.keys = "PASS";
			await sleep(900);
			if (step === "keys") await beginBrightness();
		}
	}

	async function keysGiveUp() {
		const missing = MAIN_POSITIONS.filter((p) => !pressed.has(p)).map((p) => keyNumber(p));
		results.keys = "FAIL";
		notes.push(`keys not detected: ${missing.join(" ")}`);
		await guard(beginBrightness);
	}

	// ---- 3. brightness ----------------------------------------------------------------------
	let sweeping = false;
	let sweepLevel = 100;

	async function beginBrightness() {
		step = "brightness";
		await drawAll(() => solidImage("#ffffff"));
		await sweep();
	}

	async function sweep() {
		sweeping = true;
		try {
			const down = Array.from({ length: 20 }, (_, i) => 100 - i * 5);
			const up = [...down].reverse();
			for (const level of [...down, ...up, 100]) {
				sweepLevel = level;
				await invoke("device_test_brightness", { device: selectedId, value: level });
				await sleep(140);
			}
		} finally {
			sweeping = false;
		}
	}

	async function brightnessAnswer(ok: boolean) {
		results.brightness = ok ? "PASS" : "FAIL";
		if (!ok) notes.push("brightness did not sweep smoothly");
		await guard(beginSim);
	}

	// ---- 4. Runs Sim Deck -------------------------------------------------------------------
	let simStatus: SimStatus | null = null;
	let simChecks: SimChecks = { ...NO_SIM_CHECKS };
	let simTimer: ReturnType<typeof setInterval> | undefined;
	let simStarted = 0;
	let simAutoDeadline = 25_000;
	let simPressDeadline = 90_000;
	let simPressStart = 0;
	let switchedHome = false;
	let switchedBack = false;
	let simResult: "running" | "pass" | "fail" = "running";

	async function beginSim() {
		step = "sim";
		simResult = "running";
		simChecks = { ...NO_SIM_CHECKS };
		simStatus = null;
		switchedHome = false;
		switchedBack = false;
		simPressStart = 0;
		simStarted = Date.now();
		await invoke("device_test_brightness", { device: selectedId, value: 100 }).catch(() => {});
		await invoke("device_test_go_live", { device: selectedId });
		simTimer = setInterval(pollSim, 700);
	}

	async function pollSim() {
		if (step !== "sim" || simResult !== "running") return;
		let status: SimStatus;
		try {
			status = await invoke<SimStatus>("device_test_sim_status", { device: selectedId });
		} catch {
			return;
		}
		simStatus = status;
		simChecks = updateSimChecks(simChecks, status);

		if (!switchedHome && status.golf_home_exists && status.selected_profile !== GOLF_HOME) {
			switchedHome = true;
			await invoke("device_test_switch_profile", { device: selectedId, profile: GOLF_HOME }).catch(() => {});
		}
		if (simChecks.pageSwitched && !switchedBack && !simChecks.backOnHome) {
			switchedBack = true;
			await sleep(1200);
			await invoke("device_test_switch_profile", { device: selectedId, profile: GOLF_HOME }).catch(() => {});
		}
		if (simPassed(simChecks)) return finishSim(true);

		const elapsed = Date.now() - simStarted;
		if (!simAutoChecksPassed(simChecks)) {
			if (elapsed > simAutoDeadline) finishSim(false);
		} else {
			if (!simPressStart) simPressStart = Date.now();
			if (Date.now() - simPressStart > simPressDeadline) finishSim(false);
		}
	}

	function finishSim(ok: boolean) {
		clearInterval(simTimer);
		simResult = ok ? "pass" : "fail";
		results.sim = ok ? "PASS" : "FAIL";
		if (!ok) notes.push(`Runs Sim Deck failed: ${simFailures(simChecks).join(", ")}`);
	}

	async function simRetry() {
		clearInterval(simTimer);
		notes = notes.filter((n) => !n.startsWith("Runs Sim Deck failed"));
		await guard(async () => {
			await invoke("device_test_start", { device: selectedId });
			await beginSim();
		});
	}

	async function simDone() {
		clearInterval(simTimer);
		await guard(() => finishSummary(true));
	}

	// ---- on-screen deck ---------------------------------------------------------------------
	$: pressTarget = simStatus?.press_position ?? null;
	function cellText(position: number): string {
		const n = keyNumber(position);
		return n ? String(n) : `S${stripNumber(position)}`;
	}
	const verdictClass = (v: Verdict) => (v === "PASS" ? "text-sd-accent" : v === "FAIL" ? "text-red-400" : "text-neutral-400");
	$: summaryRows = [
		{ label: "Screens", verdict: results.screen },
		{ label: "Keys", verdict: results.keys },
		{ label: "Brightness", verdict: results.brightness },
		{ label: "Runs Sim Deck", verdict: results.sim },
	];
	$: simRows = [
		{ label: "Deck registered with Sim Deck", ok: simChecks.registered },
		{ label: "Device plugin running", ok: simChecks.devicePlugin },
		{ label: "Strip plugin connected", ok: simChecks.stripPlugin },
		{ label: "Golf Home page found" + (simStatus ? ` (${simStatus.golf_home_keys} keys)` : ""), ok: simChecks.golfHome },
		{ label: "Golf Home shown on the deck", ok: simChecks.golfHomeShown },
		{ label: "Strip tiles drawing live" + (simStatus ? ` (${simStatus.strip_tiles} tiles, ${simStatus.strip_images} draws)` : ""), ok: simChecks.liveTiles },
	];
	$: stepIndex = STEPS.findIndex((s) => s.id === step);
	const rowsOf = [0, 1, 2];
</script>

<Popup show={$deviceTestOpen} label="Sim Deck Device Test">
	<svelte:fragment slot="header">
		<div class="flex flex-row items-center justify-between gap-3 pb-3">
			<div class="flex flex-col">
				<span class="sd-eyebrow">Pre-ship check</span>
				<h2 class="sd-heading text-xl">Sim Deck Device Test</h2>
			</div>
			<button class="sd-btn" on:click={closeTest} disabled={busy}>{step === "summary" ? "Close" : "Cancel test"}</button>
		</div>
		<ol class="flex flex-row flex-wrap gap-1.5 pb-3 text-[12px]">
			{#each STEPS as s, i}
				<li
					class="px-2.5 py-1 rounded-full border {i === stepIndex
						? 'border-sd-accent text-sd-accent'
						: i < stepIndex
							? 'border-white/10 text-neutral-300'
							: 'border-white/5 text-neutral-500'}"
				>
					{i + 1}. {s.label}
				</li>
			{/each}
		</ol>
	</svelte:fragment>

	<div class="px-1 pb-4 flex flex-col gap-4 text-[13px]">
		{#if errorText}
			<p class="rounded-lg border border-red-400/40 bg-red-500/10 px-3 py-2 text-red-200">{errorText}</p>
		{/if}

		{#if step === "pick"}
			<p class="text-neutral-300">Plug in the deck(s) to test. Pick one, then press Start. The deck's normal page comes back when the test ends.</p>
			{#if devices.length === 0}
				<p class="sd-card p-4 text-neutral-400">No Sim Deck compatible device found yet. Plug one in; this list refreshes by itself.</p>
			{/if}
			<div class="flex flex-col gap-2">
				{#each devices as d}
					<label class="sd-card flex flex-row items-start gap-3 p-3 cursor-pointer {selectedId === d.id ? 'ring-1 ring-sd-accent' : ''}">
						<input type="radio" name="deck" value={d.id} bind:group={selectedId} class="mt-1" />
						<div class="flex flex-col gap-0.5">
							<span class="text-[14px] font-semibold text-neutral-100">{d.model}</span>
							<span class="text-neutral-400">USB {d.vid_pid} · serial {d.serial || "n/a"} · USB revision {d.usb_revision}</span>
							{#if d.usb_strings}<span class="text-neutral-500 text-[12px]">Reports itself as {d.usb_strings}</span>{/if}
							<span class="text-[12px] text-neutral-500"
								>Firmware: the deck does not report a version string; the USB revision above identifies the hardware/firmware build.</span
							>
							{#if d.registered}
								<span class="text-sd-accent">Registered with Sim Deck · page: {d.selected_profile || "n/a"}</span>
							{:else}
								<span class="text-red-300">Detected over USB but not registered with Sim Deck.</span>
							{/if}
						</div>
					</label>
				{/each}
			</div>
			<div class="flex flex-row gap-2">
				<button class="sd-btn sd-btn-accent" on:click={startTest} disabled={!device || !device.registered || busy}>Start test</button>
				{#if device && !device.registered}
					<button class="sd-btn" on:click={recordNotRegistered} disabled={busy}>Log this unit as FAIL (not registered)</button>
				{/if}
				<button class="sd-btn" on:click={refreshDevices}>Rescan</button>
			</div>
		{/if}

		{#if step === "screen"}
			<p class="text-neutral-200">
				<b>Screen check {screenIndex + 1} of {PATTERNS.length}: {pattern}.</b>
				{#if pattern === "Numbers"}
					Every key shows its number (1 to 15; the three right-hand strip tiles show S1 to S3). Numbers must read upright, the yellow arrow must point up, the
					red corner must be top-left and the green F must read as an F (not mirrored).
				{:else}
					All 18 screens should be one even {pattern.toLowerCase()} with no dead pixels, lines, dim patches or colour tints.
				{/if}
			</p>
			{#if problemOpen}
				<div class="flex flex-row gap-2 items-center">
					<input class="sd-field grow" placeholder="What is wrong? (which key, what you see)" bind:value={problemText} />
					<button class="sd-btn" on:click={screenProblem} disabled={busy}>Record problem and continue</button>
					<button class="sd-btn" on:click={() => (problemOpen = false)}>Back</button>
				</div>
			{:else}
				<div class="flex flex-row gap-2">
					<button class="sd-btn sd-btn-accent" on:click={screenOk} disabled={busy}
						>{screenIndex < PATTERNS.length - 1 ? "Looks right, next" : "Looks right, finish screens"}</button
					>
					<button class="sd-btn sd-btn-danger" on:click={() => (problemOpen = true)} disabled={busy}>Problem</button>
				</div>
			{/if}
		{/if}

		{#if step === "keys"}
			<p class="text-neutral-200">
				<b>Key check.</b> Press every key once. Each key turns green when Sim Deck receives the press. {mainPassed} of {MAIN_POSITIONS.length} keys passed. The strip
				tiles (S1 to S3) are optional.
			</p>
		{/if}

		{#if step === "brightness"}
			<p class="text-neutral-200">
				<b>Brightness sweep.</b> All screens go white and the brightness sweeps from full to dim and back to full. Current level: {sweepLevel}%.
			</p>
			<div class="flex flex-row gap-2">
				<button class="sd-btn sd-btn-accent" on:click={() => brightnessAnswer(true)} disabled={sweeping || busy}>It changed smoothly</button>
				<button class="sd-btn sd-btn-danger" on:click={() => brightnessAnswer(false)} disabled={sweeping || busy}>Problem</button>
				<button class="sd-btn" on:click={sweep} disabled={sweeping}>Replay sweep</button>
			</div>
		{/if}

		{#if step === "sim"}
			<p class="text-neutral-200">
				<b>Runs Sim Deck.</b> The real Golf Home page is loaded on the deck. Sim Deck checks the plugins and live tiles, then asks you to press one real page key.
			</p>
			<ul class="sd-card p-3 flex flex-col gap-1.5">
				{#each simRows as row}
					<li class="flex flex-row gap-2">
						<span class={row.ok ? "text-sd-accent" : "text-neutral-500"}>{row.ok ? "✓" : simResult === "fail" ? "✗" : "…"}</span><span>{row.label}</span>
					</li>
				{/each}
				<li class="flex flex-row gap-2">
					<span class={simChecks.keyPressed ? "text-sd-accent" : "text-neutral-500"}>{simChecks.keyPressed ? "✓" : simResult === "fail" ? "✗" : "…"}</span>
					<span>
						{#if simStatus && simStatus.press_position !== null}
							Press the <b>{simStatus.press_label}</b> key ({keyLabel(simStatus.press_position)}, highlighted below) on the deck
						{:else}
							Press a page key on the deck
						{/if}
					</span>
				</li>
				<li class="flex flex-row gap-2">
					<span class={simChecks.pageSwitched ? "text-sd-accent" : "text-neutral-500"}>{simChecks.pageSwitched ? "✓" : simResult === "fail" ? "✗" : "…"}</span
					><span>Sim Deck switched pages{simStatus?.switched_to && simChecks.pageSwitched ? ` (${simStatus.press_label})` : ""}</span>
				</li>
				<li class="flex flex-row gap-2">
					<span class={simChecks.backOnHome ? "text-sd-accent" : "text-neutral-500"}>{simChecks.backOnHome ? "✓" : simResult === "fail" ? "✗" : "…"}</span><span
						>Back on Golf Home</span
					>
				</li>
			</ul>
			{#if simStatus}
				<p class="text-[12px] text-neutral-500">
					Sim Tuner on this PC: {simStatus.sim_tuner_reachable
						? "reachable (tiles show live shot data)"
						: "not running here (not required; clock, date and temperature tiles still prove the plugin is live)"}.
				</p>
			{/if}
			<p class="text-lg font-semibold {simResult === 'pass' ? 'text-sd-accent' : simResult === 'fail' ? 'text-red-400' : 'text-neutral-300'}">
				Runs Sim Deck: {simResult === "pass" ? "PASS" : simResult === "fail" ? "FAIL" : "checking…"}
			</p>
			{#if simResult === "fail"}
				<p class="text-red-300">Failed: {simFailures(simChecks).join(", ")}.</p>
			{/if}
			<div class="flex flex-row gap-2">
				{#if simResult !== "running"}
					<button class="sd-btn sd-btn-accent" on:click={simDone} disabled={busy}>Finish and save result</button>
					{#if simResult === "fail"}<button class="sd-btn" on:click={simRetry} disabled={busy}>Run this check again</button>{/if}
				{:else}
					<button class="sd-btn" on:click={() => finishSim(false)}>Give up (FAIL)</button>
				{/if}
			</div>
		{/if}

		{#if step === "summary"}
			<div class="sd-card p-4 flex flex-col gap-2">
				<p class="text-2xl font-bold {overallVerdict === 'PASS' ? 'text-sd-accent' : 'text-red-400'}">Overall: {overallVerdict}</p>
				<p class="text-neutral-300">{device?.model} · USB {device?.vid_pid} · serial {device?.serial || "n/a"} · USB revision {device?.usb_revision}</p>
				<table class="text-[14px]">
					<tbody>
						{#each summaryRows as row}
							<tr><td class="pr-6 py-0.5 text-neutral-300">{row.label}</td><td class="font-semibold {verdictClass(row.verdict)}">{row.verdict}</td></tr>
						{/each}
					</tbody>
				</table>
				{#if notes.length}<p class="text-neutral-400">Notes: {notes.join("; ")}</p>{/if}
				<p class="text-neutral-400">
					{#if restoredProfile}Deck is back on its normal page ({restoredProfile}).{/if}
				</p>
				{#if logPath}
					<p class="text-neutral-300">Saved to <code class="select-all">{logPath}</code></p>
					<div class="flex flex-row gap-2">
						<button class="sd-btn" on:click={() => invoke("open_config_directory")}>Open log folder</button>
					</div>
				{/if}
			</div>
			<div class="flex flex-row gap-2">
				<button
					class="sd-btn sd-btn-accent"
					on:click={async () => {
						resetRun();
						await refreshDevices();
					}}>Test another deck</button
				>
				<button class="sd-btn" on:click={closeTest}>Close</button>
			</div>
		{/if}

		{#if step === "keys" || step === "sim" || step === "screen" || step === "brightness"}
			<div class="flex flex-col items-center gap-1.5 pt-1" aria-label="Deck view">
				{#each rowsOf as row}
					<div class="flex flex-row gap-1.5">
						{#each ALL_POSITIONS.filter((p) => Math.floor(p / 6) === row) as position}
							{@const strip = STRIP_POSITIONS.includes(position)}
							<div
								class="flex items-center justify-center rounded-md border text-[13px] font-semibold {strip
									? 'w-9 h-12 ml-2 text-neutral-500'
									: 'w-12 h-12'} {step === 'keys' && pressed.has(position)
									? 'bg-green-600 border-green-400 text-white'
									: step === 'sim' && pressTarget === position && !simChecks.keyPressed
										? 'border-sd-accent text-sd-accent animate-pulse'
										: 'border-white/10 bg-white/[0.03] text-neutral-400'}"
							>
								{step === "keys" || step === "screen" || (step === "sim" && pressTarget === position) ? cellText(position) : ""}
							</div>
						{/each}
					</div>
				{/each}
			</div>
			{#if step === "keys"}
				<div class="flex flex-row justify-center gap-2">
					<button class="sd-btn sd-btn-danger" on:click={keysGiveUp} disabled={busy}>A key does not respond (FAIL)</button>
				</div>
			{/if}
		{/if}
	</div>
</Popup>

<style>
	.sd-btn-danger {
		color: #fecaca;
		background: linear-gradient(180deg, #4a1d1d, #3a1616);
		border-color: rgb(248 113 113 / 0.45);
	}
	.sd-btn-accent {
		color: #04140b;
		background: linear-gradient(180deg, #3cf094, #22e27e);
		border-color: rgb(34 226 126 / 0.9);
		font-weight: 600;
	}
	.sd-btn:disabled {
		opacity: 0.55;
		pointer-events: none;
	}
</style>
