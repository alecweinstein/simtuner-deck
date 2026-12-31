/// <reference lib="deno.ns" />
import { buildCatalog, type ProfileFile, presetFromKey, simForProfile } from "./sim_presets.ts";

// Key-order-insensitive deep equality (no network access needed for @std/assert).
const canonical = (v: unknown): unknown =>
	Array.isArray(v)
		? v.map(canonical)
		: v && typeof v == "object"
			? Object.fromEntries(
					Object.entries(v)
						.sort(([a], [b]) => a.localeCompare(b))
						.map(([k, x]) => [k, canonical(x)]),
				)
			: v;
function assertEquals(actual: unknown, expected: unknown) {
	const a = JSON.stringify(canonical(actual)),
		e = JSON.stringify(canonical(expected));
	if (a !== e) throw new Error(`expected ${e}, got ${a}`);
}

const IS = "com.amansprojects.starterpack.inputsimulation";
const SW = "com.amansprojects.starterpack.switchprofile";
const GD = "com.simtuner.golfdeck.strip.";
const key = (uuid: string, text = "", settings: Record<string, unknown> = {}, image = "") => ({
	action: { uuid, name: uuid.split(".").pop()! },
	settings,
	states: [{ text, image, show: false }],
	current_state: 0,
});

Deno.test("profiles map to sims", () => {
	assertEquals(
		["GSPro", "GSPro 2", "Sim Tuner Range", "Sim Tuner", "Sim Tuner Neon Links", "Golf Home", "TGC 2019", "TGC 2019 2", "Square Golf"].map(simForProfile),
		["GSPro", "GSPro", "Sim Tuner", "Sim Tuner", "Sim Tuner", null, null, null, "Square Golf"],
	);
});

Deno.test("key → preset", () => {
	assertEquals(presetFromKey(key(IS, "Mulligan", { down: "x" }, "data:image/png;base64,M")), {
		title: "Mulligan",
		uuid: IS,
		settings: { down: "x" },
		states: [{ text: "Mulligan", image: "data:image/png;base64,M", show: false }],
	});
	// Live tiles: no title of their own and no snapshot art.
	assertEquals(presetFromKey(key(GD + "club", "", {}, "data:image/png;base64,SNAP")), { uuid: GD + "club" });
	assertEquals(presetFromKey(key(SW, "Back", { profile: "GSPro" }))?.title, "Back (GSPro)");
	assertEquals(presetFromKey(key(SW, "Home", { profile: "Golf Home" }))?.title, "Home");
	assertEquals(presetFromKey(null), null);
});

Deno.test("catalog: pages merge, dedupe by title, General split, icons interned", () => {
	const profiles: ProfileFile[] = [
		{ name: "Golf Home", keys: [key(SW, "GSPro", { profile: "GSPro" }, "data:image/png;base64,G"), key(GD + "cputemp")] },
		{ name: "GSPro", keys: [key(IS, "Mulligan", { down: "a" }, "data:image/png;base64,M"), key(GD + "club"), key(SW, "More", { profile: "GSPro 2" }), null] },
		{ name: "GSPro 2", keys: [key(IS, "Mulligan", { down: "b" }), key(GD + "info.time"), key(SW, "Home", { profile: "Golf Home" })] },
		{ name: "TGC 2019", keys: [key(IS, "Mulligan")] },
	];
	const catalog = buildCatalog(profiles);
	assertEquals(
		catalog.sims.map((s) => s.name),
		["GSPro"],
	);
	const gspro = catalog.sims[0];
	assertEquals(
		gspro.presets.map((p) => p.title ?? p.uuid),
		["Mulligan", GD + "club", "More (GSPro 2)", GD + "info.time", "Home", "Open GSPro"],
	);
	assertEquals(gspro.presets[0].settings, { down: "a" }); // first page wins
	assertEquals(gspro.icon, "img:0");
	assertEquals(catalog.images[0], "data:image/png;base64,G");
	assertEquals(gspro.presets[0].states?.[0].image, "img:1");
	assertEquals(
		catalog.general.map((p) => p.title ?? p.uuid),
		[GD + "info.time", "Home", GD + "cputemp"],
	);
});

Deno.test("Neon Links pages merge into Sim Tuner; clashing different presets are labelled", () => {
	const catalog = buildCatalog([
		{
			name: "Sim Tuner Neon Links",
			keys: [
				key(IS, "Aim Left", { down: "nl" }),
				key(IS, "Fullscreen", { down: "f" }),
				key(IS, "Mulligan", { down: "m" }),
				key(SW, "Back", { profile: "Sim Tuner Range" }),
			],
		},
		{ name: "Sim Tuner", keys: [key(IS, "Aim Left", { down: "st" }), key(IS, "Fullscreen", { down: "f" })] },
		{ name: "Sim Tuner Range", keys: [key(GD + "st.key", "Neon Links", { profile: "Sim Tuner Neon Links" }), key(SW, "Back", { profile: "Sim Tuner" })] },
	]);
	assertEquals(
		catalog.sims.map((s) => s.name),
		["Sim Tuner"],
	);
	assertEquals(
		catalog.sims[0].presets.map((p) => p.title),
		["Aim Left", "Fullscreen", "Neon Links", "Back (Sim Tuner)", "Aim Left (Neon Links)", "Mulligan", "Back (Sim Tuner Range)"],
	);
});

// Bundled profiles → library: every key on every sim page must be findable in that sim's section, and the committed
// catalog must match a fresh build (run scripts/generate_sim_presets.ts after changing a profile).
async function bundledProfiles(): Promise<ProfileFile[]> {
	const dir = new URL("../simtuner/profiles/", import.meta.url);
	const out: ProfileFile[] = [];
	for await (const entry of Deno.readDir(dir)) {
		if (!entry.isFile || !entry.name.endsWith(".json")) continue;
		const data = JSON.parse(await Deno.readTextFile(new URL(entry.name, dir)));
		out.push({ name: entry.name.slice(0, -5), keys: data.keys ?? [] });
	}
	return out;
}

Deno.test("bundled profiles: every page key is in its sim's library section", async () => {
	const profiles = await bundledProfiles();
	const catalog = buildCatalog(structuredClone(profiles));
	const missing: string[] = [];
	for (const profile of profiles) {
		const sim = simForProfile(profile.name);
		if (!sim) continue;
		const entry = catalog.sims.find((s) => s.name == sim);
		profile.keys.forEach((key, position) => {
			const preset = presetFromKey(structuredClone(key));
			if (!preset) return;
			const found = entry?.presets.some((p) => p.uuid == preset.uuid && JSON.stringify(p.settings ?? {}) == JSON.stringify(preset.settings ?? {}));
			if (!found) missing.push(`${profile.name} #${position} ${preset.title ?? preset.uuid}`);
		});
	}
	assertEquals(missing, []);
	for (const name of ["GSPro", "PurePlay"]) {
		const titles = catalog.sims.find((s) => s.name == name)!.presets.map((p) => p.title);
		if (!titles.includes("Flyover") || !titles.includes("Fast Forward")) throw new Error(`${name} lacks Flyover / Fast Forward`);
	}
});

Deno.test("committed src/lib/sim-presets.json matches the bundled profiles", async () => {
	const committed = JSON.parse(await Deno.readTextFile(new URL("../src/lib/sim-presets.json", import.meta.url)));
	assertEquals(committed, JSON.parse(JSON.stringify(buildCatalog(await bundledProfiles()))));
});
