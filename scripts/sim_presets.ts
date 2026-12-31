// Builds the Actions sidebar's per-sim preset catalog from the bundled Golf Deck profiles.
//
// Each profile key becomes a draggable preset: the same action UUID with the key's settings (and, for keys whose
// look is authored rather than live-rendered, its title/icon states). Dropping a preset creates an ordinary action
// instance, so saved profiles stay fully compatible.

export type PresetState = Record<string, unknown> & { image?: string; text?: string };
export type Preset = {
	/** Omitted when the key has no title of its own: the sidebar then shows the registered action's name. */
	title?: string;
	uuid: string;
	settings?: Record<string, unknown>;
	states?: PresetState[];
	detail?: string;
};
export type SimEntry = { name: string; icon?: string; presets: Preset[] };
/**
 * Images are stored once in `images`; any state field or sim icon holding an image refers to it as "img:<index>".
 */
export type PresetCatalog = { version: 1; images: string[]; sims: SimEntry[]; general: Preset[] };

type ProfileKey = {
	action: { uuid: string; name: string };
	settings?: Record<string, unknown> | null;
	states?: PresetState[];
	current_state?: number;
} | null;
export type ProfileFile = { name: string; keys: ProfileKey[] };

/** Profile that acts as the launcher; its tiles feed General and the sim header icons. */
export const HOME_PROFILE = "Golf Home";
/** Sims that are being dropped from the bundle. */
export const EXCLUDED_SIMS = ["TGC 2019"];

/** Sim-agnostic tiles: always listed under General, never inside a sim. */
export const GENERAL_UUIDS = [
	"com.simtuner.golfdeck.strip.info.time",
	"com.simtuner.golfdeck.strip.info.date",
	"com.simtuner.golfdeck.strip.info.weather",
	"com.simtuner.golfdeck.strip.info.today",
	"com.simtuner.golfdeck.strip.info.device",
	"com.simtuner.golfdeck.strip.cputemp",
	"com.simtuner.golfdeck.strip.gputemp",
	"com.simtuner.golfdeck.strip.logo",
];

/** Actions whose key art is authored in the profile (title + icon) rather than drawn live by the plugin. */
const AUTHORED_LOOK_UUIDS = [
	"com.amansprojects.starterpack.inputsimulation",
	"com.amansprojects.starterpack.switchprofile",
	"com.amansprojects.starterpack.runcommand",
	"com.amansprojects.starterpack.openurl",
	"com.simtuner.golfdeck.strip.st.key",
	"com.simtuner.golfdeck.strip.st.simlink",
	"com.simtuner.golfdeck.strip.clubup",
	"com.simtuner.golfdeck.strip.clubdown",
	"com.simtuner.golfdeck.strip.clubpick",
];

const SWITCH_PROFILE = "com.amansprojects.starterpack.switchprofile";

/** "GSPro 2" → "GSPro"; every Sim Tuner page (including its Neon Links game pages) → "Sim Tuner". */
export function simForProfile(profile: string): string | null {
	if (profile == HOME_PROFILE) return null;
	const base = profile.replace(/ [2-9]$/, "");
	if (EXCLUDED_SIMS.includes(base)) return null;
	if (base.startsWith("Sim Tuner")) return "Sim Tuner";
	return base;
}

/**
 * Pages merged into a sim that keep their own label: their presets go into the parent sim, and any whose title clashes
 * with a different parent preset is labelled with the variant (e.g. "Aim Left (Neon Links)") so nothing is lost.
 */
export const PAGE_VARIANTS: Record<string, string> = { "Sim Tuner Neon Links": "Neon Links" };

export function variantForProfile(profile: string): string | null {
	return PAGE_VARIANTS[profile.replace(/ [2-9]$/, "")] ?? null;
}

const keyText = (key: NonNullable<ProfileKey>) => {
	const state = key.states?.[key.current_state ?? 0] ?? key.states?.[0];
	return ((state?.text as string) ?? "").replace(/\s+/g, " ").trim();
};

/** Turns one profile key into a preset (or null for empty keys). */
export function presetFromKey(key: ProfileKey): Preset | null {
	if (!key?.action?.uuid) return null;
	const uuid = key.action.uuid;
	const settings = key.settings && typeof key.settings == "object" && !Array.isArray(key.settings) ? key.settings : {};
	const text = keyText(key);
	let title: string | undefined = text || undefined;
	let detail: string | undefined;
	if (uuid == SWITCH_PROFILE) {
		const target = String(settings.profile ?? "");
		if (target == HOME_PROFILE) title = "Home";
		else if (/^(back|more)$/i.test(text)) title = `${text} (${target})`;
		else title = `Open ${target || text}`;
		detail = target ? `Switches to the ${target} page` : undefined;
	}
	const preset: Preset = { uuid };
	if (title) preset.title = title;
	if (Object.keys(settings).length) preset.settings = settings;
	if (AUTHORED_LOOK_UUIDS.includes(uuid) && key.states?.length) preset.states = key.states;
	if (detail) preset.detail = detail;
	return preset;
}

/** Same action doing the same thing (art aside). */
const samePreset = (a: Preset, b: Preset) => a.uuid == b.uuid && JSON.stringify(a.settings ?? {}) == JSON.stringify(b.settings ?? {});
const actionLabel = (key: ProfileKey) => key?.action.name ?? "";

/** Order of sims in the sidebar: Sim Tuner first, then the launcher's order, then anything else alphabetically. */
function simOrder(sims: string[], launcherOrder: string[]): string[] {
	const rank = (s: string) => (s == "Sim Tuner" ? -1 : launcherOrder.indexOf(s) >= 0 ? launcherOrder.indexOf(s) : 1000);
	return [...sims].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

/** Page order within a sim: main page, numbered pages, named sub-pages, then variant pages (which lose title clashes). */
function pageRank(profile: string, sim: string): number {
	if (profile == sim) return 0;
	if (variantForProfile(profile)) return 200;
	if (/ [2-9]$/.test(profile)) return Number(profile.slice(-1));
	if (profile == "Sim Tuner") return 0;
	return 100;
}

export function buildCatalog(profiles: ProfileFile[]): PresetCatalog {
	const bySim = new Map<string, ProfileFile[]>();
	for (const p of profiles) {
		const sim = simForProfile(p.name);
		if (sim) bySim.set(sim, [...(bySim.get(sim) ?? []), p]);
	}
	const home = profiles.find((p) => p.name == HOME_PROFILE);

	// Launcher tiles: header icons for each sim + their order.
	const launcherOrder: string[] = [];
	const icons = new Map<string, string>();
	for (const key of home?.keys ?? []) {
		if (key?.action.uuid != SWITCH_PROFILE) continue;
		const sim = simForProfile(String(key.settings?.profile ?? ""));
		if (!sim || !bySim.has(sim)) continue;
		launcherOrder.push(sim);
		const image = key.states?.[0]?.image;
		if (image) icons.set(sim, image);
	}

	const general: Preset[] = [];
	const addGeneral = (preset: Preset | null) => {
		if (preset && !general.some((g) => presetKey(g) == presetKey(preset))) general.push(preset);
	};

	const sims: SimEntry[] = [];
	for (const sim of simOrder([...bySim.keys()], launcherOrder)) {
		const pages = [...bySim.get(sim)!].sort((a, b) => pageRank(a.name, sim) - pageRank(b.name, sim) || a.name.localeCompare(b.name));
		const presets: Preset[] = [];
		for (const page of pages) {
			for (const key of page.keys) {
				const preset = presetFromKey(key);
				if (!preset) continue;
				// Sim-agnostic tiles (Home, clock, weather, temps...) are listed under General, and also in every sim whose
				// pages carry them, so a sim's section holds every button its pages have.
				if (GENERAL_UUIDS.includes(preset.uuid) || (preset.uuid == SWITCH_PROFILE && preset.settings?.profile == HOME_PROFILE)) {
					addGeneral({ ...preset });
				}
				const clash = presets.find((p) => presetKey(p) == presetKey(preset));
				if (clash) {
					// Dedupe within a sim by title; a variant page's different preset of the same name is kept, labelled.
					const variant = variantForProfile(page.name);
					if (!variant || samePreset(clash, preset)) continue;
					preset.title = `${preset.title ?? actionLabel(key)} (${variant})`;
					if (presets.some((p) => presetKey(p) == presetKey(preset))) continue;
				}
				presets.push(preset);
				// A tile named after another sim (e.g. Sim Tuner's "Neon Links" key) doubles as that sim's header icon.
				const image = preset.states?.[0]?.image;
				if (image && preset.title && bySim.has(preset.title) && !icons.has(preset.title)) icons.set(preset.title, image);
			}
		}
		// ShotForge shortcuts that do not fit on its two pages are still available in the Actions library.
		if (sim == "ShotForge") {
			const letter = (c: string) => "[k(uni('" + c + "'),c)]";
			const extras: [string, string, string, string][] = [
				["Aim Point", "GSPro", "Aim Point", "[k(F3,c)]"],
				["Flagstick", "FSX Play", "Flag", letter("p")],
				["Shot Camera", "GSPro 2", "Shot Cam", letter("j")],
				["Camera to Ball", "GSPro 2", "Fly To Ball", letter("6")],
				["Scorecard", "GSPro 2", "Scorecard", letter("t")],
				["Previous Practice Hole", "FSX Play", "Previous Hole", letter("[")],
				["Next Practice Hole", "FSX Play", "Next Hole", letter("]")],
				["Hide HUD", "Muni Golf 2", "Hide HUD", letter("h")],
				["Frame Rate", "FSX Play 2", "Graphics", letter("f")],
				["Shortcuts", "GSPro 2", "Shortcuts", "[k(Tab,c)]"],
				["Fullscreen", "GSPro 2", "Fullscreen", "[k(F11,c)]"],
				["Mute Course Sounds", "PurePlay 2", "Mute All", "[k(Backspace,c)]"],
			];
			for (const [title, sourceProfile, sourceTitle, down] of extras) {
				if (presets.some((p) => p.title == title)) continue;
				const source = profiles.find((p) => p.name == sourceProfile)?.keys.find((k) => k && keyText(k) == sourceTitle);
				if (!source) continue;
				const key = structuredClone(source);
				const state = key.states?.[key.current_state ?? 0] ?? key.states?.[0];
				if (state) {
					state.text = title;
					state.text_override = title;
				}
				key.settings = { down, up: "", anticlockwise: "", clockwise: "" };
				const preset = presetFromKey(key);
				if (preset) presets.push(preset);
			}
		}
		sims.push({ name: sim, presets });
	}
	for (const s of sims) if (icons.has(s.name)) s.icon = icons.get(s.name);

	// Launcher tiles that open a sim's page go into that sim; the rest of the launcher is General material.
	for (const key of home?.keys ?? []) {
		const preset = presetFromKey(key);
		if (!preset) continue;
		if (preset.uuid == SWITCH_PROFILE) {
			const sim = simForProfile(String(preset.settings?.profile ?? ""));
			const entry = sims.find((s) => s.name == sim);
			if (entry && !entry.presets.some((p) => presetKey(p) == presetKey(preset))) entry.presets.push(preset);
		} else addGeneral(preset);
	}

	return internImages({ version: 1, images: [], sims, general });
}

/** Name used to dedupe presets within a section (titled presets by title, untitled ones by action). */
export const presetKey = (p: Preset) => p.title ?? `uuid:${p.uuid}`;

const isImage = (v: unknown): v is string => typeof v == "string" && v.startsWith("data:image/");

/** Moves every embedded image into the shared `images` table so repeated icons are stored once. */
export function internImages(catalog: PresetCatalog): PresetCatalog {
	const index = new Map<string, number>();
	const ref = (image: string) => {
		if (!index.has(image)) {
			index.set(image, catalog.images.length);
			catalog.images.push(image);
		}
		return `img:${index.get(image)}`;
	};
	for (const sim of catalog.sims) if (sim.icon && isImage(sim.icon)) sim.icon = ref(sim.icon);
	const presets = [...catalog.general, ...catalog.sims.flatMap((s) => s.presets)];
	for (const preset of presets) {
		preset.states = preset.states?.map((state) => Object.fromEntries(Object.entries(state).map(([k, v]) => [k, isImage(v) ? ref(v) : v])));
	}
	return catalog;
}
