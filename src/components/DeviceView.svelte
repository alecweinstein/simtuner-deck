<script lang="ts">
	import type { ActionInstance } from "$lib/ActionInstance";
	import type { PresetPayload } from "$lib/actionSections";
	import type { Context } from "$lib/Context";
	import type { DeviceInfo } from "$lib/DeviceInfo";
	import type { Profile } from "$lib/Profile";
	import type { CopiedItem } from "$lib/propertyInspector";

	import Key from "./Key.svelte";

	import { t } from "$lib/i18n";
	import { bumpInspector, inspectedInstance, inspectedParentAction } from "$lib/propertyInspector";
	import { invalidateImagePaths } from "$lib/rendererHelper";

	import { tick } from "svelte";

	import { invoke } from "@tauri-apps/api/core";

	export let device: DeviceInfo;
	export let profile: Profile;

	export let selectedDevice: string;

	function handleDragStart({ dataTransfer }: DragEvent, controller: string, position: number) {
		if (!dataTransfer) return;
		dataTransfer.effectAllowed = "move";
		dataTransfer.setData("controller", controller);
		dataTransfer.setData("position", position.toString());
	}

	function handleDragOver(event: DragEvent) {
		event.preventDefault();
		if (!event.dataTransfer) return;
		if (event.dataTransfer.types.includes("action")) event.dataTransfer.dropEffect = "copy";
		else if (event.dataTransfer.types.includes("controller")) event.dataTransfer.dropEffect = "move";
	}

	// A different button now sits on these slots, so their property inspectors must be rebuilt, and the inspector
	// follows the button that was just dropped.
	async function showDropped(destination: Context, ...changed: Context[]) {
		bumpInspector(destination, ...changed);
		$inspectedInstance = null;
		await tick();
		$inspectedInstance = `${destination.device}.${destination.profile}.${destination.controller}.${destination.position}.0`;
	}

	async function handleDrop({ dataTransfer }: DragEvent, controller: string, position: number) {
		let context = { device: device.id, profile: profile.id, controller, position };
		let array = controller == "Encoder" ? profile.sliders : controller == "Infobar" ? profile.infobars : profile.keys;
		if (dataTransfer?.getData("action")) {
			let action = JSON.parse(dataTransfer?.getData("action"));
			// A sim preset also carries the settings and key art to start from.
			let preset: PresetPayload = dataTransfer.getData("preset") ? JSON.parse(dataTransfer.getData("preset")) : {};
			const args = { context, action, settings: preset.settings ?? null, states: preset.states ?? null };
			if (array[position]) {
				// Library item dropped on a button: replace it, no need to delete first. A refused drop (action doesn't
				// fit this kind of slot) comes back null and leaves the existing button alone.
				let response: ActionInstance | null = await invoke("replace_instance", args);
				if (response) {
					invalidateImagePaths();
					array[position] = response;
					profile = profile;
					await showDropped(context);
				}
				return;
			}
			array[position] = await invoke("create_instance", args);
			profile = profile;
		} else if (dataTransfer?.getData("controller")) {
			let oldController = dataTransfer?.getData("controller");
			let oldArray = oldController == "Encoder" ? profile.sliders : oldController == "Infobar" ? profile.infobars : profile.keys;
			let oldPosition = parseInt(dataTransfer?.getData("position"));
			let source = { device: device.id, profile: profile.id, controller: oldController, position: oldPosition };
			if (oldController == controller && oldPosition == position) return; // dropped back where it came from
			if (array[position]) {
				// Dragged onto another button: trade places. The backend refuses (null) if the two slots are different kinds.
				let response: [ActionInstance, ActionInstance] | null = await invoke("swap_instances", { source, destination: context });
				if (response) {
					// Each slot's image directory now holds the other button's art: refetch it.
					invalidateImagePaths();
					oldArray[oldPosition] = response[0];
					array[position] = response[1];
					profile = profile;
					await showDropped(context, source);
				}
				return;
			}
			let response: ActionInstance = await invoke("move_instance", {
				source,
				destination: context,
				retain: false,
			});
			if (response) {
				invalidateImagePaths();
				array[position] = response;
				oldArray[oldPosition] = null;
				profile = profile;
			}
		}
	}

	async function handlePaste(item: CopiedItem, destination: Context) {
		let array = destination.controller == "Encoder" ? profile.sliders : destination.controller == "Infobar" ? profile.infobars : profile.keys;

		if (item.type == "action") {
			if (array[destination.position]) return;
			array[destination.position] = await invoke("create_instance", {
				context: destination,
				action: item.action,
				settings: item.preset?.settings ?? null,
				states: item.preset?.states ?? null,
			});
			profile = profile;
			return;
		}

		let response: ActionInstance = await invoke("move_instance", { source: item.source, destination, retain: true });
		if (response) {
			invalidateImagePaths();
			array[destination.position] = response;
			profile = profile;
		}
	}

	$: overflowsX = Math.max(device.columns, device.encoders, device.touchpoints) > 8;
	$: overflowsY = device.rows + Math.min(device.encoders, 1) + Math.min(device.touchpoints, 1) > 4;

	// Grid navigation: track focused cell and compute row lengths for arrow key movement.
	let focusedRow = 0;
	let focusedCol = 0;

	$: gridRowLengths = [
		...Array(device.rows).fill(device.columns),
		...(device.encoders > 0 ? [device.encoders] : []),
		...(device.touchpoints > 0 || device.infobars > 0 ? [device.touchpoints + device.infobars] : []),
	];
	$: encoderRowIndex = device.rows;
	$: touchpointRowIndex = device.rows + (device.encoders > 0 ? 1 : 0);
	// Hardware faceplate geometry (on-screen px). Key canvases keep their full hardware resolution; only the display scale changes.
	const KEY_DISPLAY_SCALE = 0.76; // keycap image ≈ 85px on screen
	const KEY_BOX = 132 * KEY_DISPLAY_SCALE; // layout box of one Key
	const KEYCAP = (150 * 112 * KEY_DISPLAY_SCALE) / 144; // visible keycap incl. its rim
	const COLLAR = KEYCAP + 9; // glossy black collar, ~4.5px visible on every side
	const BRIDGE = 13; // matte faceplate between adjacent cutouts
	const WELL = COLLAR + BRIDGE; // grid pitch
	const WELL_PAD = (WELL - KEY_BOX) / 2;
	const COLLAR_INSET = (WELL - COLLAR) / 2;
	// Side LCD strip: one narrower glass window set off by a wider (1.4×) bridge.
	const STRIP_DISPLAY_SCALE = 0.69;
	const STRIP_W = Math.round(COLLAR * 0.86);
	const STRIP_GAP = BRIDGE * 1.4 - COLLAR_INSET;

	// Sim Deck (AKP153E family, plugin namespace "99") has a 3-tile LCD strip in the right-hand column.
	$: isSimDeck = device.id.startsWith("99-");
	$: stripColumn = isSimDeck && device.columns == 6 && device.rows == 3 ? device.columns - 1 : -1;
	$: keypadRowWidth = stripColumn >= 0 ? (device.columns - 1) * WELL + STRIP_GAP + STRIP_W : device.columns * WELL;

	function flatIndexFromRowCol(row: number, col: number): number {
		let index = 0;
		for (let r = 0; r < row; r++) index += gridRowLengths[r];
		return index + col;
	}

	function rowColFromFlatIndex(flatIndex: number): [number, number] {
		let remaining = flatIndex;
		for (let r = 0; r < gridRowLengths.length; r++) {
			if (remaining < gridRowLengths[r]) return [r, remaining];
			remaining -= gridRowLengths[r];
		}
		return [0, 0];
	}

	function handleGridKeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement;
		if (target.getAttribute("role") !== "gridcell") return;
		if (!["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;

		event.preventDefault();
		event.stopPropagation();

		let newRow = focusedRow;
		let newCol = focusedCol;

		switch (event.key) {
			case "ArrowRight":
				newCol = Math.min(focusedCol + 1, gridRowLengths[focusedRow] - 1);
				break;
			case "ArrowLeft":
				newCol = Math.max(focusedCol - 1, 0);
				break;
			case "ArrowDown":
				newRow = Math.min(focusedRow + 1, gridRowLengths.length - 1);
				newCol = Math.min(focusedCol, gridRowLengths[newRow] - 1);
				break;
			case "ArrowUp":
				newRow = Math.max(focusedRow - 1, 0);
				newCol = Math.min(focusedCol, gridRowLengths[newRow] - 1);
				break;
			case "Home":
				newCol = 0;
				break;
			case "End":
				newCol = gridRowLengths[focusedRow] - 1;
				break;
		}

		if (newRow === focusedRow && newCol === focusedCol) return;

		focusedRow = newRow;
		focusedCol = newCol;

		const grid = event.currentTarget as HTMLElement;
		const cells = grid.querySelectorAll("[role='gridcell']");
		(cells[flatIndexFromRowCol(newRow, newCol)] as HTMLElement)?.focus();
	}

	function handleGridFocusin(event: FocusEvent) {
		const grid = event.currentTarget as HTMLElement;
		const cells = Array.from(grid.querySelectorAll("[role='gridcell']"));
		const index = cells.indexOf(event.target as Element);
		if (index === -1) return;
		[focusedRow, focusedCol] = rowColFromFlatIndex(index);
	}
</script>

{#key device}
	<span id="grid-description" class="sr-only">{$t("device_view.grid_description")}</span>
	<div
		class="sd-device-stage flex flex-col justify-center grow px-3 py-2 overflow-auto"
		class:items-center={device.columns <= 9}
		class:hidden={$inspectedParentAction || selectedDevice != device.id}
		class:device-fade-x={overflowsX && !overflowsY}
		class:device-fade-y={overflowsY && !overflowsX}
		class:device-fade-xy={overflowsX && overflowsY}
		role="grid"
		aria-label={device.name}
		aria-describedby="grid-description"
		tabindex="-1"
		on:click={() => inspectedInstance.set(null)}
		on:keyup={() => inspectedInstance.set(null)}
		on:keydown|capture={handleGridKeydown}
		on:focusin={handleGridFocusin}
	>
		<div class="sd-chassis" class:sd-chassis-simdeck={isSimDeck}>
			{#if isSimDeck}
				<!-- Printed wordmark on the top bezel, as on the physical Sim Deck -->
				<div class="sd-wordmark" aria-hidden="true">Sim Deck</div>
			{/if}
			<div class="sd-face flex flex-col" role="rowgroup">
				{#if stripColumn >= 0}
					<!-- One continuous recessed black-glass window for the side LCD strip -->
					<div
						class="sd-strip-glass"
						aria-hidden="true"
						style={`left: ${stripColumn * WELL + STRIP_GAP}px; top: ${COLLAR_INSET}px; width: ${STRIP_W}px; height: ${device.rows * WELL - 2 * COLLAR_INSET}px;`}
					></div>
				{/if}
				{#each { length: device.rows } as _, r}
					<div class="flex flex-row" role="row">
						{#each { length: device.columns } as _, c}
							{#if c == stripColumn}
								<div class="shrink-0" style={`width: ${STRIP_GAP}px;`} aria-hidden="true"></div>
							{/if}
							<div
								class="sd-well"
								class:sd-well-strip={c == stripColumn}
								style={c == stripColumn ? `width: ${STRIP_W}px; height: ${WELL}px;` : `padding: ${WELL_PAD}px; --sd-collar-inset: ${COLLAR_INSET}px;`}
							>
								<Key
									context={{ device: device.id, profile: profile.id, controller: "Keypad", position: r * device.columns + c }}
									bind:inslot={profile.keys[r * device.columns + c]}
									on:dragover={handleDragOver}
									on:drop={(event) => handleDrop(event, "Keypad", r * device.columns + c)}
									on:dragstart={(event) => handleDragStart(event, "Keypad", r * device.columns + c)}
									{handlePaste}
									size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
									displayScale={c == stripColumn ? STRIP_DISPLAY_SCALE : KEY_DISPLAY_SCALE}
									variant={c == stripColumn ? "strip" : "hardware"}
									label="{$t('device_view.key')} {String.fromCharCode(65 + r)}{c + 1}"
									tabindex={focusedRow === r && focusedCol === c ? 0 : -1}
								/>
							</div>
						{/each}
					</div>
				{/each}
			</div>

			<div class="flex flex-row justify-between" role="row" style={`width: ${keypadRowWidth}px;`}>
				{#each { length: device.encoders } as _, i}
					<Key
						context={{ device: device.id, profile: profile.id, controller: "Encoder", position: i }}
						bind:inslot={profile.sliders[i]}
						on:dragover={handleDragOver}
						on:drop={(event) => handleDrop(event, "Encoder", i)}
						on:dragstart={(event) => handleDragStart(event, "Encoder", i)}
						{handlePaste}
						size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
						displayScale={KEY_DISPLAY_SCALE}
						label="{$t('device_view.encoder')} {i + 1}"
						tabindex={focusedRow === encoderRowIndex && focusedCol === i ? 0 : -1}
					/>
				{/each}
			</div>

			<div class="flex flex-row items-center" role="row">
				{#each { length: device.touchpoints } as _, i}
					<!-- On the Stream Deck Neo, the infobar display sits physically between the two touchpoints. -->
					{#if device.infobars > 0 && i === 1}
						{#each { length: device.infobars } as _, j}
							<div class="px-[11px] py-[3px]">
								<Key
									context={{ device: device.id, profile: profile.id, controller: "Infobar", position: j }}
									bind:inslot={profile.infobars[j]}
									on:dragover={handleDragOver}
									on:drop={(event) => handleDrop(event, "Infobar", j)}
									on:dragstart={(event) => handleDragStart(event, "Infobar", j)}
									{handlePaste}
									size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
									displayScale={KEY_DISPLAY_SCALE}
									width={248}
									height={58}
								/>
							</div>
						{/each}
					{/if}
					<Key
						context={{ device: device.id, profile: profile.id, controller: "Keypad", position: device.rows * device.columns + i }}
						bind:inslot={profile.keys[device.rows * device.columns + i]}
						on:dragover={handleDragOver}
						on:drop={(event) => handleDrop(event, "Keypad", device.rows * device.columns + i)}
						on:dragstart={(event) => handleDragStart(event, "Keypad", device.rows * device.columns + i)}
						{handlePaste}
						size={device.id.startsWith("sd-") && device.rows == 4 && device.columns == 8 ? 192 : 144}
						displayScale={KEY_DISPLAY_SCALE}
						isTouchPoint
						label="{$t('device_view.touchpoint')} {i + 1}"
						tabindex={focusedRow === touchpointRowIndex && focusedCol === i ? 0 : -1}
					/>
				{/each}
			</div>
		</div>
	</div>
{/key}

<style>
	/* Physical Sim Deck enclosure: one flat matte-black faceplate with the key and strip cutouts carved straight into it */
	.sd-chassis {
		position: relative;
		width: max-content;
		padding: 8px;
		border-radius: 14px;
		background:
			url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='1.1' numOctaves='3' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .045 0'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>"),
			linear-gradient(180deg, #1b1d20 0%, #17191c 55%, #131518 100%);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.16),
			inset 1px 0 0 rgb(255 255 255 / 0.035),
			inset -1px 0 0 rgb(255 255 255 / 0.035),
			inset 0 -1px 0 rgb(0 0 0 / 0.55),
			inset 0 -3px 4px -2px rgb(0 0 0 / 0.35),
			0 0 0 1px #060607,
			0 2px 3px rgb(0 0 0 / 0.55),
			0 14px 28px -10px rgb(0 0 0 / 0.85),
			/* soft contact shadow grounding the device on the desk */ 0 30px 26px -20px rgb(0 0 0 / 0.8);
	}
	/* Generous hardware bezels: ~40px sides, ~48px top lip, ~38px clean bottom lip (measured from the cutouts) */
	.sd-chassis-simdeck {
		padding: 48px 33.5px 31.5px;
	}
	.sd-wordmark {
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		height: 50px;
		display: flex;
		align-items: center;
		justify-content: center;
		color: #369864;
		font-size: 25px;
		font-weight: 800;
		letter-spacing: -0.02em;
		line-height: 1;
		text-shadow: 0 -1px 0 rgb(0 0 0 / 0.35);
		user-select: none;
		pointer-events: none;
	}
	.sd-face {
		position: relative;
	}
	/* Deep glossy-black collar carved into the faceplate around each key */
	.sd-well {
		position: relative;
		flex-shrink: 0;
	}
	.sd-well::before {
		content: "";
		position: absolute;
		inset: var(--sd-collar-inset, 4px);
		border-radius: 11px;
		background: linear-gradient(180deg, rgb(255 255 255 / 0.035), transparent 30%), #060709;
		box-shadow:
			inset 0 2px 3px rgb(0 0 0 / 0.95),
			inset 0 0 0 1px rgb(0 0 0 / 0.8),
			inset 0 -1px 0 1px rgb(255 255 255 / 0.03),
			0 -1px 0 rgb(0 0 0 / 0.55),
			0 1px 0 rgb(255 255 255 / 0.08);
		pointer-events: none;
	}
	.sd-well-strip {
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.sd-well-strip::before {
		display: none;
	}
	/* Single continuous recessed black-glass window for the side LCD strip */
	.sd-strip-glass {
		position: absolute;
		border-radius: 8px;
		background: linear-gradient(90deg, transparent 18%, rgb(255 255 255 / 0.035) 30%, transparent 44%), linear-gradient(180deg, #08090b, #050608 40%, #050608);
		box-shadow:
			inset 0 0 0 1px rgb(255 255 255 / 0.045),
			inset 0 2px 4px rgb(0 0 0 / 0.9),
			0 0 0 1px #030304,
			0 -1px 0 1px rgb(0 0 0 / 0.5),
			0 1px 0 1px rgb(255 255 255 / 0.07);
		pointer-events: none;
	}
	.device-fade-x {
		mask-image: linear-gradient(to right, transparent, black 7.5rem, black calc(100% - 7.5rem), transparent);
	}
	.device-fade-y {
		mask-image: linear-gradient(to bottom, transparent, black 7.5rem, black calc(100% - 7.5rem), transparent);
	}
	.device-fade-xy {
		mask-image:
			linear-gradient(to right, transparent, black 7.5rem, black calc(100% - 7.5rem), transparent),
			linear-gradient(to bottom, transparent, black 7.5rem, black calc(100% - 7.5rem), transparent);
		mask-composite: intersect;
	}
</style>
