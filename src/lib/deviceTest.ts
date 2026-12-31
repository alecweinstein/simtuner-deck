// Pure helpers for the Sim Deck Device Test (src/components/DeviceTest.svelte).

export const GOLF_HOME = "Golf Home";
export const COLUMNS = 6;
export const ROWS = 3;
/** The 3 right-hand strip tiles (positions 5, 11, 17). */
export const STRIP_POSITIONS = [5, 11, 17];
export const ALL_POSITIONS = Array.from({ length: COLUMNS * ROWS }, (_, i) => i);
/** The 15 main keys, reading order. */
export const MAIN_POSITIONS = ALL_POSITIONS.filter((p) => p % COLUMNS !== COLUMNS - 1);

export type Verdict = "PASS" | "FAIL" | "NOT RUN";

/** Key number 1-15 for a main key position, or 0 for a strip tile. */
export function keyNumber(position: number): number {
	const index = MAIN_POSITIONS.indexOf(position);
	return index < 0 ? 0 : index + 1;
}

export function stripNumber(position: number): number {
	return STRIP_POSITIONS.indexOf(position) + 1;
}

export function keyLabel(position: number): string {
	const n = keyNumber(position);
	return n ? `key ${n}` : `strip tile ${stripNumber(position)}`;
}

export const COLOURS: { name: string; css: string; text: string }[] = [
	{ name: "Red", css: "#ff0000", text: "#ffffff" },
	{ name: "Green", css: "#00ff00", text: "#000000" },
	{ name: "Blue", css: "#0000ff", text: "#ffffff" },
	{ name: "White", css: "#ffffff", text: "#000000" },
	{ name: "Black", css: "#000000", text: "#ffffff" },
];

export function overall(results: Verdict[]): Verdict {
	return results.every((r) => r === "PASS") ? "PASS" : "FAIL";
}

export type SimStatus = {
	device_registered: boolean;
	device_plugin_connected: boolean;
	strip_plugin_connected: boolean;
	selected_profile: string;
	golf_home_exists: boolean;
	golf_home_keys: number;
	strip_keys: number;
	strip_images: number;
	strip_tiles: number;
	press_position: number | null;
	press_label: string;
	presses: number[];
	switched_to: string | null;
	sim_tuner_reachable: boolean;
};

/** The "Runs Sim Deck" checks, latched: once a check has passed it stays passed (the page changes on purpose during the test). */
export type SimChecks = {
	registered: boolean;
	devicePlugin: boolean;
	stripPlugin: boolean;
	golfHome: boolean;
	golfHomeShown: boolean;
	liveTiles: boolean;
	keyPressed: boolean;
	pageSwitched: boolean;
	backOnHome: boolean;
};

export const NO_SIM_CHECKS: SimChecks = {
	registered: false,
	devicePlugin: false,
	stripPlugin: false,
	golfHome: false,
	golfHomeShown: false,
	liveTiles: false,
	keyPressed: false,
	pageSwitched: false,
	backOnHome: false,
};

export function updateSimChecks(prev: SimChecks, s: SimStatus): SimChecks {
	const next = { ...prev };
	next.registered ||= s.device_registered;
	next.devicePlugin ||= s.device_plugin_connected;
	next.stripPlugin ||= s.strip_plugin_connected;
	next.golfHome ||= s.golf_home_exists && s.golf_home_keys > 0;
	next.golfHomeShown ||= s.selected_profile === GOLF_HOME && next.golfHome;
	// Three different strip tiles drew themselves after Golf Home appeared: the plugin is alive and rendering.
	next.liveTiles ||= next.golfHomeShown && s.strip_keys > 0 && s.strip_images >= 3 && s.strip_tiles >= Math.min(3, s.strip_keys);
	next.keyPressed ||= next.liveTiles && s.press_position !== null && s.presses.includes(s.press_position);
	next.pageSwitched ||= next.keyPressed && s.switched_to !== null && s.switched_to !== GOLF_HOME;
	next.backOnHome ||= next.pageSwitched && s.selected_profile === GOLF_HOME;
	return next;
}

/** Everything before the key press is automatic. */
export function simAutoChecksPassed(c: SimChecks): boolean {
	return c.registered && c.devicePlugin && c.stripPlugin && c.golfHome && c.golfHomeShown && c.liveTiles;
}

export function simPassed(c: SimChecks): boolean {
	return simAutoChecksPassed(c) && c.keyPressed && c.pageSwitched && c.backOnHome;
}

export function simFailures(c: SimChecks): string[] {
	const out: string[] = [];
	if (!c.registered) out.push("deck not registered with Sim Deck");
	if (!c.devicePlugin) out.push("device plugin not connected");
	if (!c.stripPlugin) out.push("strip plugin not connected");
	if (!c.golfHome) out.push("Golf Home page missing or empty");
	if (!c.golfHomeShown) out.push("Golf Home not shown on the deck");
	if (!c.liveTiles) out.push("strip tiles did not render");
	if (!c.keyPressed) out.push("page key press not received");
	if (!c.pageSwitched) out.push("page did not switch");
	if (!c.backOnHome) out.push("did not return to Golf Home");
	return out;
}

type Ctx = CanvasRenderingContext2D;

function canvas(size = 144): [HTMLCanvasElement, Ctx] {
	const el = document.createElement("canvas");
	el.width = size;
	el.height = size;
	return [el, el.getContext("2d")!];
}

function jpeg(el: HTMLCanvasElement): string {
	return el.toDataURL("image/jpeg", 0.95);
}

export function solidImage(css: string, text?: string, textCss = "#000000"): string {
	const [el, ctx] = canvas();
	ctx.fillStyle = css;
	ctx.fillRect(0, 0, 144, 144);
	if (text) {
		ctx.fillStyle = textCss;
		ctx.font = "bold 28px sans-serif";
		ctx.textAlign = "center";
		ctx.textBaseline = "middle";
		ctx.fillText(text, 72, 72);
	}
	return jpeg(el);
}

/** Numbered orientation key: upright number, an up arrow, an asymmetric F (shows mirroring) and a marked top-left corner. */
export function numberedImage(label: string): string {
	const [el, ctx] = canvas();
	ctx.fillStyle = "#1c2026";
	ctx.fillRect(0, 0, 144, 144);
	ctx.strokeStyle = "#ffffff";
	ctx.lineWidth = 6;
	ctx.strokeRect(3, 3, 138, 138);
	// top-left corner marker
	ctx.fillStyle = "#ff3b30";
	ctx.beginPath();
	ctx.moveTo(6, 6);
	ctx.lineTo(46, 6);
	ctx.lineTo(6, 46);
	ctx.closePath();
	ctx.fill();
	// up arrow, top centre
	ctx.fillStyle = "#ffd60a";
	ctx.beginPath();
	ctx.moveTo(72, 10);
	ctx.lineTo(90, 34);
	ctx.lineTo(79, 34);
	ctx.lineTo(79, 48);
	ctx.lineTo(65, 48);
	ctx.lineTo(65, 34);
	ctx.lineTo(54, 34);
	ctx.closePath();
	ctx.fill();
	// number
	ctx.fillStyle = "#ffffff";
	ctx.font = `bold ${label.length > 2 ? 54 : 70}px sans-serif`;
	ctx.textAlign = "center";
	ctx.textBaseline = "middle";
	ctx.fillText(label, 72, 88);
	// F, bottom-right
	ctx.fillStyle = "#32d74b";
	ctx.font = "bold 26px sans-serif";
	ctx.textAlign = "right";
	ctx.textBaseline = "alphabetic";
	ctx.fillText("F", 134, 134);
	return jpeg(el);
}

export function keyTestImage(label: string, state: "waiting" | "passed"): string {
	const [el, ctx] = canvas();
	const passed = state === "passed";
	ctx.fillStyle = passed ? "#16a34a" : "#1c2026";
	ctx.fillRect(0, 0, 144, 144);
	ctx.fillStyle = "#ffffff";
	ctx.font = `bold ${label.length > 2 ? 54 : 78}px sans-serif`;
	ctx.textAlign = "center";
	ctx.textBaseline = "middle";
	ctx.fillText(label, 72, passed ? 62 : 72);
	if (passed) {
		ctx.font = "bold 40px sans-serif";
		ctx.fillText("\u2713", 72, 114);
	}
	return jpeg(el);
}
