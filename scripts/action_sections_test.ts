/// <reference lib="deno.ns" />
import type { Action } from "../src/lib/Action.ts";
import { buildSections, filterSections, monogram, type PresetCatalog } from "../src/lib/actionSections.ts";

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

const action = (uuid: string, name: string, plugin = "com.simtuner.golfdeck.strip.sdPlugin"): Action => ({
	name,
	uuid,
	plugin,
	tooltip: `${name} tooltip`,
	icon: "icon.png",
	visible_in_action_list: true,
	supported_in_multi_actions: true,
	property_inspector: "",
	controllers: ["Keypad"],
	states: [],
});
const SP = "com.amansprojects.starterpack.sdPlugin";
const categories = {
	"Sim Deck": { actions: [action("opendeck.multiaction", "Multi Action", "opendeck")] },
	OpenDeck: {
		actions: [
			action("com.amansprojects.starterpack.inputsimulation", "Simulate Input", SP),
			action("com.amansprojects.starterpack.switchprofile", "Switch Profile", SP),
		],
	},
	"Golf Deck": {
		actions: [
			action("com.simtuner.golfdeck.strip.club", "Club"),
			action("com.simtuner.golfdeck.strip.info.time", "Time"),
			action("com.simtuner.golfdeck.strip.clubpick", "Sim Tuner Club Pick"),
		],
	},
};
const catalog: PresetCatalog = {
	version: 1,
	images: ["data:image/png;base64,AAAA"],
	sims: [
		{
			name: "GSPro",
			icon: "img:0",
			presets: [
				{
					title: "Mulligan",
					uuid: "com.amansprojects.starterpack.inputsimulation",
					settings: { down: "[k(ctrl,p),k(uni('m'),c),k(ctrl,r)]" },
					states: [{ image: "img:0", text: "Mulligan" }],
				},
				{ uuid: "com.simtuner.golfdeck.strip.club" },
				{ uuid: "com.simtuner.golfdeck.strip.carry" },
			],
		},
		{ name: "Ghost Sim", presets: [{ uuid: "com.example.unregistered" }] },
	],
	general: [
		{ title: "Home", uuid: "com.amansprojects.starterpack.switchprofile", settings: { profile: "Golf Home" } },
		{ uuid: "com.simtuner.golfdeck.strip.info.time" },
	],
};

Deno.test("sections: General first, then sims, then Other", () => {
	const { sections, unavailable } = buildSections(catalog, categories);
	assertEquals(
		sections.map((s) => [s.name, s.items.map((i) => i.title)]),
		[
			["General", ["Home", "Time", "Simulate Input", "Switch Profile", "Multi Action"]],
			["GSPro", ["Mulligan", "Club"]],
			["Other", ["Sim Tuner Club Pick"]],
		],
	);
	assertEquals(unavailable.sort(), ["com.example.unregistered", "com.simtuner.golfdeck.strip.carry"]);
});

Deno.test("presets carry settings and resolved key art", () => {
	const gspro = buildSections(catalog, categories).sections.find((s) => s.name == "GSPro")!;
	assertEquals(gspro.icon, "data:image/png;base64,AAAA");
	const mulligan = gspro.items[0];
	assertEquals(mulligan.action.uuid, "com.amansprojects.starterpack.inputsimulation");
	assertEquals(mulligan.preset?.settings, { down: "[k(ctrl,p),k(uni('m'),c),k(ctrl,r)]" });
	assertEquals(mulligan.preset?.states?.[0].image, "data:image/png;base64,AAAA");
	assertEquals(mulligan.image, "data:image/png;base64,AAAA");
});

Deno.test("search matches sim names and preset titles", () => {
	const { sections } = buildSections(catalog, categories);
	assertEquals(
		filterSections(sections, "gspro").map((s) => [s.name, s.items.length]),
		[["GSPro", 2]],
	);
	assertEquals(
		filterSections(sections, "mulli").map((s) => [s.name, s.items.map((i) => i.title)]),
		[["GSPro", ["Mulligan"]]],
	);
	assertEquals(filterSections(sections, "  ").length, 3);
	assertEquals(
		filterSections(sections, "time").map((s) => s.name),
		["General"],
	);
});

Deno.test("no catalog falls back to General + Other", () => {
	assertEquals(
		buildSections(null, categories).sections.map((s) => s.name),
		["General", "Other"],
	);
});

Deno.test("monogram", () => {
	assertEquals([monogram("Neon Links"), monogram("GSPro")], ["NL", "GS"]);
});
